//! A hub chat's servers on a real hub: a server attached before the first message is attached
//! to the chat the message creates, every device reopens the chat with it, and detaching it
//! is stored at once. The agent, provider and server it records are removed again.

use super::{Hub, hub, links, sign_in};
use futures::executor::block_on;
use nocterm_ai::agents::AgentLaunch;
use nocterm_ai::history::ContextId;
use nocterm_ai::local_environment::{ChatScope, LocalEnvironment};
use nocterm_ai::model::content::{Content, Image};
use nocterm_ai::model::controls::{ConfigCategory, ConfigKind, ConfigOption, ConfigSetting};
use nocterm_ai::model::ids::SessionId;
use nocterm_ai::model::session::{
    PromptOutcome, PromptRequest, RestoreSession, SessionOpen, SessionUpdate, SetConfigOption,
    StopReason,
};
use nocterm_ai::{
    AgentCommands, AgentConnection, AgentConnector as _, AgentError, AgentEvent, ConnectRequest,
};
use nocterm_ai::{storage::ChatRepository as _, testing::InMemoryAgentRepository};
use nocterm_hub_agents_model::{
    AgentDraft, ApprovalMode, HubAgentDirectory as _, HubChange, HubChanges as _, HubServers as _,
    NewServer, ProviderDraft, ProviderKind,
};
use nocterm_hub_io::{HubAgentConnector, HubAgentsLink, HubChatRepository, HubLinks};
use std::sync::Arc;
use std::sync::mpsc::Receiver;
use std::time::{Duration, Instant};

/// A host key the hub accepts; no server answers with it, and none needs to.
const HOST_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";

/// The harness waits for `wire fixture ready`, delays ListChats on the server and creates
/// `start` in NOCTERM_CATALOG_WIRE_GATE. Creating `stop` ends the fixture after observation.
#[test]
#[ignore = "manual ListChats burst profile against an isolated Hub"]
fn measure_catalog_burst_while_the_hub_is_slow() {
    use std::io::Write as _;
    let hub = hub().expect("configure the private Hub fixture");
    let dir = tempfile::tempdir().unwrap();
    let links = links(&dir);
    sign_in(&links, &hub).unwrap();
    let partition = links
        .open_account(&hub.id())
        .unwrap()
        .local_source()
        .unwrap()
        .partition();
    let scope = ChatScope::new(LocalEnvironment::HubAccount(partition), ContextId::General);
    let repository = HubChatRepository::new(
        &links,
        Arc::new(InMemoryAgentRepository::default()),
        dir.path().join("catalog"),
    );
    let phase = std::path::PathBuf::from(std::env::var_os("NOCTERM_CATALOG_WIRE_GATE").unwrap());
    writeln!(std::io::stdout().lock(), "wire fixture ready").unwrap();
    wait_for_profile_gate(&phase.join("start"));
    let started = Instant::now();
    for _ in 0..100 {
        block_on(repository.catalog_in(scope.clone())).unwrap();
    }
    writeln!(
        std::io::stdout().lock(),
        "wire burst complete: {} us",
        started.elapsed().as_micros()
    )
    .unwrap();
    wait_for_profile_gate(&phase.join("stop"));
}

fn wait_for_profile_gate(path: &std::path::Path) {
    let limit = Instant::now() + Duration::from_secs(25);
    while !path.exists() {
        assert!(Instant::now() < limit, "timed out waiting for {path:?}");
        std::thread::sleep(Duration::from_millis(5));
    }
}

#[test]
#[ignore = "requires two isolated, independently signed-in Hub fixtures"]
fn refreshing_one_hub_does_not_request_another_hubs_catalog() {
    let first = hub().expect("configure the first private Hub fixture");
    let second = second_hub();
    let dir = tempfile::tempdir().unwrap();
    let links = links(&dir);
    sign_in(&links, &first).unwrap();
    sign_in(&links, &second).unwrap();
    let directory = HubAgentsLink::new(&links);
    let (agent, provider) = agent_record(&directory, &first, "https://models.example/v1");
    create_chat_without_sending(&links, &first, &agent);
    let mut reading_first = block_on(directory.watch(&first.id())).unwrap();
    let mut reading_second = block_on(directory.watch(&second.id())).unwrap();
    let repository = HubChatRepository::new(
        &links,
        Arc::new(InMemoryAgentRepository::default()),
        dir.path().join("catalog"),
    );
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    block_on(repository.catalog_in(hub_scope(&links, &first))).unwrap();
    let refreshed_first = runtime.block_on(async {
        tokio::time::timeout(Duration::from_secs(5), reading_first.next()).await
    });
    let changed_second = runtime.block_on(async {
        tokio::time::timeout(Duration::from_millis(750), reading_second.next()).await
    });
    if matches!(&changed_second, Ok(Ok(Some(HubChange::Chats)))) {
        block_on(repository.catalog_in(hub_scope(&links, &second))).unwrap();
        std::thread::sleep(Duration::from_millis(250));
    }
    block_on(directory.delete_agent(&first.id(), &agent.id)).unwrap();
    block_on(directory.delete_provider(&first.id(), &provider)).unwrap();
    assert_eq!(
        refreshed_first.unwrap().unwrap(),
        Some(HubChange::ChatCatalogPublished)
    );
    assert!(
        changed_second.is_err(),
        "the unrelated Hub stream stays idle"
    );
}

#[test]
#[ignore = "manual Hub catalog publication feedback profile"]
fn a_catalog_publication_can_be_read_without_fetching_it_again() {
    let hub = hub().expect("configure the private Hub fixture");
    let dir = tempfile::tempdir().unwrap();
    let links = links(&dir);
    sign_in(&links, &hub).unwrap();
    let directory = HubAgentsLink::new(&links);
    let (agent, provider) = agent_record(&directory, &hub, "https://models.example/v1");
    create_chat_without_sending(&links, &hub, &agent);
    let mut watcher = block_on(directory.watch(&hub.id())).unwrap();
    let repository = HubChatRepository::new(
        &links,
        Arc::new(InMemoryAgentRepository::default()),
        dir.path().join("catalog"),
    );
    let scope = hub_scope(&links, &hub);
    block_on(repository.catalog_in(scope.clone())).unwrap();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()
        .unwrap();
    let change = runtime
        .block_on(async { tokio::time::timeout(Duration::from_secs(5), watcher.next()).await })
        .unwrap()
        .unwrap();
    assert_eq!(change, Some(HubChange::ChatCatalogPublished));
    let rows = block_on(repository.catalog_cached_in(scope)).unwrap();
    assert_eq!(rows.len(), 1);
    std::thread::sleep(Duration::from_millis(250));
    block_on(directory.delete_agent(&hub.id(), &agent.id)).unwrap();
    block_on(directory.delete_provider(&hub.id(), &provider)).unwrap();
}

fn second_hub() -> Hub {
    let setting = |name: &str| std::env::var(name).expect("configure the second Hub fixture");
    Hub {
        address: setting("NOCTERM_HUB_B_ADDRESS").parse().unwrap(),
        fingerprint: setting("NOCTERM_HUB_B_FINGERPRINT").parse().unwrap(),
        username: setting("NOCTERM_HUB_B_USERNAME"),
        password: setting("NOCTERM_HUB_B_PASSWORD"),
    }
}

fn hub_scope(links: &HubLinks, hub: &Hub) -> ChatScope {
    let source = links
        .open_account(&hub.id())
        .unwrap()
        .local_source()
        .unwrap();
    ChatScope::new(
        LocalEnvironment::HubAccount(source.partition()),
        ContextId::General,
    )
}

fn create_chat_without_sending(
    links: &HubLinks,
    hub: &Hub,
    agent: &nocterm_hub_agents_model::HubAgent,
) -> SessionId {
    let launch = AgentLaunch::hub_agent(hub.id(), agent.id.to_string(), agent.name.clone());
    let commands = connect(links, &launch).commands;
    let opened = block_on(commands.new_session(SessionOpen {
        working_directory: std::env::temp_dir(),
        endpoints: Vec::new(),
    }))
    .unwrap();
    let error = block_on(commands.prompt(PromptRequest {
        session: opened.session.clone(),
        content: vec![Content::Image(Image::new("!", "image/png"))],
    }))
    .unwrap_err();
    assert!(error.to_string().contains("The image could not be read"));
    opened.session
}

fn connect(links: &HubLinks, launch: &AgentLaunch) -> AgentConnection {
    let request = ConnectRequest {
        launch: launch.clone(),
        working_directory: std::env::temp_dir(),
        terminal_auth: false,
        sandbox: None,
        resources: Default::default(),
        cancellation: Default::default(),
    };
    block_on(HubAgentConnector::new(links).connect(request)).expect("the hub agent connects")
}

/// Whether the options show the server flag `id`, and whether it is on.
fn flag(options: &[ConfigOption], id: &str) -> Option<bool> {
    options
        .iter()
        .find(|option| option.id.as_str() == format!("server:{id}"))
        .map(|option| {
            assert_eq!(option.category, Some(ConfigCategory::Server));
            matches!(option.kind, ConfigKind::Boolean(true))
        })
}

/// The chat as another device reopens it, once the hub has created it.
fn reopened(commands: &Arc<dyn AgentCommands>, chat: &SessionId) -> Vec<ConfigOption> {
    let deadline = Instant::now() + Duration::from_secs(20);
    loop {
        let restore = RestoreSession {
            session: chat.clone(),
            working_directory: std::env::temp_dir(),
            endpoints: Vec::new(),
            fork: false,
        };
        match block_on(commands.restore_session(restore)) {
            Ok(opened) => return opened.configuration.unwrap_or_default(),
            Err(error) if Instant::now() > deadline => panic!("the chat never opened: {error}"),
            Err(_) => std::thread::sleep(Duration::from_millis(200)),
        }
    }
}

#[test]
fn a_server_attached_before_the_first_message_stays_with_the_chat() {
    let Some(hub) = hub() else { return };
    let dir = tempfile::tempdir().unwrap();
    let links = links(&dir);
    sign_in(&links, &hub).expect("the account signs in");
    let directory = HubAgentsLink::new(&links);
    let (agent, provider, server) = records(&directory, &hub);
    let launch = AgentLaunch::hub_agent(hub.id(), agent.id.to_string(), agent.name.clone());

    let here = connect(&links, &launch).commands;
    let open = SessionOpen {
        working_directory: std::env::temp_dir(),
        endpoints: Vec::new(),
    };
    let opened = block_on(here.new_session(open)).expect("a new chat");
    let id = server.id.to_string();
    assert_eq!(flag(&opened.configuration.unwrap(), &id), Some(false));
    let attach = SetConfigOption {
        session: opened.session.clone(),
        config: format!("server:{id}").into(),
        setting: ConfigSetting::Boolean(true),
    };
    assert_eq!(
        flag(&block_on(here.set_config_option(attach)).unwrap(), &id),
        Some(true)
    );
    // The first message creates the chat; its answer does not matter here.
    let prompt = here.prompt(PromptRequest {
        session: opened.session.clone(),
        content: vec![Content::text("hello")],
    });
    std::thread::spawn(move || drop(block_on(prompt)));

    let elsewhere = connect(&links, &launch).commands;
    assert_eq!(
        flag(&reopened(&elsewhere, &opened.session), &id),
        Some(true)
    );
    let detach = SetConfigOption {
        session: opened.session.clone(),
        config: format!("server:{id}").into(),
        setting: ConfigSetting::Boolean(false),
    };
    assert_eq!(
        flag(&block_on(here.set_config_option(detach)).unwrap(), &id),
        Some(false)
    );
    let again = connect(&links, &launch).commands;
    assert_eq!(flag(&reopened(&again, &opened.session), &id), Some(false));

    block_on(directory.remove_server(&hub.id(), &server.id)).expect("the server is removed");
    block_on(directory.delete_agent(&hub.id(), &agent.id)).expect("the agent is removed");
    block_on(directory.delete_provider(&hub.id(), &provider)).expect("the provider is removed");
    let _ = block_on(nocterm_hubs_model::HubSignIn::sign_out(&*links, &hub.id()));
}

#[test]
fn detaching_a_server_is_saved_after_the_first_attachment_fails() {
    let Some(hub) = hub() else { return };
    let dir = tempfile::tempdir().unwrap();
    let links = links(&dir);
    sign_in(&links, &hub).expect("the account signs in");
    let directory = HubAgentsLink::new(&links);
    let (agent, provider, server) = records(&directory, &hub);
    let launch = AgentLaunch::hub_agent(hub.id(), agent.id.to_string(), agent.name.clone());
    let here = connect(&links, &launch).commands;
    let opened = block_on(here.new_session(SessionOpen {
        working_directory: std::env::temp_dir(),
        endpoints: Vec::new(),
    }))
    .unwrap();
    let id = server.id.to_string();
    let changed = |attached| SetConfigOption {
        session: opened.session.clone(),
        config: format!("server:{id}").into(),
        setting: ConfigSetting::Boolean(attached),
    };
    assert_eq!(
        flag(
            &block_on(here.set_config_option(changed(true))).unwrap(),
            &id
        ),
        Some(true)
    );
    reject_then_correct_first_model(&here, &opened.session);
    let invalid = || PromptRequest {
        session: opened.session.clone(),
        content: vec![Content::Image(Image::new("!", "image/png"))],
    };
    for _ in 0..3 {
        let error = block_on(here.prompt(invalid())).unwrap_err();
        assert!(error.to_string().contains("The image could not be read"));
    }
    let elsewhere = connect(&links, &launch).commands;
    assert_eq!(
        flag(&reopened(&elsewhere, &opened.session), &id),
        Some(true)
    );
    assert_eq!(
        flag(
            &block_on(here.set_config_option(changed(false))).unwrap(),
            &id
        ),
        Some(false)
    );
    assert_eq!(
        flag(&reopened(&elsewhere, &opened.session), &id),
        Some(false)
    );

    block_on(directory.remove_server(&hub.id(), &server.id)).unwrap();
    block_on(directory.delete_agent(&hub.id(), &agent.id)).unwrap();
    block_on(directory.delete_provider(&hub.id(), &provider)).unwrap();
}

fn reject_then_correct_first_model(commands: &Arc<dyn AgentCommands>, session: &SessionId) {
    let model = |name: &str| SetConfigOption {
        session: session.clone(),
        config: "model".into(),
        setting: ConfigSetting::Choice(name.into()),
    };
    block_on(commands.set_config_option(model("missing"))).unwrap();
    let rejected = block_on(commands.prompt(PromptRequest {
        session: session.clone(),
        content: vec![Content::text("hello")],
    }));
    assert!(matches!(rejected, Err(AgentError::Io(_))));
    let absent = block_on(commands.restore_session(RestoreSession {
        session: session.clone(),
        working_directory: std::env::temp_dir(),
        endpoints: Vec::new(),
        fork: false,
    }));
    assert!(matches!(absent, Err(AgentError::Io(message))
        if message == nocterm_hubs_model::HubError::NotFound.to_string()));
    block_on(commands.set_config_option(model("m1"))).unwrap();
}

/// The fixture's OpenAI-compatible endpoint streams "Hub λ", " 中" and " 🐈" as separate
/// deltas, pausing beyond the worker's debounce interval after each delta.
#[test]
#[ignore = "requires the isolated Hub streaming provider at NOCTERM_HUB_STREAM_PROVIDER_URL"]
fn a_streamed_model_answer_reaches_the_chat_once() {
    let chunks = streamed_answer("hello", None);
    assert!(chunks.len() > 1, "the answer arrived in multiple chunks");
    assert_eq!(chunks.concat(), "Hub λ 中 🐈");
}

/// The fixture streams 96 ordered 8 KiB parts, each with its decimal index at the start.
#[test]
#[ignore = "manual queue profile against the isolated Hub streaming provider"]
fn measure_streamed_answer_with_a_paused_receiver() {
    let chunks = streamed_answer("queue profile", Some(Duration::from_secs(9)));
    let expected: String = (0..96)
        .map(|part| format!("{part:04}{}", "λ".repeat(4094)))
        .collect();
    assert!(chunks.len() > 1, "the answer arrived in multiple chunks");
    assert_eq!(chunks.concat(), expected);
}

/// A transparent proxy disconnects Watch mid-answer while the provider continues.
/// The fixture streams 144 × 6 KiB, within Hub's durable item limit.
#[test]
#[ignore = "requires the isolated Hub streaming and disconnect fixture"]
fn reconnecting_mid_answer_recovers_all_durable_text() {
    let chunks = streamed_answer("reconnect profile", Some(Duration::from_secs(10)));
    let expected: String = (0..144)
        .map(|part| format!("{part:04}{}", "λ".repeat(3070)))
        .collect();
    assert!(chunks.len() > 1, "a prefix was visible before reconnect");
    assert!(
        chunks.concat() == expected,
        "the complete answer appears exactly once"
    );
}

/// A larger stream exceeds both Hub's draft window and durable item limit.
#[test]
#[ignore = "requires the isolated Hub streaming and disconnect fixture"]
fn reconnecting_to_an_oversized_answer_keeps_the_visible_prefix() {
    let chunks = streamed_answer("oversized profile", Some(Duration::from_secs(10)));
    let expected: String = (0..144)
        .map(|part| format!("{part:04}{}", "λ".repeat(12286)))
        .collect();
    let shown = chunks.concat();
    assert!(
        shown.len() > 1024 * 1024,
        "the visible draft exceeds the Hub snapshot"
    );
    assert!(
        expected.starts_with(&shown),
        "no text is duplicated or reordered"
    );
}

#[test]
#[ignore = "requires the isolated Hub streaming provider"]
fn closing_a_chat_with_a_full_receiver_releases_the_pending_prompt() {
    with_streamed_prompt("queue profile", None, |connection, session, done| {
        let deadline = Instant::now() + Duration::from_secs(12);
        while !connection.events.is_full() {
            assert!(Instant::now() < deadline, "the receiver never filled");
            std::thread::sleep(Duration::from_millis(10));
        }
        block_on(connection.commands.close_session(session.clone())).unwrap();
        let error = done
            .recv_timeout(Duration::from_secs(2))
            .expect("closing the chat releases its waiter")
            .unwrap_err();
        assert!(error.to_string().contains("chat closed"));
        connection.commands.cancel(session.clone());
    });
}

/// The isolated Hub seeds 621 consecutive transcript items when this test creates its chat.
/// A wide fixture additionally appends NOCTERM_HUB_BACKLOG_PADDING ASCII bytes to each item.
#[test]
#[ignore = "requires the isolated Hub fixture with a large backlog on chat creation"]
fn a_large_watch_backlog_reaches_the_open_chat_in_order() {
    let hub = hub().expect("configure the private Hub fixture");
    let dir = tempfile::tempdir().unwrap();
    let links = links(&dir);
    sign_in(&links, &hub).unwrap();
    let directory = HubAgentsLink::new(&links);
    let (agent, provider) = agent_record(&directory, &hub, "https://models.example/v1");
    let launch = AgentLaunch::hub_agent(hub.id(), agent.id.to_string(), agent.name);
    let connection = connect(&links, &launch);
    let opened = block_on(connection.commands.new_session(SessionOpen {
        working_directory: std::env::temp_dir(),
        endpoints: Vec::new(),
    }))
    .unwrap();
    let started = Instant::now();
    let rejected = block_on(connection.commands.prompt(PromptRequest {
        session: opened.session.clone(),
        content: vec![Content::Image(Image::new("!", "image/png"))],
    }))
    .unwrap_err();
    assert!(rejected.to_string().contains("The image could not be read"));

    let received = read_backlog(&connection, &opened.session, started);
    block_on(directory.delete_agent(&hub.id(), &agent.id)).unwrap();
    block_on(directory.delete_provider(&hub.id(), &provider)).unwrap();
    assert_backlog(received);
}

#[test]
#[ignore = "requires the isolated Hub fixture with seeded chat history"]
fn a_seeded_hub_chat_restores_its_history_in_order() {
    let hub = hub().expect("configure the private Hub fixture");
    let dir = tempfile::tempdir().unwrap();
    let links = links(&dir);
    sign_in(&links, &hub).unwrap();
    let directory = HubAgentsLink::new(&links);
    let (agent, provider) = agent_record(&directory, &hub, "https://models.example/v1");
    let session = create_chat_without_sending(&links, &hub, &agent);
    let launch = AgentLaunch::hub_agent(hub.id(), agent.id.to_string(), agent.name);
    let connection = connect(&links, &launch);
    let result = block_on(connection.commands.restore_session(RestoreSession {
        session,
        working_directory: std::env::temp_dir(),
        endpoints: Vec::new(),
        fork: false,
    }));
    block_on(directory.delete_agent(&hub.id(), &agent.id)).unwrap();
    block_on(directory.delete_provider(&hub.id(), &provider)).unwrap();
    let restored = result.expect("a seeded chat restores its transcript");
    let received = restored
        .history
        .expect("a Hub chat supplies the reopened history")
        .into_iter()
        .map(|update| match update {
            SessionUpdate::AgentMessageChunk(Content::Text(chunk)) => chunk.text,
            _ => panic!("the seeded history contains only text"),
        })
        .collect();
    assert_backlog(received);
}

fn assert_backlog(received: Vec<String>) {
    assert_eq!(received.len(), 621);
    let padding = std::env::var("NOCTERM_HUB_BACKLOG_PADDING")
        .map(|size| size.parse().unwrap())
        .unwrap_or(0);
    let padding = "x".repeat(padding);
    for (index, text) in received.into_iter().enumerate() {
        let prefix = format!("{:04} λ", index + 1);
        assert_eq!(text.strip_suffix(&padding), Some(prefix.as_str()));
    }
}

fn read_backlog(
    connection: &AgentConnection,
    session: &SessionId,
    started: Instant,
) -> Vec<String> {
    let mut received = Vec::new();
    while started.elapsed() < Duration::from_secs(11) && received.len() < 621 {
        match connection.events.try_recv() {
            Ok(AgentEvent::Session(notice)) if &notice.session == session => {
                if let SessionUpdate::AgentMessageChunk(Content::Text(text)) = notice.update {
                    received.push(text.text);
                }
            }
            Ok(_) => {}
            Err(async_channel::TryRecvError::Empty) => std::thread::sleep(Duration::from_millis(2)),
            Err(async_channel::TryRecvError::Closed) => break,
        }
    }
    use std::io::Write as _;
    writeln!(
        std::io::stdout().lock(),
        "watch backlog: {} items in {:?}",
        received.len(),
        started.elapsed()
    )
    .unwrap();
    received
}

fn streamed_answer(prompt: &str, pause: Option<Duration>) -> Vec<String> {
    with_streamed_prompt(prompt, pause, |connection, session, done| {
        let (outcome, chunks) = receive_answer(connection, session, done);
        assert_eq!(outcome.stop_reason, StopReason::EndTurn);
        chunks
    })
}

fn with_streamed_prompt<T>(
    prompt: &str,
    pause: Option<Duration>,
    check: impl FnOnce(&AgentConnection, &SessionId, &Receiver<Result<PromptOutcome, AgentError>>) -> T,
) -> T {
    use std::io::{Write as _, stdout};
    let hub = hub().expect("configure the private Hub fixture");
    let url = std::env::var("NOCTERM_HUB_STREAM_PROVIDER_URL").expect("configure the stub model");
    let dir = tempfile::tempdir().unwrap();
    let links = links(&dir);
    sign_in(&links, &hub).unwrap();
    let directory = HubAgentsLink::new(&links);
    let (agent, provider) = agent_record(&directory, &hub, &url);
    let launch = AgentLaunch::hub_agent(hub.id(), agent.id.to_string(), agent.name.clone());
    let connection = connect(&links, &launch);
    let opened = block_on(connection.commands.new_session(SessionOpen {
        working_directory: std::env::temp_dir(),
        endpoints: Vec::new(),
    }))
    .unwrap();
    if pause.is_some() {
        writeln!(stdout().lock(), "draft profile begin paused receiver").unwrap();
    }
    let result = connection.commands.prompt(PromptRequest {
        session: opened.session.clone(),
        content: vec![Content::text(prompt)],
    });
    let (send, done) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = send.send(block_on(result));
    });
    if let Some(pause) = pause {
        std::thread::sleep(pause);
        let queued = connection.events.len();
        writeln!(
            stdout().lock(),
            "draft profile end paused receiver; queued={queued}"
        )
        .unwrap();
    }
    let checked = check(&connection, &opened.session, &done);
    block_on(directory.delete_agent(&hub.id(), &agent.id)).unwrap();
    block_on(directory.delete_provider(&hub.id(), &provider)).unwrap();
    checked
}

fn receive_answer(
    connection: &AgentConnection,
    session: &SessionId,
    done: &Receiver<Result<PromptOutcome, AgentError>>,
) -> (PromptOutcome, Vec<String>) {
    use std::sync::mpsc::RecvTimeoutError;
    let deadline = Instant::now() + Duration::from_secs(20);
    let mut chunks = Vec::new();
    loop {
        let outcome = done.recv_timeout(Duration::from_millis(5));
        while let Ok(event) = connection.events.try_recv() {
            if let AgentEvent::Session(notice) = event
                && &notice.session == session
                && let SessionUpdate::AgentMessageChunk(Content::Text(text)) = notice.update
            {
                chunks.push(text.text);
            }
        }
        match outcome {
            Ok(result) => return (result.unwrap(), chunks),
            Err(RecvTimeoutError::Timeout) if Instant::now() < deadline => {}
            Err(error) => panic!("the streamed answer did not finish: {error}"),
        }
    }
}

fn agent_record(
    directory: &HubAgentsLink,
    hub: &Hub,
    base_url: &str,
) -> (
    nocterm_hub_agents_model::HubAgent,
    nocterm_hub_agents_model::ProviderId,
) {
    let provider = block_on(directory.create_provider(
        &hub.id(),
        ProviderDraft {
            kind: ProviderKind::OpenAi,
            name: "Stub".into(),
            base_url: base_url.into(),
            models: vec!["m1".into()],
            api_key: None,
        },
    ))
    .expect("a provider");
    let agent = block_on(directory.create_agent(
        &hub.id(),
        AgentDraft {
            name: "Ops".into(),
            instructions: String::new(),
            provider: Some(provider.id.clone()),
            model: "m1".into(),
            models: vec!["m1".into()],
            approval: ApprovalMode::Auto,
            servers: Vec::new(),
        },
    ))
    .expect("an agent");
    (agent, provider.id)
}

/// An agent with a provider, and a server of the account, as the web panel makes them.
fn records(
    directory: &HubAgentsLink,
    hub: &Hub,
) -> (
    nocterm_hub_agents_model::HubAgent,
    nocterm_hub_agents_model::ProviderId,
    nocterm_hub_agents_model::HubServer,
) {
    let (agent, provider) = agent_record(directory, hub, "https://models.example/v1");
    let server = block_on(directory.add_server(
        &hub.id(),
        NewServer {
            name: "build".into(),
            host: format!("{}.example", agent.id),
            port: 22,
            user: "ops".into(),
            host_key: HOST_KEY.into(),
        },
    ))
    .expect("a server");
    (agent, provider, server)
}

#[test]
fn live_and_reopened_messages_show_the_original_images_on_each_side_of_the_text() {
    use nocterm_ai::model::session::TurnActivity;

    let Some(hub) = hub() else { return };
    let dir = tempfile::tempdir().unwrap();
    let links = links(&dir);
    sign_in(&links, &hub).unwrap();
    let directory = HubAgentsLink::new(&links);
    let (agent, provider) = agent_record(&directory, &hub, "https://models.example/v1");
    let session = create_chat_without_sending(&links, &hub, &agent);
    let launch = AgentLaunch::hub_agent(hub.id(), agent.id.to_string(), agent.name);
    let here = connect(&links, &launch);
    let elsewhere = connect(&links, &launch);
    reopened(&here.commands, &session);
    reopened(&elsewhere.commands, &session);
    let content = vec![
        Content::Image(Image::new(
            "iVBORw0KGgoAAAANSUhEUgAAAAIAAAACCAYAAABytg0kAAAAEUlEQVR4nGPgUbL4D8IMMAYALGgFldJRhbgAAAAASUVORK5CYII=",
            "image/png",
        )),
        Content::text("между 🐈"),
        Content::Image(Image::new(
            "R0lGODlhAQABAIAAAAAAAP///ywAAAAAAQABAAACAUwAOw==",
            "image/gif",
        )),
    ];
    let prompt = here.commands.prompt(PromptRequest {
        session: session.clone(),
        content: content.clone(),
    });
    let send = std::thread::spawn(move || block_on(prompt));
    let deadline = Instant::now() + Duration::from_secs(15);
    let live = loop {
        assert!(Instant::now() < deadline, "the live message never arrived");
        if let Ok(AgentEvent::Session(notice)) = elsewhere.events.try_recv()
            && let SessionUpdate::Turn(TurnActivity::Started { prompt }) = notice.update
            && !prompt.is_empty()
        {
            break prompt;
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    let restored = block_on(elsewhere.commands.restore_session(RestoreSession {
        session: session.clone(),
        working_directory: std::env::temp_dir(),
        endpoints: Vec::new(),
        fork: false,
    }))
    .unwrap();
    block_on(here.commands.close_session(session)).unwrap();
    let _ = send.join().unwrap();
    block_on(directory.delete_agent(&hub.id(), &agent.id)).unwrap();
    block_on(directory.delete_provider(&hub.id(), &provider)).unwrap();
    assert_eq!(live, content);
    let chunks = restored
        .history
        .unwrap()
        .into_iter()
        .filter_map(|update| match update {
            SessionUpdate::UserMessageChunk(part) => Some(part),
            _ => None,
        })
        .collect::<Vec<_>>();
    assert_eq!(chunks, content);
}
