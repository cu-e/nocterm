use super::*;
use std::error::Error as _;

fn draft() -> ProfileDraft {
    ProfileDraft {
        endpoint: EndpointDraft {
            host: " example.test ".into(),
            ..Default::default()
        },
        ..Default::default()
    }
}
fn defaults() -> EditorDefaults {
    EditorDefaults {
        user: Some("tester".into()),
        home: Some(PathBuf::from("/supplied/home")),
    }
}
#[test]
fn supplied_defaults_expand_private_key_without_native_discovery() {
    let mut draft = draft();
    draft.authentication.kind = AuthKind::Key;
    draft.authentication.key_path = " ~/.ssh/key ".into();
    let profile = draft.validate(&defaults()).unwrap();
    assert_eq!(
        profile.target,
        Target::new("tester", "example.test", DEFAULT_PORT)
    );
    assert_eq!(
        profile.auth,
        Auth::Key {
            path: PathBuf::from("/supplied/home/.ssh/key")
        }
    );
    assert_eq!(
        draft
            .validate(&EditorDefaults::default())
            .unwrap_err()
            .field(),
        ValidationField::User
    );
}
#[test]
fn endpoint_authentication_and_launch_validation_keep_their_order() {
    let mut draft = draft();
    draft.endpoint.host.clear();
    draft.endpoint.port = "invalid".into();
    draft.authentication.kind = AuthKind::Key;
    draft.launch.override_launch = true;
    draft.launch.args = "invalid".into();
    assert!(matches!(
        draft.validate(&defaults()),
        Err(ProfileValidationError::MissingHost)
    ));
    draft.endpoint.host = "host".into();
    assert_eq!(
        draft.validate(&defaults()).unwrap_err().field(),
        ValidationField::Port
    );
    draft.endpoint.port.clear();
    assert_eq!(
        draft.validate(&defaults()).unwrap_err().field(),
        ValidationField::Key
    );
    draft.authentication.key_path = "/supplied/key".into();
    assert_eq!(
        draft.validate(&defaults()).unwrap_err().field(),
        ValidationField::Arguments
    );
}
#[test]
fn json_failures_preserve_native_parse_causes_and_exact_messages() {
    let mut draft = draft();
    draft.launch.override_launch = true;
    draft.launch.args = "not json".into();
    let error = draft.validate(&defaults()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Arguments must be a JSON array of strings."
    );
    assert!(
        error
            .source()
            .unwrap()
            .downcast_ref::<serde_json::Error>()
            .is_some()
    );
    draft.launch.args = "[]".into();
    draft.launch.env = r#"{"LANG":false}"#.into();
    let error = draft.validate(&defaults()).unwrap_err();
    assert_eq!(
        error.to_string(),
        "Environment must be a JSON object of string values."
    );
    assert!(
        error
            .source()
            .unwrap()
            .downcast_ref::<serde_json::Error>()
            .is_some()
    );
}
#[test]
fn launch_and_session_errors_retain_typed_variants() {
    let mut draft = draft();
    draft.launch.override_launch = true;
    draft.launch.env = r#"{"INVALID;KEY":"value"}"#.into();
    assert!(matches!(
        draft.validate(&defaults()),
        Err(ProfileValidationError::Launch(
            LaunchValidationError::InvalidEnvironmentName
        ))
    ));
    draft.launch.env.clear();
    draft.options.term = Some("invalid TERM".into());
    assert!(matches!(
        draft.validate(&defaults()),
        Err(ProfileValidationError::Session(_))
    ));
}
#[test]
fn appearance_precedes_description_and_description_limit_counts_bytes() {
    let mut draft = draft();
    draft.metadata.description = "é".repeat(8193);
    draft.appearance.icon_color = "orange".into();
    draft.appearance.country = "invalid".into();
    assert_eq!(
        draft.validate(&defaults()).unwrap_err().field(),
        ValidationField::IconColor
    );
    draft.appearance.icon_color = " abc ".into();
    assert_eq!(
        draft.validate(&defaults()).unwrap_err().field(),
        ValidationField::Country
    );
    draft.appearance.country = " DE ".into();
    assert!(matches!(
        draft.validate(&defaults()),
        Err(ProfileValidationError::Description)
    ));
    draft.metadata.description = "é".repeat(8192);
    let profile = draft.validate(&defaults()).unwrap();
    assert_eq!(profile.icon_color.as_deref(), Some("#ABC"));
    assert_eq!(profile.country.as_deref(), Some("de"));
    assert_eq!(profile.description.len(), 16384);
}
#[test]
fn notes_and_ai_description_are_independent_and_bounded() {
    let mut draft = draft();
    draft.metadata.description = "Deployment context".into();
    draft.metadata.notes = "  Operator reference\nSecond line  ".into();
    let profile = draft.validate(&defaults()).unwrap();
    assert_eq!(profile.description, "Deployment context");
    assert_eq!(profile.notes, "Operator reference\nSecond line");
    draft.metadata.notes = "é".repeat(8193);
    assert!(matches!(
        draft.validate(&defaults()),
        Err(ProfileValidationError::Notes)
    ));
}

#[test]
fn disabled_launch_ignores_hidden_json_but_preserves_starting_directory() {
    let mut draft = draft();
    draft.launch.args = "invalid json".into();
    draft.launch.env = "invalid json".into();
    assert!(draft.validate(&defaults()).unwrap().launch.is_none());
    draft.launch.cwd = " /work tree ".into();
    let launch = draft.validate(&defaults()).unwrap().launch.unwrap();
    assert_eq!(launch.cwd.as_deref(), Some("/work tree"));
    assert!(launch.program.is_none() && launch.args.is_empty() && launch.env.is_empty());
    assert!(launch.integration);
}

#[test]
fn jump_hosts_flow_from_the_draft_into_the_saved_profile() {
    let mut draft = draft();
    draft.jump_hosts = vec![
        crate::jump_route::JumpHostEntry::Address(Target::new("ops", "gw", 22)),
        crate::jump_route::JumpHostEntry::Profile(crate::test_support::profile_id_for("bastion")),
    ];
    let validated = draft.validate(&defaults()).unwrap();
    assert_eq!(validated.jump_hosts, draft.jump_hosts);
    let profile = validated.into_profile(crate::test_support::profile_id_for("db"));
    assert_eq!(profile.jump_hosts, draft.jump_hosts);
}
#[test]
fn a_vault_key_draft_becomes_an_auth_that_names_the_record_and_its_public_half() {
    let mut draft = draft();
    draft.authentication.kind = AuthKind::VaultKey;
    let error = draft.validate(&defaults()).unwrap_err();
    assert!(matches!(error, ProfileValidationError::MissingVaultKey));
    assert_eq!(error.field(), ValidationField::Key);
    let credential = CredentialId::from_bytes([4; 16]);
    draft.authentication.vault_key = Some(VaultKeyChoice {
        credential,
        public_key: "ssh-ed25519 AAAA".into(),
    });
    // The typed file path and password reference are not part of this method.
    draft.authentication.key_path = "~/.ssh/ignored".into();
    let profile = draft.validate(&defaults()).unwrap();
    assert_eq!(
        profile.auth,
        Auth::VaultKey {
            credential,
            public_key: "ssh-ed25519 AAAA".into()
        }
    );
    assert_eq!(profile.credential, None);
}
