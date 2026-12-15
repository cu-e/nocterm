//! A chat's configuration is its own: it outlives the agent session, is
//! saved with the chat and is given to every session the chat opens.
use super::*;
use crate::thread::AgentThread;
use nocterm_ai::model::controls::{ConfigCategory, ConfigChoice, ConfigOption, ConfigSetting};
use nocterm_ai::model::ids::ConfigId;
use nocterm_ai::session_config::ConfigValue;
use std::time::Duration;

fn models() -> Vec<ConfigOption> {
    vec![
        ConfigOption::select(
            "model",
            "Model",
            "sonnet",
            vec![
                ConfigChoice::new("sonnet", "Sonnet"),
                ConfigChoice::new("opus", "Opus"),
            ],
        )
        .category(ConfigCategory::Model),
    ]
}
fn composer_settings() -> Vec<ConfigOption> {
    let mut options = models();
    for (id, category) in [
        ("effort", ConfigCategory::ThoughtLevel),
        ("speed", ConfigCategory::ModelConfig),
        ("approval", ConfigCategory::Mode),
        ("style", ConfigCategory::Other("provider".into())),
    ] {
        options.push(
            ConfigOption::select(
                id,
                id,
                "default",
                vec![
                    ConfigChoice::new("default", "Default"),
                    ConfigChoice::new("custom", "Custom"),
                ],
            )
            .category(category),
        );
    }
    options.push(ConfigOption::boolean("search", "Search", false));
    options
        .push(ConfigOption::boolean("server:1", "Build", false).category(ConfigCategory::Server));
    options
}
fn chat(f: &Fixture, cx: &mut TestAppContext) -> Entity<AgentThread> {
    cx.update_window(f.handle, |_, window, cx| {
        f.panel
            .update(cx, |panel, cx| panel.new_thread("codex".into(), window, cx));
        f.panel.read(cx).current().unwrap()
    })
    .unwrap()
}
fn choose(thread: &Entity<AgentThread>, model: &str, cx: &mut TestAppContext) {
    thread.update(cx, |thread, cx| {
        thread.set_config(
            ConfigId::new("model"),
            ConfigSetting::Choice(model.to_owned().into()),
            cx,
        )
    });
    cx.run_until_parked();
}
fn current_model(thread: &Entity<AgentThread>, cx: &mut TestAppContext) -> String {
    cx.update(|cx| crate::thread::config_label(&thread.read(cx).config_options()[0]))
}
fn tick(cx: &mut TestAppContext, seconds: u64) {
    cx.background_executor
        .advance_clock(Duration::from_secs(seconds));
    cx.run_until_parked();
}

#[gpui_kit::test]
fn new_chats_reapply_all_picker_choices_after_restart_without_attaching_servers(
    cx: &mut TestAppContext,
) {
    let mut f = fixture(cx);
    f.commands.config.set_options(composer_settings());
    let first = chat(&f, cx);
    cx.run_until_parked();
    choose(&first, "opus", cx);
    for id in ["effort", "speed", "approval", "style", "search", "server:1"] {
        let value = match id {
            "search" | "server:1" => ConfigSetting::Boolean(true),
            _ => ConfigSetting::Choice("custom".into()),
        };
        first.update(cx, |thread, cx| thread.set_config(id.into(), value, cx));
        cx.run_until_parked();
    }
    drop(first);
    install_fixture(&mut f, fixture_services, cx);
    f.commands.config.set_options(composer_settings());
    let next = chat(&f, cx);
    cx.run_until_parked();

    let actual = nocterm_ai::session_config::current(&f.commands.config.options());
    assert_eq!(actual["model"], ConfigValue::Value("opus".into()));
    for id in ["effort", "speed", "approval", "style"] {
        assert_eq!(actual[id], ConfigValue::Value("custom".into()));
    }
    assert_eq!(actual["search"], ConfigValue::Flag(true));
    assert_eq!(actual["server:1"], ConfigValue::Flag(false));
    cx.update(|cx| {
        assert_eq!(
            nocterm_ai::session_config::current(&next.read(cx).config_options()),
            actual
        )
    });
}

#[gpui_kit::test]
async fn a_chat_keeps_its_model_after_its_session_sleeps(cx: &mut TestAppContext) {
    let f = fixture(cx);
    cx.update(|cx| {
        f.installation
            .ready
            .settings()
            .update::<nocterm_ai::AiSettings>(cx, |settings| {
                settings.sessions.idle_timeout_secs = 2
            })
    })
    .await
    .unwrap();
    f.commands.config.set_options(models());
    let first = chat(&f, cx);
    cx.run_until_parked();
    choose(&first, "opus", cx);
    exchange(&f, "hello", "Hi.", cx);
    let id = cx.update(|cx| first.read(cx).document().chat_id().to_owned());

    // Another chat of the agent picks another model, which becomes the
    // agent's default; the first chat keeps its own.
    let second = chat(&f, cx);
    cx.run_until_parked();
    assert_eq!(current_model(&second, cx), "Opus");
    choose(&second, "sonnet", cx);
    tick(cx, 1);
    tick(cx, 3);
    cx.update(|cx| assert!(!first.read(cx).is_leased(), "the hidden chat slept"));
    assert_eq!(current_model(&first, cx), "Opus");
    let saved = cx.update(|_| f.repository.transcript(&id).unwrap());
    assert_eq!(
        saved.config.get("model"),
        Some(&ConfigValue::Value("opus".into()))
    );

    // A new process starts with the agent's defaults again.
    f.commands.config.set_options(models());
    let requests = f.commands.config.requests().len();
    f.panel
        .update(cx, |panel, cx| panel.open_thread(first.entity_id(), cx));
    cx.run_until_parked();
    cx.update(|cx| assert!(first.read(cx).session().is_some()));
    assert_eq!(current_model(&first, cx), "Opus");
    let asked = f.commands.config.requests()[requests..].to_vec();
    assert_eq!(asked.len(), 1);
    assert_eq!(
        ConfigValue::from_setting(&asked[0].setting),
        ConfigValue::Value("opus".into())
    );
    exchange(&f, "and now?", "Still Opus.", cx);
    cx.update(|cx| assert_eq!(first.read(cx).model().as_deref(), Some("Opus")));
}

#[gpui_kit::test]
fn a_saved_chat_shows_its_own_model_before_it_connects(cx: &mut TestAppContext) {
    let mut f = fixture(cx);
    lazy_start(&f, cx);
    cx.update(|cx| {
        let runtime = f.installation.installed.runtime();
        runtime.remember_options("codex", &models(), cx)
    });
    let mut saved = nocterm_ai::history::SavedChat::for_identity(
        "codex".into(),
        "00000000-0000-4000-8000-00000000006d".into(),
        1,
    );
    saved
        .entries
        .push(nocterm_ai::thread::Entry::Agent("earlier answer".into()));
    saved
        .config
        .insert("model".into(), ConfigValue::Value("opus".into()));
    reinstall_history(&mut f, vec![saved], cx);
    cx.update_window(f.handle, |_, window, cx| {
        f.panel
            .update(cx, |panel, cx| panel.adopt_saved_chats(window, cx));
    })
    .unwrap();
    cx.run_until_parked();
    let thread = cx.update(|cx| f.panel.read(cx).chat_documents().next().unwrap().clone());
    assert_eq!(f.connector.connects.load(Ordering::SeqCst), 0);
    assert_eq!(current_model(&thread, cx), "Opus");
}
