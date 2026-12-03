use super::*;
use crate::fixtures::{Monitor, Terminal};

fn document(text: &str) -> SettingsDocument {
    SettingsDocument::from_table(toml::from_str(text).unwrap())
}

#[test]
fn an_unregistered_section_absent_from_the_file_is_at_its_defaults() {
    let document = SettingsDocument::default();
    assert_eq!(document.get::<Terminal>(), &Terminal::default());
    assert!(!document.is_registered::<Terminal>());
}

#[test]
fn registering_reads_the_section_and_sanitizes_it() {
    let mut document = document("[terminal]\nfont_size = 500.0\n");
    document.register::<Terminal>();
    assert_eq!(document.get::<Terminal>().font_size, Some(72.0));
}

#[test]
fn a_broken_section_leaves_the_others_alone() {
    let mut document = document("[terminal]\nfont_szie = 1\n[monitor]\ninterval_secs = 7\n");
    document.register::<Terminal>();
    document.register::<Monitor>();
    assert_eq!(document.get::<Terminal>(), &Terminal::default());
    assert_eq!(document.get::<Monitor>().interval_secs, 7);
    let errors = document.errors();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].key, "terminal");
    assert!(errors[0].error.contains("font_szie"), "{}", errors[0]);
}

#[test]
fn updating_sanitizes_and_reports_changes() {
    let mut document = SettingsDocument::default();
    assert!(!document.update::<Terminal>(|terminal| terminal.font_size = Some(f32::NAN)));
    assert!(document.update::<Terminal>(|terminal| terminal.font_size = Some(100.0)));
    assert_eq!(document.get::<Terminal>().font_size, Some(72.0));
    assert!(!document.update::<Terminal>(|terminal| terminal.font_size = Some(72.0)));
}

#[test]
fn an_unchanged_update_keeps_a_broken_table_and_its_error() {
    let mut document = document("[terminal]\nfont_szie = 1\n");
    document.update::<Terminal>(|_| {});
    assert_eq!(document.errors().len(), 1);
    assert!(document.to_table().contains_key("terminal"));
    assert_eq!(
        document.to_table()["terminal"].as_table().unwrap()["font_szie"],
        toml::Value::Integer(1)
    );
}

#[test]
fn unclaimed_tables_are_reported_once_sections_are_registered() {
    let mut document = document("[future]\nflag = true\n");
    assert!(document.errors().is_empty());
    document.register::<Monitor>();
    let errors = document.errors();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].key, "future");
    assert!(errors[0].error.contains("`monitor`"), "{}", errors[0]);
}

#[test]
fn documents_compare_by_their_sections() {
    let mut left = SettingsDocument::default();
    let mut right = SettingsDocument::default();
    left.register::<Monitor>();
    assert_ne!(left, right);
    right.register::<Monitor>();
    assert_eq!(left, right);
    let copy = left.clone();
    left.update::<Monitor>(|monitor| monitor.interval_secs = 3);
    assert_ne!(left, copy);
}

#[test]
fn copies_read_original_tables_and_edit_their_own_sections() {
    let mut original = document("[terminal]\nfont_szie = 12\n[monitor]\ninterval_secs = 7\n");
    original.register::<Terminal>();
    let mut edited = original.clone();
    edited.update::<Terminal>(|terminal| terminal.copy_on_select = true);
    edited.update::<Monitor>(|monitor| monitor.interval_secs += 1);

    assert_eq!(edited.get::<Monitor>().interval_secs, 8);
    assert!(edited.get::<Terminal>().copy_on_select);
    assert!(edited.errors().is_empty());
    original.register::<Monitor>();
    assert_eq!(original.get::<Monitor>().interval_secs, 7);
    assert!(!original.get::<Terminal>().copy_on_select);
    assert_eq!(original.errors()[0].key, "terminal");
    assert_eq!(
        original.to_table()["terminal"]["font_szie"],
        toml::Value::Integer(12)
    );
}

#[test]
fn replacing_and_editing_a_registered_nested_section_keeps_retained_snapshots_independent() {
    use crate::fixtures::{Agent, Agents};
    let mut original =
        document("[ai.agents.one]\ncommand = '/one'\n[ai.agents.two]\ncommand = '/two'\n");
    original.register::<Agents>();
    let mut first = original.clone();
    assert!(first.update::<Agents>(
        |agents| agents.agents.get_mut("one").unwrap().command = Some("/new".into())
    ));
    let retained = first.clone();
    assert!(first.set(Agents {
        agents: [("three".into(), Agent::default())].into()
    }));
    assert_eq!(
        original.get::<Agents>().agents["one"].command.as_deref(),
        Some("/one")
    );
    assert_eq!(
        retained.get::<Agents>().agents["one"].command.as_deref(),
        Some("/new")
    );
    assert_eq!(
        retained.get::<Agents>().agents["two"].command.as_deref(),
        Some("/two")
    );
    assert_eq!(
        first.get::<Agents>().agents.keys().collect::<Vec<_>>(),
        ["three"]
    );
    assert!(!first.set(first.get::<Agents>().clone()));
}

#[test]
fn snapshot_equality_uses_section_values_even_for_nonreflexive_values() {
    #[derive(
        Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize, schemars::JsonSchema,
    )]
    struct UnsanitizedFloat {
        value: f32,
    }
    impl SettingsSection for UnsanitizedFloat {
        const KEY: &'static str = "float";
    }
    let mut document = SettingsDocument::default();
    document.set(UnsanitizedFloat { value: f32::NAN });
    let copy = document.clone();
    assert_ne!(document, copy);
    assert!(document.get::<UnsanitizedFloat>().value.is_nan());
    assert!(copy.get::<UnsanitizedFloat>().value.is_nan());
}

#[test]
fn diagnostics_are_shared_across_value_edits_and_detached_on_repair() {
    let mut original = document(
        "[terminal]\nfont_szie = 1\n[monitor]\ninterval_secs = 7\n[foreign]\nflag = true\n",
    );
    original.register::<Terminal>();
    original.register::<Monitor>();
    let initial = original.error_snapshot();
    assert_eq!(
        initial
            .iter()
            .map(|error| error.key.as_str())
            .collect::<Vec<_>>(),
        ["foreign", "terminal"]
    );

    let mut edited = original.clone();
    edited.update::<Monitor>(|monitor| monitor.interval_secs = 8);
    assert!(Arc::ptr_eq(&initial, &edited.error_snapshot()));
    edited.update::<Terminal>(|terminal| terminal.font_size = Some(18.));
    let repaired = edited.error_snapshot();
    assert_eq!(repaired.len(), 1);
    assert_eq!(repaired[0].key, "foreign");
    assert_eq!(edited.errors(), repaired.as_ref());
    assert_eq!(original.errors(), initial.as_ref());
    assert!(Arc::ptr_eq(&initial, &original.error_snapshot()));
}

#[test]
fn registration_detaches_even_an_unread_diagnostic_projection() {
    let raw = document("[monitor]\ninterval_secs = 7\n[foreign]\nflag = true\n");
    let mut first = raw.clone();
    let mut second = raw;
    first.register::<Terminal>();
    second.register::<Monitor>();
    let first_errors = first.error_snapshot();
    let second_errors = second.error_snapshot();
    assert_eq!(first_errors.len(), 2);
    assert_eq!(second_errors.len(), 1);
    assert_eq!(second_errors[0].key, "foreign");
    assert!(first_errors[0].error.contains("`terminal`"));
    assert!(second_errors[0].error.contains("`monitor`"));
}
