use std::sync::Arc;

use gpui::TestAppContext;
use nocterm_hub_agents_model::HubChange;
use nocterm_hub_agents_model::testing::FakeHubAgents;
use nocterm_hubs_model::{HubAddress, HubId};

use crate::{AgentAccessError, AgentTarget, Deps, HubAgentsEvent, install};
use nocterm_ssh_keys::testing::{FakeAgentHosts, FakeAuthorizedKeys};

fn hub() -> HubId {
    HubId::from(HubAddress::parse("hub.example:7443").unwrap())
}

fn deps(fake: &FakeHubAgents) -> Deps {
    deps_over(fake, &FakeAgentHosts::default())
}

fn deps_over(fake: &FakeHubAgents, hosts: &FakeAgentHosts) -> Deps {
    Deps {
        directory: Arc::new(fake.clone()),
        servers: Arc::new(fake.clone()),
        changes: Arc::new(fake.clone()),
        hosts: Arc::new(hosts.clone()),
    }
}

fn web() -> AgentTarget {
    AgentTarget {
        connection: "web".into(),
        name: "Web".into(),
        host: "web.example".into(),
        port: 22,
        user: "deploy".into(),
    }
}

#[gpui::test]
fn a_tracked_hub_offers_its_agents_as_agents_a_chat_can_start(cx: &mut TestAppContext) {
    let fake = FakeHubAgents::new()
        .with_provider(&hub(), "Models", &["m1"])
        .with_agent(&hub(), "Ops", "m1");
    let installed = cx.update(|cx| install(deps(&fake), cx));
    let agents = installed.agents().clone();
    agents.update(cx, |agents, cx| agents.track(&hub(), cx));
    cx.run_until_parked();
    agents.read_with(cx, |agents, _| {
        assert_eq!(agents.agents(&hub()).len(), 1);
        let launches = agents.launches();
        assert_eq!(launches.len(), 1);
        assert_eq!(launches[0].name, "Ops");
        assert_eq!(launches[0].hub.as_ref().unwrap().hub, hub());
    });
    agents.update(cx, |agents, cx| agents.untrack(&hub(), cx));
    agents.read_with(cx, |agents, _| assert!(agents.launches().is_empty()));
}

#[gpui::test]
fn a_hub_chat_change_and_a_cache_publication_are_distinct_view_events(cx: &mut TestAppContext) {
    let fake = FakeHubAgents::new();
    let installed = cx.update(|cx| install(deps(&fake), cx));
    let agents = installed.agents().clone();
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let _subscription = cx.update({
        let seen = seen.clone();
        |cx| {
            cx.subscribe(&agents, move |_, event: &HubAgentsEvent, _| {
                seen.lock().unwrap().push(event.clone());
            })
        }
    });
    agents.update(cx, |agents, cx| agents.track(&hub(), cx));
    cx.run_until_parked();
    seen.lock().unwrap().clear();
    fake.changed(HubChange::Chats);
    cx.run_until_parked();
    fake.changed(HubChange::ChatCatalogPublished);
    cx.run_until_parked();
    assert_eq!(
        seen.lock().unwrap().as_slice(),
        &[
            HubAgentsEvent::ChatsChanged(hub()),
            HubAgentsEvent::ChatCatalogPublished(hub())
        ]
    );
}

#[gpui::test]
fn a_failed_listing_keeps_the_last_lists_and_says_why(cx: &mut TestAppContext) {
    let fake = FakeHubAgents::new()
        .with_provider(&hub(), "Models", &["m1"])
        .with_agent(&hub(), "Ops", "m1");
    let installed = cx.update(|cx| install(deps(&fake), cx));
    let agents = installed.agents().clone();
    agents.update(cx, |agents, cx| agents.track(&hub(), cx));
    cx.run_until_parked();
    fake.set_offline(true);
    agents.update(cx, |agents, cx| agents.refresh(&hub(), cx));
    cx.run_until_parked();
    agents.read_with(cx, |agents, _| {
        assert_eq!(agents.agents(&hub()).len(), 1);
        assert!(agents.problem(&hub()).is_some());
    });
}

#[gpui::test]
fn a_listing_that_failed_is_read_again_once_the_hub_answers(cx: &mut TestAppContext) {
    let fake = FakeHubAgents::new()
        .with_provider(&hub(), "Models", &["m1"])
        .with_agent(&hub(), "Ops", "m1");
    fake.set_offline(true);
    let installed = cx.update(|cx| install(deps(&fake), cx));
    let agents = installed.agents().clone();
    agents.update(cx, |agents, cx| agents.track(&hub(), cx));
    cx.run_until_parked();
    agents.read_with(cx, |agents, _| assert!(agents.problem(&hub()).is_some()));
    fake.set_offline(false);
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();
    agents.read_with(cx, |agents, _| {
        assert!(agents.problem(&hub()).is_none());
        assert_eq!(agents.agents(&hub()).len(), 1);
    });
}

#[gpui::test]
fn granting_access_writes_the_agent_key_line_and_records_the_server(cx: &mut TestAppContext) {
    let (fake, hosts) = (FakeHubAgents::new(), FakeAgentHosts::default());
    let file = FakeAuthorizedKeys::with_text("ssh-ed25519 AAAAown me\n");
    hosts.connect("web", "deploy", "web.example", file.clone());
    let agents = cx
        .update(|cx| install(deps_over(&fake, &hosts), cx))
        .agents()
        .clone();
    agents.update(cx, |agents, cx| agents.track(&hub(), cx));
    cx.run_until_parked();
    agents.read_with(cx, |agents, _| assert!(agents.session_open("web")));

    let granted = agents.update(cx, |agents, cx| agents.grant_access(&hub(), web(), cx));
    cx.run_until_parked();

    assert!(cx.foreground_executor().block_test(granted).is_ok());
    let text = file.text();
    assert!(text.starts_with("ssh-ed25519 AAAAown me\n"), "{text}");
    assert!(text.contains("AAAAkey0 nocterm-agents"), "{text}");
    agents.read_with(cx, |agents, _| {
        let server = agents
            .server_of(&hub(), &web())
            .expect("the server is recorded");
        assert_eq!(server.host_key_fingerprint, "ssh-ed25519 AAAAfakehostkey");
    });
}

#[gpui::test]
fn an_in_flight_listing_cannot_hide_a_newly_granted_server(cx: &mut TestAppContext) {
    let (fake, hosts) = (FakeHubAgents::new(), FakeAgentHosts::default());
    hosts.connect(
        "web",
        "deploy",
        "web.example",
        FakeAuthorizedKeys::with_text(""),
    );
    let agents = cx
        .update(|cx| install(deps_over(&fake, &hosts), cx))
        .agents()
        .clone();
    let hub = hub();
    let release = fake.pause_next_agent_listing();
    agents.update(cx, |agents, cx| agents.track(&hub, cx));
    cx.run_until_parked();
    let granted = agents.update(cx, |agents, cx| agents.grant_access(&hub, web(), cx));
    assert!(cx.foreground_executor().block_test(granted).is_ok());
    let observed = Arc::new(std::sync::Mutex::new(Vec::new()));
    let _subscription = cx.update(|cx| {
        let hub = hub.clone();
        let observed = observed.clone();
        cx.subscribe(&agents, move |agents, _: &HubAgentsEvent, cx| {
            observed
                .lock()
                .unwrap()
                .push(agents.read(cx).servers(&hub).len());
        })
    });

    release.send(()).unwrap();
    cx.run_until_parked();
    assert!(observed.lock().unwrap().iter().all(|&len| len == 1));
    agents.read_with(cx, |agents, _| assert_eq!(agents.servers(&hub).len(), 1));
    assert_eq!(
        fake.calls()
            .iter()
            .filter(|call| *call == "servers")
            .count(),
        2
    );
}

#[gpui::test]
fn access_needs_an_open_session_and_records_nothing_without_one(cx: &mut TestAppContext) {
    let fake = FakeHubAgents::new();
    let agents = cx.update(|cx| install(deps(&fake), cx)).agents().clone();
    agents.update(cx, |agents, cx| agents.track(&hub(), cx));
    cx.run_until_parked();
    agents.read_with(cx, |agents, _| assert!(!agents.session_open("web")));

    let granted = agents.update(cx, |agents, cx| agents.grant_access(&hub(), web(), cx));
    cx.run_until_parked();

    assert!(matches!(
        cx.foreground_executor().block_test(granted),
        Err(AgentAccessError::NotConnected)
    ));
    agents.read_with(cx, |agents, _| {
        assert!(agents.server_of(&hub(), &web()).is_none())
    });
}

#[gpui::test]
fn withdrawing_access_removes_only_the_agent_key_line_and_the_record(cx: &mut TestAppContext) {
    let (fake, hosts) = (FakeHubAgents::new(), FakeAgentHosts::default());
    let file = FakeAuthorizedKeys::with_text("ssh-ed25519 AAAAown me\n");
    hosts.connect("web", "deploy", "web.example", file.clone());
    let agents = cx
        .update(|cx| install(deps_over(&fake, &hosts), cx))
        .agents()
        .clone();
    agents.update(cx, |agents, cx| agents.track(&hub(), cx));
    let granted = agents.update(cx, |agents, cx| agents.grant_access(&hub(), web(), cx));
    cx.run_until_parked();
    assert!(cx.foreground_executor().block_test(granted).is_ok());

    let withdrawn = agents.update(cx, |agents, cx| agents.withdraw_access(&hub(), &web(), cx));
    cx.run_until_parked();

    assert!(matches!(
        cx.foreground_executor().block_test(withdrawn),
        Ok(Some(_))
    ));
    assert_eq!(file.text(), "ssh-ed25519 AAAAown me\n");
    agents.read_with(cx, |agents, _| {
        assert!(agents.server_of(&hub(), &web()).is_none())
    });
}

#[gpui::test]
fn a_server_connected_on_another_device_is_listed_after_its_hint(cx: &mut TestAppContext) {
    use nocterm_hub_agents_model::{HubServers as _, NewServer};
    let fake = FakeHubAgents::new();
    let installed = cx.update(|cx| install(deps(&fake), cx));
    let agents = installed.agents().clone();
    agents.update(cx, |agents, cx| agents.track(&hub(), cx));
    cx.run_until_parked();
    agents.read_with(cx, |agents, _| assert!(agents.servers(&hub()).is_empty()));
    let elsewhere = fake.add_server(
        &hub(),
        NewServer {
            name: "prod".into(),
            host: "prod.example".into(),
            port: 22,
            user: "ops".into(),
            host_key: String::new(),
        },
    );
    futures::executor::block_on(elsewhere).unwrap();
    fake.changed(HubChange::Servers);
    cx.run_until_parked();
    agents.read_with(cx, |agents, _| {
        assert_eq!(agents.servers(&hub())[0].name, "prod");
    });
}

#[gpui::test]
fn a_burst_of_listing_hints_refreshes_once_and_publishes_only_the_new_list(
    cx: &mut TestAppContext,
) {
    let hub = hub();
    let fake = FakeHubAgents::new()
        .with_provider(&hub, "Models", &["m1"])
        .with_agent(&hub, "Original", "m1");
    let agents = cx.update(|cx| install(deps(&fake), cx)).agents().clone();
    agents.update(cx, |agents, cx| agents.track(&hub, cx));
    cx.run_until_parked();
    let seen = Arc::new(std::sync::Mutex::new(Vec::new()));
    let _subscription = cx.update(|cx| {
        let seen = seen.clone();
        cx.subscribe(&agents, move |_, event: &HubAgentsEvent, _| {
            seen.lock().unwrap().push(event.clone());
        })
    });
    fake.clone().with_agent(&hub, "New", "m1");
    let before = fake.calls().len();
    for _ in 0..100 {
        fake.changed(HubChange::Agents);
        fake.changed(HubChange::Servers);
    }
    cx.run_until_parked();
    let first_calls = fake.calls().len() - before;
    for _ in 0..100 {
        fake.changed(HubChange::Agents);
    }
    cx.run_until_parked();
    let second_calls = fake.calls().len() - before - first_calls;

    agents.read_with(cx, |agents, _| {
        assert_eq!(agents.agents(&hub).last().unwrap().name, "New");
    });
    let received = seen.lock().unwrap();
    assert_eq!(first_calls, 2, "calls during the changed burst");
    assert_eq!(second_calls, 2, "calls during the unchanged burst");
    assert_eq!(received.as_slice(), &[HubAgentsEvent::Changed(hub)]);
}

#[gpui::test]
fn hints_during_a_listing_request_one_follow_up_with_the_latest_data(cx: &mut TestAppContext) {
    let hub = hub();
    let fake = FakeHubAgents::new()
        .with_provider(&hub, "Models", &["m1"])
        .with_agent(&hub, "Original", "m1");
    let agents = cx.update(|cx| install(deps(&fake), cx)).agents().clone();
    agents.update(cx, |agents, cx| agents.track(&hub, cx));
    cx.run_until_parked();

    let release = fake.pause_next_agent_listing();
    let before = fake.calls().len();
    fake.changed(HubChange::Agents);
    cx.run_until_parked();
    for _ in 0..100 {
        fake.changed(HubChange::Servers);
    }
    fake.clone().with_agent(&hub, "Latest", "m1");
    cx.run_until_parked();
    assert_eq!(
        &fake.calls()[before..],
        ["agents", "servers", "create_agent"]
    );

    release.send(()).unwrap();
    cx.run_until_parked();
    assert_eq!(
        &fake.calls()[before..],
        ["agents", "servers", "create_agent", "agents", "servers"]
    );
    agents.read_with(cx, |agents, _| {
        assert_eq!(agents.agents(&hub).last().unwrap().name, "Latest");
    });
}

#[gpui::test]
fn untracking_cancels_listing_work_even_when_the_hub_is_tracked_again(cx: &mut TestAppContext) {
    let hub = hub();
    let fake = FakeHubAgents::new().with_provider(&hub, "Models", &["m1"]);
    let agents = cx.update(|cx| install(deps(&fake), cx)).agents().clone();
    let release = fake.pause_next_agent_listing();
    agents.update(cx, |agents, cx| agents.track(&hub, cx));
    cx.run_until_parked();
    fake.changed(HubChange::Agents);
    cx.run_until_parked();
    agents.update(cx, |agents, cx| {
        agents.untrack(&hub, cx);
        agents.track(&hub, cx);
    });
    fake.clone().with_agent(&hub, "Current", "m1");
    cx.run_until_parked();
    assert!(release.send(()).is_err());
    assert_eq!(
        fake.calls().iter().filter(|call| *call == "agents").count(),
        2
    );
    agents.read_with(cx, |agents, _| {
        assert_eq!(agents.agents(&hub)[0].name, "Current");
    });
}

#[gpui::test]
fn reconnecting_reads_the_changes_missed_between_watches(cx: &mut TestAppContext) {
    let hub = hub();
    let fake = FakeHubAgents::new().with_provider(&hub, "Models", &["m1"]);
    let agents = cx.update(|cx| install(deps(&fake), cx)).agents().clone();
    agents.update(cx, |agents, cx| agents.track(&hub, cx));
    cx.run_until_parked();
    fake.close_watches();
    cx.run_until_parked();
    fake.clone().with_agent(&hub, "While disconnected", "m1");
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    cx.run_until_parked();

    assert_eq!(
        fake.calls().iter().filter(|call| *call == "agents").count(),
        2
    );
    agents.read_with(cx, |agents, _| {
        assert_eq!(agents.agents(&hub)[0].name, "While disconnected");
    });
}
