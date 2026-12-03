#![cfg(unix)]
use super::*;
use nocterm_ai::{AgentLaunch, CloseSessionOutcome};

const SUBPROCESS_FIXTURE: &str = r#"
import json, sys, time
from pathlib import Path
mode = sys.argv[1]
def update(text):
    return {'jsonrpc':'2.0','method':'session/update','params':{'sessionId':'s1','update':{'sessionUpdate':'agent_message_chunk','content':{'type':'text','text':text}}}}
def activity(state):
    return {'jsonrpc':'2.0','method':'session/update','params':{'sessionId':'s1','update':{'sessionUpdate':'session_info_update','_meta':{'codex':{'threadStatus':{'type':state}}}}}}
pause_next_read = False
prompts = []
while True:
    prefix = b''
    if pause_next_read:
        pause_next_read = False
        prefix = sys.stdin.buffer.read1(16)
        print(json.dumps(update('reading request')), flush=True)
        deadline = time.monotonic() + 10
        while not Path('resume-read').exists():
            assert time.monotonic() < deadline, 'client did not deliver the update during the write'
            time.sleep(0.005)
    line = prefix + sys.stdin.buffer.readline()
    if not line: break
    request = json.loads(line)
    method = request['method']
    if 'id' not in request:
        if mode == 'queued-cancel' and method == '$/cancel_request':
            assert len(prompts) == 2 and request['params']['requestId'] == prompts[1], request
            print(json.dumps(update('cancel matched the queued prompt')), flush=True)
        continue
    if method == 'initialize':
        result = {'protocolVersion':1,'agentCapabilities': {} if mode == 'unsupported' else {'sessionCapabilities':{'close':{}}}}
    elif method == 'session/new':
        result = {'sessionId':'s1'}
        pause_next_read = mode in ('backpressure', 'queued-cancel')
    elif method == 'session/prompt' and mode == 'batch':
        calls = [{'jsonrpc':'2.0','method':'test/missing','id':token} for token in ('first','second')]
        print(json.dumps([update('one'), calls[0], update('two'), calls[1]]), flush=True)
        replies = json.loads(sys.stdin.buffer.readline())
        assert isinstance(replies, list) and len(replies) == 2, replies
        assert {reply['id']: reply['error']['code'] for reply in replies} == {'first':-32601,'second':-32601}, replies
        result = {'stopReason':'end_turn'}
    elif method == 'session/prompt' and mode == 'autonomous':
        print(json.dumps(activity('active')), flush=True)
        print(json.dumps(activity('idle')), flush=True)
        print(json.dumps({'jsonrpc':'2.0','id':request['id'],'result':{'stopReason':'end_turn'}}),flush=True)
        print(json.dumps(activity('active')), flush=True)
        print(json.dumps(update('continuation')), flush=True)
        print(json.dumps(activity('idle')), flush=True)
        continue
    elif method == 'session/prompt' and mode == 'bench-text':
        assert request['params']['prompt'] == [{'type':'text','text':'latency fixture'}]
        result = {'stopReason':'end_turn'}
    elif method == 'session/prompt':
        blocks = request['params']['prompt']
        assert blocks[0]['text'] == 'keep the original images'
        assert len(blocks) == 5
        expected = 'A' * 6990507 + '='
        assert all(block['type'] == 'image' and block['mimeType'] == 'image/png'
                   and block['data'] == expected for block in blocks[1:])
        prompts.append(request['id'])
        result = {'stopReason':'end_turn'}
    elif method == 'session/close':
        if mode == 'hang': continue
        if mode == 'error':
            print(json.dumps({'jsonrpc':'2.0','id':request['id'],'error':{'code':-32603,'message':'close rejected'}}),flush=True)
            continue
        print(json.dumps(update('final chunk')),flush=True)
        result = {}
    else: raise Exception(method)
    print(json.dumps({'jsonrpc':'2.0','id':request['id'],'result':result}),flush=True)
"#;

async fn connection(mode: &str, directory: &std::path::Path) -> AgentConnection {
    AcpConnector::unmanaged()
        .connect(ConnectRequest {
            launch: AgentLaunch {
                id: "close-test".into(),
                name: "Close".into(),
                command: "/usr/bin/python3".into(),
                args: vec!["-c".into(), SUBPROCESS_FIXTURE.into(), mode.into()],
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
fn subprocess_batches_keep_update_order_and_group_replies() {
    use nocterm_ai::model::{content::Content, session::StopReason};

    let exercise = async {
        let directory = tempfile::tempdir().unwrap();
        let connection = connection("batch", directory.path()).await;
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
                session: session.session,
                content: vec![Content::text("batch")],
            })
            .await
            .unwrap();
        assert_eq!(result.stop_reason, StopReason::EndTurn);
        for expected in [Content::text("one"), Content::text("two")] {
            let AgentEvent::Session(event) = connection.events.recv().await.unwrap() else {
                panic!("expected an ACP session update");
            };
            assert_eq!(event.update, SessionUpdate::AgentMessageChunk(expected));
        }
        connection.commands.shutdown_gracefully().await.unwrap();
    };
    futures::executor::block_on(async {
        assert!(matches!(
            select(
                Box::pin(exercise),
                Box::pin(async_io::Timer::after(Duration::from_secs(5))),
            )
            .await,
            Either::Left(_)
        ));
    });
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

#[test]
fn sends_a_full_composer_image_budget_to_the_agent() {
    use nocterm_ai::model::session::StopReason;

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
        let result = connection
            .commands
            .prompt(PromptRequest {
                session: session.session,
                content: full_budget_content(),
            })
            .await;
        connection.commands.shutdown_gracefully().await.unwrap();
        assert_eq!(result.unwrap().stop_reason, StopReason::EndTurn);
    });
}

#[test]
fn delivers_agent_updates_while_a_large_prompt_waits_for_the_peer_to_read() {
    use nocterm_ai::model::{content::Content, session::StopReason};

    let exercise = async {
        let directory = tempfile::tempdir().unwrap();
        let connection = connection("backpressure", directory.path()).await;
        let session = connection
            .commands
            .new_session(SessionOpen {
                working_directory: directory.path().to_path_buf(),
                endpoints: Vec::new(),
            })
            .await
            .unwrap();
        let prompt = connection.commands.prompt(PromptRequest {
            session: session.session,
            content: full_budget_content(),
        });
        let unblock_agent = async {
            let AgentEvent::Session(event) = connection.events.recv().await.unwrap() else {
                panic!("expected a session update while the write was waiting");
            };
            assert_eq!(
                event.update,
                SessionUpdate::AgentMessageChunk(Content::text("reading request"))
            );
            std::fs::write(directory.path().join("resume-read"), []).unwrap();
        };
        let (response, ()) = futures::join!(prompt, unblock_agent);
        assert_eq!(response.unwrap().stop_reason, StopReason::EndTurn);
        connection.commands.shutdown_gracefully().await.unwrap();
    };
    futures::executor::block_on(async {
        assert!(matches!(
            select(
                Box::pin(exercise),
                Box::pin(async_io::Timer::after(Duration::from_secs(10))),
            )
            .await,
            Either::Left(_)
        ));
    });
}

#[test]
fn dropping_a_queued_large_prompt_cancels_the_matching_request() {
    use nocterm_ai::model::{content::Content, session::StopReason};

    let exercise = async {
        let directory = tempfile::tempdir().unwrap();
        let connection = connection("queued-cancel", directory.path()).await;
        let session = connection
            .commands
            .new_session(SessionOpen {
                working_directory: directory.path().to_path_buf(),
                endpoints: Vec::new(),
            })
            .await
            .unwrap();
        let content = full_budget_content();
        let mut first = connection.commands.prompt(PromptRequest {
            session: session.session.clone(),
            content: content.clone(),
        });
        assert!(futures::poll!(&mut first).is_pending());
        assert!(matches!(
            connection.events.recv().await.unwrap(),
            AgentEvent::Session(_)
        ));
        let mut second = connection.commands.prompt(PromptRequest {
            session: session.session,
            content,
        });
        assert!(futures::poll!(&mut second).is_pending());
        drop(second);
        std::fs::write(directory.path().join("resume-read"), []).unwrap();

        assert_eq!(first.await.unwrap().stop_reason, StopReason::EndTurn);
        let AgentEvent::Session(event) = connection.events.recv().await.unwrap() else {
            panic!("expected the agent's acknowledgement of cancellation");
        };
        assert_eq!(
            event.update,
            SessionUpdate::AgentMessageChunk(Content::text("cancel matched the queued prompt"))
        );
        connection.commands.shutdown_gracefully().await.unwrap();
    };
    futures::executor::block_on(async {
        assert!(matches!(
            select(
                Box::pin(exercise),
                Box::pin(async_io::Timer::after(Duration::from_secs(10)))
            )
            .await,
            Either::Left(_)
        ));
    });
}

fn full_budget_content() -> Vec<nocterm_ai::model::content::Content> {
    use nocterm_ai::{
        images::{MAX_IMAGE_BYTES, MAX_TOTAL_IMAGE_BYTES},
        model::content::{Content, Image},
    };
    let encoded_size = MAX_IMAGE_BYTES.div_ceil(3) * 4;
    let image = Content::Image(Image::new("A".repeat(encoded_size - 1) + "=", "image/png"));
    let mut content = vec![Content::text("keep the original images")];
    content.extend(std::iter::repeat_n(
        image,
        MAX_TOTAL_IMAGE_BYTES / MAX_IMAGE_BYTES,
    ));
    content
}

#[test]
#[ignore = "release performance fixture for a native ACP subprocess request and reply"]
fn measure_subprocess_prompt_roundtrip() {
    use nocterm_ai::model::{content::Content, session::StopReason};
    use std::{io::Write as _, time::Instant};

    futures::executor::block_on(async {
        for (mode, content, repetitions) in [
            ("bench-text", vec![Content::text("latency fixture")], 50),
            ("ok", full_budget_content(), 12),
        ] {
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
            let mut timings = Vec::with_capacity(repetitions);
            for _ in 0..repetitions {
                let prompt = PromptRequest {
                    session: session.session.clone(),
                    content: content.clone(),
                };
                let start = Instant::now();
                let reply = connection.commands.prompt(prompt).await.unwrap();
                timings.push(start.elapsed());
                assert_eq!(reply.stop_reason, StopReason::EndTurn);
            }
            connection.commands.shutdown_gracefully().await.unwrap();
            timings.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "{mode}: {repetitions} requests, median {:?}, max {:?}",
                timings[repetitions / 2],
                timings[repetitions - 1],
            )
            .unwrap();
        }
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
