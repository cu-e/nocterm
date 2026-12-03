#![cfg(unix)]
use super::*;
use nocterm_ai::{AgentLaunch, CloseSessionOutcome};

async fn connection(mode: &str, directory: &std::path::Path) -> AgentConnection {
    let script = r#"
import json, sys
mode = sys.argv[1]
def update(text):
    return {'jsonrpc':'2.0','method':'session/update','params':{'sessionId':'s1','update':{'sessionUpdate':'agent_message_chunk','content':{'type':'text','text':text}}}}
def activity(state):
    return {'jsonrpc':'2.0','method':'session/update','params':{'sessionId':'s1','update':{'sessionUpdate':'session_info_update','_meta':{'codex':{'threadStatus':{'type':state}}}}}}
for line in sys.stdin:
    request = json.loads(line)
    if 'id' not in request: continue
    method = request['method']
    if method == 'initialize':
        result = {'protocolVersion':1,'agentCapabilities': {} if mode == 'unsupported' else {'sessionCapabilities':{'close':{}}}}
    elif method == 'session/new': result = {'sessionId':'s1'}
    elif method == 'session/prompt' and mode == 'autonomous':
        print(json.dumps(activity('active')), flush=True)
        print(json.dumps(activity('idle')), flush=True)
        print(json.dumps({'jsonrpc':'2.0','id':request['id'],'result':{'stopReason':'end_turn'}}),flush=True)
        print(json.dumps(activity('active')), flush=True)
        print(json.dumps(update('continuation')), flush=True)
        print(json.dumps(activity('idle')), flush=True)
        continue
    elif method == 'session/close':
        if mode == 'hang': continue
        if mode == 'error':
            print(json.dumps({'jsonrpc':'2.0','id':request['id'],'error':{'code':-32603,'message':'close rejected'}}),flush=True)
            continue
        print(json.dumps({'jsonrpc':'2.0','method':'session/update','params':{'sessionId':'s1','update':{'sessionUpdate':'agent_message_chunk','content':{'type':'text','text':'final chunk'}}}}),flush=True)
        result = {}
    else: raise Exception(method)
    print(json.dumps({'jsonrpc':'2.0','id':request['id'],'result':result}),flush=True)
"#;
    AcpConnector::unmanaged()
        .connect(ConnectRequest {
            launch: AgentLaunch {
                id: "close-test".into(),
                name: "Close".into(),
                command: "/usr/bin/python3".into(),
                args: vec!["-c".into(), script.into(), mode.into()],
                env: Default::default(),
                inherit_env: Vec::new(),
                hub: None,
            },
            working_directory: directory.into(),
            terminal_auth: false,
            sandbox: None,
            resources: Default::default(),
            cancellation: Default::default(),
        })
        .await
        .unwrap()
}
#[test]
fn subprocess_activity_arrives_even_after_the_prompt_response() {
    use nocterm_ai::model::session::{SessionActivity, StopReason};

    let exercise = async {
        let directory = tempfile::tempdir().unwrap();
        let connection = connection("autonomous", directory.path()).await;
        let session = connection
            .commands
            .new_session(SessionOpen {
                working_directory: directory.path().to_path_buf(),
                endpoints: Vec::new(),
            })
            .await
            .unwrap();
        let result = connection
            .commands
            .prompt(PromptRequest {
                session: session.session.clone(),
                content: vec![nocterm_ai::model::content::Content::text("work")],
            })
            .await
            .unwrap();
        assert_eq!(result.stop_reason, StopReason::EndTurn);
        for expected in [
            Some(SessionActivity::Active),
            Some(SessionActivity::Idle),
            Some(SessionActivity::Active),
            None,
            Some(SessionActivity::Idle),
        ] {
            let AgentEvent::Session(event) = connection.events.recv().await.unwrap() else {
                panic!("expected an ACP session update");
            };
            assert_eq!(event.session, session.session);
            match (expected, event.update) {
                (Some(activity), SessionUpdate::SessionInfoUpdate(info)) => {
                    assert_eq!(info.activity, Some(activity))
                }
                (None, SessionUpdate::AgentMessageChunk(content)) => assert_eq!(
                    content,
                    nocterm_ai::model::content::Content::text("continuation")
                ),
                _ => panic!("unexpected update"),
            }
        }
        connection.commands.shutdown_gracefully().await.unwrap();
    };
    futures::executor::block_on(async {
        assert!(matches!(
            select(
                Box::pin(exercise),
                Box::pin(async_io::Timer::after(Duration::from_secs(5)))
            )
            .await,
            Either::Left(_)
        ));
    });
}

#[cfg(unix)]
#[test]
fn acknowledged_close_waits_for_the_foreground_event_barrier() {
    futures::executor::block_on(async {
        let directory = tempfile::tempdir().unwrap();
        let connection = connection("ok", directory.path()).await;
        let session = connection
            .commands
            .new_session(SessionOpen {
                working_directory: directory.path().to_path_buf(),
                endpoints: Vec::new(),
            })
            .await
            .unwrap();
        let close = connection.commands.close_session(session.session);
        let close = match select(
            close,
            Box::pin(async_io::Timer::after(Duration::from_millis(50))),
        )
        .await
        {
            Either::Left(_) => panic!("Close completed before earlier events were acknowledged"),
            Either::Right((_, close)) => close,
        };
        assert!(matches!(
            connection.events.recv().await.unwrap(),
            AgentEvent::Session(_)
        ));
        match connection.events.recv().await.unwrap() {
            AgentEvent::Barrier(ack) => {
                ack.send(()).unwrap();
            }
            _ => panic!("Expected FIFO event barrier after final session update"),
        }
        assert_eq!(close.await.unwrap(), CloseSessionOutcome::Closed);
        connection.commands.shutdown_gracefully().await.unwrap();
    });
}
#[cfg(unix)]
#[test]
fn unsupported_failed_and_hung_close_have_distinct_bounded_results() {
    futures::executor::block_on(async {
        for mode in ["unsupported", "error", "hang"] {
            let directory = tempfile::tempdir().unwrap();
            let connection = connection(mode, directory.path()).await;
            let session = connection
                .commands
                .new_session(SessionOpen {
                    working_directory: directory.path().to_path_buf(),
                    endpoints: Vec::new(),
                })
                .await
                .unwrap();
            let started = std::time::Instant::now();
            let outcome = connection.commands.close_session(session.session).await;
            match mode {
                "unsupported" => assert_eq!(outcome.unwrap(), CloseSessionOutcome::Unsupported),
                "error" => assert!(matches!(outcome, Err(AgentError::Rpc(_)))),
                "hang" => assert_eq!(outcome.unwrap(), CloseSessionOutcome::TimedOut),
                _ => unreachable!(),
            }
            assert!(started.elapsed() < Duration::from_secs(7));
            connection.commands.shutdown_gracefully().await.unwrap();
        }
    });
}
