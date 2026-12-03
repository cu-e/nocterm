use nocterm_hub_proto::v2;
use nocterm_hubs_model::{HubAddress, HubId};

use super::list::{ChatList, Row};
use super::{HubChatRepository, HubLinks};
use nocterm_ai::{
    agents::AgentLaunch,
    history::{ContextId, MAX_RESTORED, SavedChat, SharedChat},
    local_environment::{ChatScope, LocalEnvironment},
    storage::ChatRepository as _,
    testing::InMemoryAgentRepository,
};
use nocterm_hubs_model::source_identity::{
    Fingerprint, LegacyConfiguredAccount, LocalAccountPartition, NamespaceId,
};
use std::sync::Arc;

fn hub() -> HubId {
    HubId::from(HubAddress::parse("hub.example:7443").unwrap())
}

fn account(hub: HubId, id: &str) -> LegacyConfiguredAccount {
    LegacyConfiguredAccount::new(
        hub,
        NamespaceId::new(id).unwrap(),
        Fingerprint::from_bytes([5; 32]),
    )
}

fn row(id: &str, title: &str) -> Row {
    Row::of(&v2::Chat {
        id: id.into(),
        agent_id: "a1".into(),
        agent_name: "Ops".into(),
        title: title.into(),
        updated_at_ms: 5_000,
        ..Default::default()
    })
}

#[test]
fn a_chat_started_here_keeps_its_own_id_in_the_history() {
    let mut list = ChatList::default();
    assert!(list.replace(vec![row("h1", "one"), row("h2", "two")]));
    list.remember("local-1", "h1");
    let ids: Vec<_> = list.catalog_rows().map(|(id, _)| id).collect();
    assert_eq!(ids, ["local-1", "h2"]);
    assert_eq!(list.row_for("local-1").unwrap().id, "h1");
    assert_eq!(list.row_for("h2").unwrap().updated(), 5);
    assert!(!list.replace(vec![row("h1", "one"), row("h2", "two")]));
}

#[test]
fn a_chat_the_hub_no_longer_lists_is_forgotten() {
    let mut list = ChatList::default();
    list.replace(vec![row("h1", "one")]);
    list.remember("local-1", "h1");
    list.replace(vec![row("h2", "two")]);
    assert!(list.row_for("local-1").is_none());
    assert_eq!(list.forget("h2").as_deref(), Some("h2"));
    assert_eq!(list.catalog_rows().count(), 0);
}

#[test]
fn a_rename_shows_before_the_hub_confirms_it_and_the_list_survives_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = ChatList::path(dir.path(), &account(hub(), "alice"));
    let mut list = ChatList::default();
    list.replace(vec![row("h1", "one")]);
    list.apply("h1", Some("renamed"), Some(true));
    list.save(&path);
    let kept = ChatList::load(&path);
    let shown = kept.row_for("h1").unwrap();
    assert_eq!(shown.title, "renamed");
    assert!(shown.pinned);
    assert_eq!(
        ChatList::load(&ChatList::path(
            dir.path(),
            &account(HubId::from(HubAddress::parse("other:1").unwrap()), "alice"),
        )),
        ChatList::default()
    );
}

#[test]
fn every_listed_hub_chat_reads_as_a_saved_chat_of_its_hub_agent() {
    use nocterm_ai::local_environment::ChatScope;
    let mut list = ChatList::default();
    list.replace(vec![row("h1", "one"), row("h2", "")]);
    list.remember("local-1", "h1");
    let scope = ChatScope::this_computer(nocterm_ai::history::ContextId::General);
    let chats: Vec<_> = list
        .catalog_rows()
        .map(|(id, row)| super::saved_chat(row, &scope, &hub(), id))
        .collect();
    assert_eq!(chats.len(), 2);
    assert_eq!(chats[0].header.title.as_deref(), Some("one"));
    assert_eq!(chats[0].session_id.as_deref(), Some("h1"));
    assert!(chats[1].header.title.is_none());
    assert!(
        chats[0]
            .header
            .agent_id
            .starts_with(nocterm_ai::agents::HUB_AGENT_PREFIX)
    );
}

fn id(index: usize) -> String {
    format!("00000000-0000-4000-8000-{index:012x}")
}

fn dense_repository(directory: &std::path::Path) -> (Arc<HubLinks>, HubChatRepository, ChatScope) {
    let hub = hub();
    let root = directory.join("catalog");
    std::fs::create_dir(&root).unwrap();
    let account = account(hub, "test-account");
    let scope = ChatScope::new(
        LocalEnvironment::HubAccount(LocalAccountPartition::LegacyConfigured(account.clone())),
        ContextId::General,
    );
    let mut list = ChatList::default();
    list.replace(
        (1..=500)
            .map(|index| {
                Row::of(&v2::Chat {
                    id: id(index),
                    agent_id: "ops".into(),
                    agent_name: "Ops".into(),
                    title: "Hub row".into(),
                    pinned: index == 1,
                    updated_at_ms: index as i64 * 1000,
                    ..Default::default()
                })
            })
            .collect(),
    );
    list.remember(&id(600), &id(500));
    list.save(&ChatList::path(&root, &account));
    let links = HubLinks::start(crate::HubLinksConfig {
        credentials_dir: directory.join("links"),
        device_name: "catalog test".into(),
    })
    .unwrap();
    let local = Arc::new(InMemoryAgentRepository::default());
    for (index, updated) in [(600, 1000), (601, 999), (602, 1)] {
        let mut local_chat =
            SavedChat::for_environment("codex".into(), id(index), updated, scope.clone());
        local_chat.header.name = Some("Local row".into());
        local.seed_chat(&local_chat).unwrap();
    }
    let repository = HubChatRepository::new(&links, local, root);
    (links, repository, scope)
}

#[test]
fn history_never_loads_the_cache_of_another_account_at_the_same_address() {
    let dir = tempfile::tempdir().unwrap();
    let (links, repository, first) = dense_repository(dir.path());
    let second = ChatScope::new(
        LocalEnvironment::HubAccount(LocalAccountPartition::LegacyConfigured(account(
            hub(),
            "new-account",
        ))),
        ContextId::General,
    );
    assert!(
        !futures::executor::block_on(repository.catalog_in(first.clone()))
            .unwrap()
            .is_empty()
    );
    assert!(
        futures::executor::block_on(repository.catalog_in(second.clone()))
            .unwrap()
            .is_empty()
    );
    let reopened = HubChatRepository::new(
        &links,
        Arc::new(InMemoryAgentRepository::default()),
        dir.path().join("catalog"),
    );
    assert!(
        futures::executor::block_on(reopened.catalog_in(second))
            .unwrap()
            .is_empty()
    );
    let chat = futures::executor::block_on(reopened.load_in(first, id(600))).unwrap();
    assert_eq!(chat.session_id.as_deref(), Some(id(500).as_str()));
}

#[test]
fn address_only_cache_cannot_supply_rows_before_the_account_lists_its_chats() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("catalog");
    let account = account(hub(), "next-account");
    let scope = ChatScope::new(
        LocalEnvironment::HubAccount(LocalAccountPartition::LegacyConfigured(account.clone())),
        ContextId::General,
    );
    let mut legacy = ChatList::default();
    legacy.replace(vec![row(&id(1), "Old account")]);
    legacy.save(&ChatList::legacy_path(&root, &account));
    let links = HubLinks::start(crate::HubLinksConfig {
        credentials_dir: dir.path().join("links"),
        device_name: "catalog test".into(),
    })
    .unwrap();
    let repository =
        HubChatRepository::new(&links, Arc::new(InMemoryAgentRepository::default()), root);
    assert!(
        futures::executor::block_on(repository.catalog_in(scope))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn legacy_aliases_only_name_chats_returned_by_the_current_account() {
    let mut legacy = ChatList::default();
    legacy.replace(vec![row("h1", "old"), row("h2", "other account")]);
    legacy.remember("local-1", "h1");
    legacy.remember("local-2", "h2");
    let mut current = ChatList::default();
    current.replace(vec![row("h1", "new")]);
    current.recover_aliases(legacy);
    assert_eq!(current.row_for("local-1").unwrap().title, "new");
    assert!(current.row_for("local-2").is_none());
}

#[test]
fn dense_hub_history_keeps_pins_new_rows_and_the_remote_alias_within_the_catalog_limit() {
    let dir = tempfile::tempdir().unwrap();
    let (_links, repository, scope) = dense_repository(dir.path());
    let rows = futures::executor::block_on(repository.catalog_in(scope.clone())).unwrap();
    assert_eq!(rows.len(), MAX_RESTORED);
    assert_eq!(rows[0].id, id(1));
    assert!(rows[0].pinned);
    assert_eq!(rows[1].id, id(601));
    assert_eq!(rows[2].id, id(600));
    assert_eq!(rows[2].title(), "Hub row");
    assert!(
        !rows
            .iter()
            .any(|row| row.id == id(500) || row.id == id(602))
    );
    assert!(rows.iter().all(|row| row.chat_scope() == scope));
    let chat = futures::executor::block_on(repository.load_in(scope, id(600))).unwrap();
    assert_eq!(chat.session_id.as_deref(), Some(id(500).as_str()));
}

fn cached_file(directory: &std::path::Path) -> std::path::PathBuf {
    std::fs::read_dir(directory.join("catalog"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path()
}

fn hub_chat(scope: ChatScope, local: usize, remote: usize, title: &str) -> Arc<SharedChat> {
    let agent = AgentLaunch::hub_agent(hub(), "ops".into(), "Ops".into());
    let mut metadata = SavedChat::for_environment(agent.id, id(local), 1, scope);
    metadata.session_id = Some(id(remote));
    metadata.header.name = Some(title.to_owned());
    Arc::new(SharedChat {
        metadata,
        queue: Vec::new(),
    })
}

#[cfg(unix)]
#[test]
fn an_unchanged_hub_chat_save_does_not_replace_the_catalog_file() {
    use std::os::unix::fs::MetadataExt as _;
    let dir = tempfile::tempdir().unwrap();
    let (_links, repository, scope) = dense_repository(dir.path());
    let path = cached_file(dir.path());
    let original = std::fs::File::open(&path).unwrap();
    let old = original.metadata().unwrap().ino();
    let chat = hub_chat(scope, 600, 500, "Hub row");
    futures::executor::block_on(repository.save(chat)).unwrap();
    assert_eq!(std::fs::metadata(path).unwrap().ino(), old);
}

#[test]
fn a_new_alias_is_persisted_even_when_the_title_and_pin_are_unchanged() {
    let dir = tempfile::tempdir().unwrap();
    let (links, repository, scope) = dense_repository(dir.path());
    let chat = hub_chat(scope.clone(), 700, 499, "Hub row");
    futures::executor::block_on(repository.save(chat)).unwrap();
    let reopened = HubChatRepository::new(
        &links,
        Arc::new(InMemoryAgentRepository::default()),
        dir.path().join("catalog"),
    );
    let loaded = futures::executor::block_on(reopened.load_in(scope, id(700))).unwrap();
    assert_eq!(loaded.session_id.as_deref(), Some(id(499).as_str()));
}

#[test]
fn the_next_chat_save_retries_a_failed_catalog_publication() {
    let dir = tempfile::tempdir().unwrap();
    let (links, repository, scope) = dense_repository(dir.path());
    let (root, parked) = (dir.path().join("catalog"), dir.path().join("parked"));
    let mut changed = hub_chat(scope.clone(), 600, 500, "Renamed");
    Arc::get_mut(&mut changed).unwrap().metadata.header.pinned = true;
    futures::executor::block_on(repository.load_in(scope.clone(), id(600))).unwrap();

    std::fs::rename(&root, &parked).unwrap();
    std::fs::write(&root, b"The cache directory is temporarily unavailable").unwrap();
    futures::executor::block_on(repository.save(changed.clone())).unwrap();
    std::fs::remove_file(&root).unwrap();
    std::fs::rename(&parked, &root).unwrap();
    futures::executor::block_on(repository.save(changed)).unwrap();

    let reopened =
        HubChatRepository::new(&links, Arc::new(InMemoryAgentRepository::default()), root);
    let loaded = futures::executor::block_on(reopened.load_in(scope, id(600))).unwrap();
    assert_eq!(loaded.header.title.as_deref(), Some("Renamed"));
    assert!(loaded.header.pinned);
}

#[test]
#[ignore = "manual Hub catalog projection and private publication profile"]
fn measure_dense_hub_catalog_and_unchanged_publication() {
    use std::io::Write as _;
    let dir = tempfile::tempdir().unwrap();
    let (_links, repository, scope) = dense_repository(dir.path());
    let read = std::time::Instant::now();
    let mut rows = 0;
    for _ in 0..200 {
        rows += futures::executor::block_on(repository.catalog_in(scope.clone()))
            .unwrap()
            .len();
    }
    writeln!(
        std::io::stdout().lock(),
        "hub catalog reads: {rows} rows in {} us",
        read.elapsed().as_micros()
    )
    .unwrap();
    let chat = hub_chat(scope, 600, 500, "Hub row");
    let write = std::time::Instant::now();
    for _ in 0..80 {
        futures::executor::block_on(repository.save(chat.clone())).unwrap();
    }
    writeln!(
        std::io::stdout().lock(),
        "hub catalog saves: 80 calls in {} us",
        write.elapsed().as_micros()
    )
    .unwrap();
}
