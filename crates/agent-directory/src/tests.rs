use super::*;
use gpui::TestAppContext;
use nocterm_ai::{
    AgentServerSettings,
    agents::{AgentSource, LaunchDefaults},
};

const ALPHA: AgentProfile = AgentProfile::new(
    "alpha",
    "Alpha",
    LaunchDefaults::new("alpha", &["acp"], &[]),
)
.recognized_by(&["alpha"]);

fn handle(cx: &mut TestAppContext) -> AgentsHandle {
    cx.update(|cx| {
        let settings = nocterm_store::SettingsConfig::in_memory(Default::default()).install(cx);
        AgentsHandle::new(AgentCatalog::new([ALPHA]).unwrap(), settings, cx)
    })
}

#[gpui::test]
async fn available_agents_follow_the_current_settings(cx: &mut TestAppContext) {
    let agents = handle(cx);
    cx.update(|cx| {
        assert_eq!(
            agents.get("alpha", cx).unwrap().source(),
            AgentSource::Builtin
        );
        assert!(agents.get("custom", cx).is_none());
    });
    cx.update(|cx| {
        agents.settings.update::<AiSettings>(cx, |ai| {
            ai.agents.insert(
                "alpha".into(),
                AgentServerSettings {
                    enabled: false,
                    ..Default::default()
                },
            );
            ai.agents.insert(
                "custom".into(),
                AgentServerSettings {
                    command: Some("/opt/alpha/run".into()),
                    ..Default::default()
                },
            );
        })
    })
    .await
    .unwrap();
    cx.update(|cx| {
        assert!(agents.get("alpha", cx).is_none());
        assert_eq!(agents.profile("alpha", cx), Some(ALPHA));
        let custom = agents.get("custom", cx).unwrap();
        assert_eq!(custom.source(), AgentSource::Custom);
        assert_eq!(agents.profile("custom", cx), Some(ALPHA));
        assert_eq!(agents.catalog().iter().count(), 1);
    });
}

#[gpui::test]
async fn the_agents_of_signed_in_hubs_are_available_beside_the_local_ones(cx: &mut TestAppContext) {
    use nocterm_hubs_model::{HubAddress, HubId};
    let hub = HubId::from(HubAddress::parse("hub.example:7443").unwrap());
    let launch = nocterm_ai::agents::AgentLaunch::hub_agent(hub, "a1".into(), "Ops".into());
    let id = launch.id.clone();
    let agents = handle(cx).with_hub_agents(std::rc::Rc::new(move |_| vec![launch.clone()]));
    cx.update(|cx| {
        assert_eq!(agents.get(&id, cx).unwrap().source(), AgentSource::Hub);
        assert!(agents.get("alpha", cx).is_some());
    });
}

#[gpui::test]
#[ignore = "release profile of one-agent lookup through AgentsHandle"]
async fn measure_agent_directory_lookup(cx: &mut TestAppContext) {
    use std::{hint::black_box, io::Write as _, time::Instant};
    let count = std::env::var("NOCTERM_PROFILE_AGENT_COUNT")
        .map_or(Ok(512), |count| count.parse::<usize>())
        .unwrap();
    assert!(count <= 4096);
    let hub_count = std::env::var("NOCTERM_PROFILE_HUB_AGENT_COUNT")
        .map_or(Ok(0), |count| count.parse::<usize>())
        .unwrap();
    assert!(hub_count <= 4096);
    let hub = nocterm_hubs_model::HubId::from(
        nocterm_hubs_model::HubAddress::parse("hub.example:7443").unwrap(),
    );
    let agents = handle(cx).with_hub_agents(Rc::new(move |_| {
        (0..hub_count)
            .map(|index| {
                AgentLaunch::hub_agent(hub.clone(), index.to_string(), format!("Hub agent {index}"))
            })
            .collect()
    }));
    cx.update(|cx| {
        agents.settings.update::<AiSettings>(cx, move |ai| {
            for index in 0..count {
                let id = format!("custom-{index}");
                ai.agents.insert(
                    id,
                    AgentServerSettings {
                        command: Some("/opt/alpha/run".into()),
                        name: Some(format!("Agent {index}")),
                        args: Some(vec!["acp".into()]),
                        ..Default::default()
                    },
                );
            }
        })
    })
    .await
    .unwrap();
    let mut samples = cx.update(|cx| {
        std::array::from_fn::<_, 25, _>(|_| {
            let started = Instant::now();
            for _ in 0..64 {
                let profile = black_box(agents.profile(black_box("alpha"), cx));
                assert_eq!(profile, Some(ALPHA));
                let agent = black_box(agents.get(black_box("alpha"), cx)).unwrap();
                assert_eq!(agent.id(), "alpha");
                assert_eq!(agent.source(), AgentSource::Builtin);
            }
            started.elapsed()
        })
    });
    samples.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "agents={count} hubs={hub_count} lookup_p50={:?} lookup_max={:?}",
        samples[12],
        samples[24]
    )
    .unwrap();
}

#[gpui::test]
async fn direct_lookup_follows_local_precedence_and_live_hub_changes(cx: &mut TestAppContext) {
    use nocterm_hubs_model::{HubAddress, HubId};
    use std::cell::RefCell;
    let hub = HubId::from(HubAddress::parse("hub.example:7443").unwrap());
    let launch = AgentLaunch::hub_agent(hub, "a1".into(), "Ops".into());
    let id = launch.id.clone();
    let launches = Rc::new(RefCell::new(vec![launch.clone()]));
    let current = launches.clone();
    let agents = handle(cx).with_hub_agents(Rc::new(move |_| current.borrow().clone()));
    cx.update(|cx| {
        assert_eq!(agents.get(&id, cx), agents.available(cx).get(&id).cloned());
        assert_eq!(agents.profile("alpha", cx), Some(ALPHA));
        assert_eq!(agents.profile(&id, cx), None);
    });
    let override_id = id.clone();
    cx.update(|cx| {
        agents.settings.update::<AiSettings>(cx, move |settings| {
            settings.agents.insert(
                override_id,
                AgentServerSettings {
                    command: Some("/opt/alpha/run".into()),
                    ..Default::default()
                },
            );
        })
    })
    .await
    .unwrap();
    cx.update(|cx| {
        assert_eq!(agents.get(&id, cx).unwrap().source(), AgentSource::Custom);
        assert_eq!(agents.get(&id, cx), agents.available(cx).get(&id).cloned());
        assert_eq!(agents.profile(&id, cx), Some(ALPHA));
    });
    let override_id = id.clone();
    cx.update(|cx| {
        agents.settings.update::<AiSettings>(cx, move |settings| {
            settings.agents.remove(&override_id);
        })
    })
    .await
    .unwrap();
    cx.update(|cx| {
        assert_eq!(agents.get(&id, cx).unwrap().source(), AgentSource::Hub);
        launches.borrow_mut().clear();
        assert!(agents.get(&id, cx).is_none());
        assert_eq!(agents.profile("alpha", cx), Some(ALPHA));
    });
    cx.update(|cx| {
        agents
            .settings
            .update::<AiSettings>(cx, |settings| settings.enabled = false)
    })
    .await
    .unwrap();
    launches.borrow_mut().push(launch);
    cx.update(|cx| {
        assert!(agents.get(&id, cx).is_none());
        assert!(agents.get("alpha", cx).is_none());
        assert_eq!(agents.profile("alpha", cx), Some(ALPHA));
    });
}
