//! Actual held-directory persistence keeps Local account and device histories separate.
use super::*;
use nocterm_ai::local_environment::{ChatScope, LocalEnvironment};
use nocterm_ai::storage::WorkspaceHistoryErase;
use nocterm_hubs_model::source_identity::{
    AccountIdentity, AccountScope, Fingerprint, HubIdentity, LocalAccountPartition, NamespaceId,
};
const ID: &str = "00000000-0000-0000-0000-000000000042";
fn scope(hub: u8, account: &str) -> ChatScope {
    ChatScope::new(
        LocalEnvironment::HubAccount(LocalAccountPartition::Stable(AccountScope::new(
            HubIdentity::new(
                NamespaceId::new("same-instance-id").unwrap(),
                Fingerprint::from_bytes([hub; 32]),
            ),
            AccountIdentity::new(
                NamespaceId::new(account).unwrap(),
                Fingerprint::from_bytes([8; 32]),
            ),
        ))),
        ContextId::General,
    )
}
fn chat(scope: ChatScope, title: &str) -> SavedChat {
    let mut chat = SavedChat::for_environment("codex".into(), ID.into(), 1, scope);
    chat.header.title = Some(title.into());
    chat.entries
        .push(nocterm_ai::thread::Entry::Agent("saved message".into()));
    chat
}
fn path(root: &Path, scope: &ChatScope, extension: &str) -> PathBuf {
    let base = root
        .join("scoped-v3")
        .join(scope.environment().storage_key());
    let context = match scope.context() {
        ContextId::General => base.join("general"),
        ContextId::Project(project) => base.join("projects").join(project.to_string()),
    };
    context.join(format!("{ID}.{extension}"))
}
#[test]
fn empty_workspace_detection_includes_offline_accounts_without_opening_transcripts() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let repository = repository(root);
    let selected = ContextId::Project(nocterm_project_model::ProjectId::from_bytes([7; 16]));
    let other = ContextId::Project(nocterm_project_model::ProjectId::from_bytes([8; 16]));
    let local = scope(3, "offline").environment().clone();
    assert!(block_on(repository.is_empty(vec![selected])).unwrap());
    for context in [ContextId::General, other] {
        save(
            root,
            &chat(ChatScope::new(local.clone(), context), "retained"),
        )
        .unwrap();
    }
    assert!(block_on(repository.is_empty(vec![selected])).unwrap());
    let hidden = ChatScope::new(local, selected);
    let file = path(root, &hidden, "json");
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, b"unreadable transcript").unwrap();
    assert!(!block_on(repository.is_empty(vec![selected])).unwrap());
    assert_eq!(fs::read(&file).unwrap(), b"unreadable transcript");
    fs::remove_file(&file).unwrap();
    fs::write(path(root, &hidden, "meta"), b"obsolete").unwrap();
    assert!(block_on(repository.is_empty(vec![selected])).unwrap());
}

#[test]
fn erasing_workspace_history_removes_only_the_selected_projects_in_all_local_partitions() {
    let directory = tempfile::tempdir().unwrap();
    let root = directory.path();
    let project =
        |byte| ContextId::Project(nocterm_project_model::ProjectId::from_bytes([byte; 16]));
    let targets = [project(1), project(2)];
    let keep = [ContextId::General, project(3)];
    let accounts = [
        LocalEnvironment::ThisComputer,
        scope(1, "alice").environment().clone(),
        scope(2, "bob").environment().clone(),
    ];
    for context in targets.into_iter().chain(keep) {
        save(
            root,
            &SavedChat::for_scope("codex".into(), ID.into(), 1, context),
        )
        .unwrap();
        for environment in &accounts {
            let scope = ChatScope::new(environment.clone(), context);
            save(root, &chat(scope.clone(), "private")).unwrap();
            fs::write(path(root, &scope, "meta"), b"obsolete").unwrap();
        }
    }
    let repository = repository(root);
    for _ in 0..2 {
        block_on(repository.erase(targets.to_vec())).unwrap();
    }
    for context in targets.into_iter().chain(keep) {
        let retained = keep.contains(&context);
        assert_eq!(document(root, context, ID, "json").exists(), retained);
        for environment in &accounts {
            let scope = ChatScope::new(environment.clone(), context);
            for extension in ["json", "meta"] {
                assert_eq!(path(root, &scope, extension).exists(), retained);
            }
        }
    }
}

#[test]
fn a_foreign_account_header_stops_workspace_erasure_without_deleting_the_record() {
    let directory = tempfile::tempdir().unwrap();
    let context = ContextId::Project(nocterm_project_model::ProjectId::from_bytes([1; 16]));
    let a = ChatScope::new(scope(1, "alice").environment().clone(), context);
    let b = ChatScope::new(scope(2, "bob").environment().clone(), context);
    save(directory.path(), &chat(a.clone(), "A")).unwrap();
    let file = path(directory.path(), &a, "json");
    let foreign = history::encode(&chat(b, "B")).unwrap();
    fs::write(&file, &foreign).unwrap();
    assert!(matches!(
        block_on(repository(directory.path()).erase(vec![context])),
        Err(AgentStorageError::Codec(
            history::HistoryCodecError::InvalidHeader
        ))
    ));
    assert_eq!(fs::read(file).unwrap(), foreign);
}
#[test]
fn identical_chat_ids_and_account_ids_remain_separate_across_hubs_and_this_computer() {
    let directory = tempfile::tempdir().unwrap();
    let a = scope(1, "same-account-id");
    let b = scope(2, "same-account-id");
    let local = ChatScope::this_computer(ContextId::General);
    let project = ChatScope::new(
        a.environment().clone(),
        ContextId::Project(nocterm_project_model::ProjectId::from_bytes([4; 16])),
    );
    for (scope, title) in [
        (a.clone(), "A"),
        (b.clone(), "B"),
        (local.clone(), "Device"),
        (project.clone(), "Project A"),
    ] {
        save(directory.path(), &chat(scope, title)).unwrap();
    }
    let repository = repository(directory.path());
    for (scope, title) in [
        (a.clone(), "A"),
        (b.clone(), "B"),
        (local.clone(), "Device"),
        (project.clone(), "Project A"),
    ] {
        let rows = block_on(repository.catalog_in(scope.clone())).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].title(), title);
        assert_eq!(
            block_on(repository.load_in(scope, ID.into()))
                .unwrap()
                .header
                .title
                .as_deref(),
            Some(title)
        );
    }
    block_on(repository.delete_in(a.clone(), ID.into())).unwrap();
    assert!(!path(directory.path(), &a, "json").exists());
    assert!(path(directory.path(), &b, "json").exists());
    assert!(path(directory.path(), &local, "json").exists());
    assert!(path(directory.path(), &project, "json").exists());
}
#[test]
fn old_versions_are_visible_only_in_this_computer_and_never_moved_to_an_account() {
    let directory = tempfile::tempdir().unwrap();
    let mut old = SavedChat::for_identity("codex".into(), ID.into(), 1);
    old.header.title = Some("Old device history".into());
    old.entries
        .push(nocterm_ai::thread::Entry::Agent("old message".into()));
    save(directory.path(), &old).unwrap();
    let before = fs::read(document(directory.path(), ContextId::General, ID, "json")).unwrap();
    let repository = repository(directory.path());
    assert_eq!(
        block_on(repository.catalog(ContextId::General))
            .unwrap()
            .len(),
        1
    );
    assert!(
        block_on(repository.catalog_in(scope(1, "alice")))
            .unwrap()
            .is_empty()
    );
    assert!(matches!(
        block_on(repository.load_in(scope(1, "alice"), ID.into())),
        Err(AgentStorageError::NotFound(_))
    ));
    block_on(repository.delete_in(scope(1, "alice"), ID.into())).unwrap();
    assert_eq!(
        fs::read(document(directory.path(), ContextId::General, ID, "json")).unwrap(),
        before
    );
    assert!(!directory.path().join("scoped-v3").exists());
}
#[test]
fn a_foreign_header_in_an_account_namespace_cannot_be_loaded_overwritten_or_deleted() {
    let directory = tempfile::tempdir().unwrap();
    let a = scope(1, "alice");
    let b = scope(1, "bob");
    save(directory.path(), &chat(a.clone(), "A")).unwrap();
    save(directory.path(), &chat(b.clone(), "B")).unwrap();
    let foreign = fs::read(path(directory.path(), &b, "json")).unwrap();
    fs::write(path(directory.path(), &a, "json"), &foreign).unwrap();
    let repository = repository(directory.path());
    assert!(matches!(
        block_on(repository.load_in(a.clone(), ID.into())),
        Err(AgentStorageError::EnvironmentMismatch { .. })
    ));
    assert!(
        block_on(repository.catalog_in(a.clone()))
            .unwrap()
            .is_empty()
    );
    assert!(save(directory.path(), &chat(a.clone(), "replacement")).is_err());
    assert!(block_on(repository.delete_in(a.clone(), ID.into())).is_err());
    assert_eq!(
        fs::read(path(directory.path(), &a, "json")).unwrap(),
        foreign
    );
    assert_eq!(
        block_on(repository.load_in(b, ID.into()))
            .unwrap()
            .header
            .title
            .as_deref(),
        Some("B")
    );
}
#[test]
fn obsolete_sidecars_cannot_redirect_account_membership_or_override_v3_headers() {
    let directory = tempfile::tempdir().unwrap();
    let a = scope(1, "alice");
    let b = scope(1, "bob");
    save(directory.path(), &chat(a.clone(), "A")).unwrap();
    save(directory.path(), &chat(b.clone(), "B")).unwrap();
    let obsolete = serde_json::to_vec(&nocterm_ai::history::ChatSummary::from_chat(&chat(
        b.clone(),
        "B",
    )))
    .unwrap();
    fs::write(path(directory.path(), &a, "meta"), &obsolete).unwrap();
    let rows = block_on(repository(directory.path()).catalog_in(a.clone())).unwrap();
    assert_eq!(rows[0].title(), "A");
    assert_eq!(rows[0].chat_scope(), a.clone());
    assert_eq!(
        fs::read(path(directory.path(), &a, "meta")).unwrap(),
        obsolete
    );
}
#[test]
fn corrupt_v3_does_not_reveal_shadowed_device_v2_history() {
    let directory = tempfile::tempdir().unwrap();
    let local = ChatScope::this_computer(ContextId::General);
    let mut old = SavedChat::for_identity("codex".into(), ID.into(), 1);
    old.header.title = Some("old".into());
    old.entries
        .push(nocterm_ai::thread::Entry::Agent("old message".into()));
    save(directory.path(), &old).unwrap();
    save(directory.path(), &chat(local.clone(), "new")).unwrap();
    fs::write(path(directory.path(), &local, "json"), b"broken").unwrap();
    let repository = repository(directory.path());
    assert!(
        block_on(repository.catalog(ContextId::General))
            .unwrap()
            .is_empty()
    );
    assert!(block_on(repository.load(ContextId::General, ID.into())).is_err());
}
#[cfg(unix)]
#[test]
fn a_symlinked_account_directory_cannot_read_or_mutate_another_partition() {
    use std::os::unix::fs::symlink;
    let directory = tempfile::tempdir().unwrap();
    let a = scope(1, "alice");
    let b = scope(1, "bob");
    save(directory.path(), &chat(b.clone(), "B")).unwrap();
    let b_path = directory
        .path()
        .join("scoped-v3")
        .join(b.environment().storage_key());
    let a_path = directory
        .path()
        .join("scoped-v3")
        .join(a.environment().storage_key());
    symlink(&b_path, &a_path).unwrap();
    let before = fs::read(path(directory.path(), &b, "json")).unwrap();
    let repository = repository(directory.path());
    assert!(block_on(repository.load_in(a.clone(), ID.into())).is_err());
    assert!(save(directory.path(), &chat(a.clone(), "intruder")).is_err());
    assert!(block_on(repository.delete_in(a, ID.into())).is_err());
    assert_eq!(
        fs::read(path(directory.path(), &b, "json")).unwrap(),
        before
    );
}
