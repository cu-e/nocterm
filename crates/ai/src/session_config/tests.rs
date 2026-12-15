use super::*;
use crate::model::controls::{ConfigCategory, ConfigChoice, ConfigGroup, ConfigOption};
use crate::model::ids::ConfigId;

fn options() -> Vec<ConfigOption> {
    vec![
        ConfigOption::select(
            "model",
            "Model",
            "sonnet",
            vec![
                ConfigGroup::new("fast", "Fast", vec![ConfigChoice::new("sonnet", "Sonnet")]),
                ConfigGroup::new(
                    "deep",
                    "Deep",
                    vec![ConfigChoice::new("opus", "Opus").description("Slower".to_string())],
                ),
            ],
        )
        .category(ConfigCategory::Model),
        ConfigOption::select(
            "effort",
            "Effort",
            "low",
            vec![
                ConfigChoice::new("low", "Low"),
                ConfigChoice::new("high", "High"),
            ],
        )
        .category(ConfigCategory::ThoughtLevel),
        ConfigOption::select(
            "mode",
            "Mode",
            "ask",
            vec![
                ConfigChoice::new("ask", "Ask"),
                ConfigChoice::new("auto", "Auto"),
            ],
        )
        .category(ConfigCategory::Mode),
        ConfigOption::boolean("web", "Web search", false)
            .category(ConfigCategory::Other("_tools".into())),
        ConfigOption::boolean("server:1", "Build box", true)
            .description("root@build.example")
            .category(ConfigCategory::Server),
    ]
}

fn value(value: &str) -> ConfigValue {
    ConfigValue::Value(value.into())
}

#[test]
fn stored_options_restore_as_the_agent_reported_them() {
    let stored = store(&options());
    assert_eq!(restore(&stored), options());
    let text = toml::to_string(&BTreeMap::from([("agent", stored.clone())])).unwrap();
    let loaded: BTreeMap<String, Vec<StoredOption>> = toml::from_str(&text).unwrap();
    assert_eq!(loaded["agent"], stored);
}

#[test]
fn a_choice_shows_at_once_only_when_the_option_offers_it() {
    let mut options = options();
    assert!(choose(&mut options, "model", &value("opus")));
    assert!(choose(&mut options, "web", &ConfigValue::Flag(true)));
    assert!(!choose(&mut options, "model", &value("gpt")));
    assert!(!choose(&mut options, "missing", &value("opus")));
    assert!(!choose(&mut options, "web", &value("opus")));
    assert_eq!(
        store(&options)
            .iter()
            .map(|option| option.current.clone())
            .collect::<Vec<_>>(),
        [
            value("opus"),
            value("low"),
            value("ask"),
            ConfigValue::Flag(true),
            // The attached server keeps the value the agent reported.
            ConfigValue::Flag(true)
        ]
    );
}

#[test]
fn an_open_session_receives_only_the_choices_it_lacks_in_option_order() {
    let choices = Choices::from([
        ("effort".into(), value("high")),
        ("model".into(), value("opus")),
        ("mode".into(), value("ask")),
        ("web".into(), value("on")),
        ("gone".into(), value("x")),
    ]);
    let requests = requests(&options(), &choices)
        .map(|(id, value)| (id.clone(), value.clone()))
        .collect::<Vec<_>>();
    assert_eq!(
        requests,
        [
            (ConfigId::new("model"), value("opus")),
            (ConfigId::new("effort"), value("high")),
        ]
    );
    let mut applied = options();
    for (id, value) in &requests {
        choose(&mut applied, id.as_str(), value);
    }
    assert!(super::requests(&applied, &choices).next().is_none());
}

#[test]
fn every_composer_option_carries_over_but_server_access_is_per_chat() {
    let remembered = options()
        .iter()
        .filter(|option| remembered(option))
        .map(|option| option.id.to_string())
        .collect::<Vec<_>>();
    assert_eq!(remembered, ["model", "effort", "mode", "web"]);
}

#[test]
fn preferences_keep_explicit_agent_choices_separate_from_last_reported_values() {
    use crate::favorites::{AgentStateFile, ComposerPreference};
    let mut state: AgentStateFile = toml::from_str("[choices.a]\nmodel = 'opus'").unwrap();
    state.remember_options("a", &options());
    state.remember_choice(
        "a",
        ComposerPreference::Option("mode".into(), value("auto")),
    );
    state.remember_choice(
        "a",
        ComposerPreference::Option("web".into(), ConfigValue::Flag(true)),
    );
    state.remember_choice("b", ComposerPreference::Mode("code".into()));
    let mut loaded: AgentStateFile = toml::from_str(&toml::to_string(&state).unwrap()).unwrap();
    let shown = current(&loaded.preview("a", &loaded.choices("a")));
    assert_eq!(shown["model"], value("opus"));
    assert_eq!(shown["mode"], value("auto"));
    assert_eq!(shown["web"], ConfigValue::Flag(true));
    assert!(!shown.contains_key("server:1"));
    assert!(loaded.mode("a").is_none());
    assert_eq!(loaded.mode("b").unwrap().as_str(), "code");
    assert!(loaded.choices("b").is_empty());
    assert!(loaded.remember_options("a", &[]));
    assert!(loaded.preview("a", &loaded.choices("a")).is_empty());
}

#[test]
fn values_round_trip_through_settings() {
    for value in [value("opus"), ConfigValue::Flag(true)] {
        assert_eq!(ConfigValue::from_setting(&value.to_setting()), value);
    }
}

#[test]
fn a_chat_keeps_every_current_value_and_shows_its_choices_over_reported_options() {
    let current = current(&options());
    assert_eq!(current.get("model"), Some(&value("sonnet")));
    assert_eq!(current.get("mode"), Some(&value("ask")));
    assert_eq!(current.get("web"), Some(&ConfigValue::Flag(false)));
    let choices = Choices::from([
        ("model".into(), value("opus")),
        ("mode".into(), value("auto")),
        ("effort".into(), value("unknown")),
    ]);
    let shown = super::current(&with_choices(options(), &choices));
    assert_eq!(shown.get("model"), Some(&value("opus")));
    assert_eq!(shown.get("mode"), Some(&value("auto")));
    assert_eq!(
        shown.get("effort"),
        Some(&value("low")),
        "a value the agent does not offer is not shown"
    );
}
