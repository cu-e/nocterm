use super::*;
use nocterm_connections_model::repository::{
    ConnectionDocument, ConnectionStorageError, StorageOperation,
};

#[gpui::test]
fn an_unchanged_cursor_retries_a_failed_write(cx: &mut gpui::TestAppContext) {
    let fixture = Fixture::with_first_write(
        cx,
        ConnectionStore::with_documents(Profiles::default(), Recents::default()),
        ReplicaState::default(),
        Arc::new(MemoryReplica::new()),
        Err(nocterm_store::StoreError::backend(std::io::Error::other(
            "first cursor write failed",
        ))),
    );
    fixture.attach(cx);
    assert_eq!(fixture.writes.lock().unwrap().len(), 1);
    let cursor = fixture.persisted_state().cursor().cloned().unwrap();

    fixture.replica.set_locked(false);
    cx.run_until_parked();
    assert_eq!(fixture.writes.lock().unwrap().len(), 2);
    assert_eq!(fixture.persisted_state().cursor(), Some(&cursor));

    fixture.replica.set_locked(false);
    cx.run_until_parked();
    assert_eq!(fixture.writes.lock().unwrap().len(), 2);
    assert!(matches!(fixture.status(cx), ReplicationStatus::Synced));
}

#[gpui::test]
async fn a_restart_continues_from_the_persisted_state_without_resending(
    cx: &mut gpui::TestAppContext,
) {
    let original = profile("a");
    let fixture = Fixture::new(cx, std::slice::from_ref(&original));
    fixture.attach(cx);
    let saved = fixture.persisted_state();
    let cursor = saved.cursor().cloned().expect("a cursor was kept");
    let added = profile("added");
    fixture.replica.write_remote(added.clone());
    let restarted = Fixture::resumed(
        cx,
        std::slice::from_ref(&original),
        saved,
        fixture.replica.clone(),
    );
    restarted.attach(cx);
    assert_eq!(restarted.local(cx, &added), Some(added));
    assert_eq!(restarted.put_count(), 1);
    assert!(
        restarted
            .replica
            .calls()
            .contains(&ReplicaCall::Changes(Some(cursor.as_str().to_owned())))
    );
}

impl Fixture {
    fn detach(&self, cx: &mut gpui::TestAppContext) {
        self.replication
            .update(cx, |replication, cx| replication.detach(cx));
        cx.run_until_parked();
    }
}

#[gpui::test]
async fn detaching_stops_synchronizing_and_forgets_the_agreement(cx: &mut gpui::TestAppContext) {
    let original = profile("a");
    let fixture = Fixture::new(cx, std::slice::from_ref(&original));
    fixture.attach(cx);
    fixture.detach(cx);
    assert!(matches!(fixture.status(cx), ReplicationStatus::Detached));
    let local = profile("local");
    fixture.save(cx, local.clone()).await;
    fixture.replica.write_remote(profile("remote"));
    cx.run_until_parked();
    assert_eq!(fixture.put_count(), 1);
    assert_eq!(fixture.local(cx, &profile("remote")), None);
    assert!(fixture.replica.profile(local.id).is_none());
    assert!(fixture.persisted_state().entry(original.id).is_none());
}

#[gpui::test]
async fn detaching_empties_the_mirror_but_not_the_replica(cx: &mut gpui::TestAppContext) {
    let (agreed, edited) = (profile("agreed"), profile("edited"));
    let fixture = Fixture::new(cx, &[agreed.clone(), edited.clone()]);
    fixture.attach(cx);
    fixture.replica.set_offline(true);
    fixture.save(cx, at_host(&edited, "unsent.example")).await;
    fixture.detach(cx);
    assert_eq!(fixture.local(cx, &agreed), None);
    assert_eq!(fixture.local(cx, &edited), None);
    assert_eq!(fixture.replica.profile(agreed.id), Some(agreed));
}

#[gpui::test]
async fn attaching_again_after_detaching_shows_the_account_afresh(cx: &mut gpui::TestAppContext) {
    let agreed = profile("agreed");
    let fixture = Fixture::new(cx, std::slice::from_ref(&agreed));
    fixture.attach(cx);
    fixture.detach(cx);
    assert_eq!(fixture.local(cx, &agreed), None);
    fixture.attach(cx);
    assert_eq!(fixture.local(cx, &agreed), Some(agreed));
}

#[gpui::test]
async fn attaching_another_replica_moves_synchronization_to_it(cx: &mut gpui::TestAppContext) {
    let original = profile("a");
    let fixture = Fixture::new(cx, std::slice::from_ref(&original));
    fixture.attach(cx);
    fixture.detach(cx);
    let second = Arc::new(MemoryReplica::new());
    fixture
        .replication
        .update(cx, |replication, cx| replication.attach(second.clone(), cx));
    cx.run_until_parked();
    // What was agreed with the first replica belongs to it, not to the second.
    assert_eq!(second.profile(original.id), None);
    assert_eq!(fixture.local(cx, &original), None);
    let added = profile("added");
    fixture.save(cx, added.clone()).await;
    assert_eq!(second.profile(added.id), Some(added));
    assert_eq!(fixture.put_count(), 1);
}

#[gpui::test]
async fn changes_are_read_page_by_page_until_none_remain(cx: &mut gpui::TestAppContext) {
    let fixture = Fixture::new(cx, &[]);
    let remote: Vec<Profile> = ["a", "b", "c"].iter().map(|name| profile(name)).collect();
    for profile in &remote {
        fixture.replica.write_remote(profile.clone());
    }
    fixture.replica.page_size(1);
    fixture.attach(cx);
    for profile in &remote {
        assert_eq!(fixture.local(cx, profile), Some(profile.clone()));
    }
    assert!(matches!(fixture.status(cx), ReplicationStatus::Synced));
}

#[gpui::test]
async fn nothing_is_synchronized_while_the_local_document_failed_to_load(
    cx: &mut gpui::TestAppContext,
) {
    let kept = profile("kept");
    let mut state = ReplicaState::default();
    state.agree(
        kept.id,
        SyncedEntry {
            version: ReplicaVersion::new(1),
            profile: kept.clone(),
        },
    );
    state.advance(ReplicaCursor::new("1"));
    let replica = Arc::new(MemoryReplica::new());
    replica.write_remote(kept.clone());
    let unreadable = ConnectionStore::prepared(
        Profiles::default(),
        Recents::default(),
        Arc::new(|_| Box::pin(async { Ok(()) })),
        Arc::new(|_| Box::pin(async { Ok(()) })),
        Some(Arc::new(ConnectionStorageError::new(
            ConnectionDocument::Profiles,
            StorageOperation::Read,
            std::io::Error::from(std::io::ErrorKind::PermissionDenied),
        ))),
        Arc::new(nocterm_connections_model::value_ports::SuppliedValues::new(
            1, 0,
        )),
    );
    let fixture = Fixture::over(cx, unreadable, state, replica);
    fixture.attach(cx);
    assert_eq!(fixture.replica.writes(), []);
    assert!(matches!(
        fixture.status(cx),
        ReplicationStatus::Failed(ReplicationFailure::LocalUnavailable)
    ));
}

#[gpui::test]
fn detaching_at_a_group_publication_clears_the_partial_import_and_agreement(
    cx: &mut gpui::TestAppContext,
) {
    let fixture = Fixture::new(cx, &[]);
    for index in 0..65 {
        fixture
            .replica
            .write_remote(profile(&format!("entry-{index:03}")));
    }
    let carrier = fixture.store.update(cx, |store, cx| store.publications(cx));
    let mut attached = Some(fixture.replication.clone());
    let _subscription = cx.update(|cx| {
        cx.observe(&carrier, move |carrier, cx| {
            if carrier.read(cx).current().iter().count() == 64
                && let Some(replication) = attached.take()
            {
                replication.update(cx, |replication, cx| replication.detach(cx));
            }
        })
    });

    fixture.attach(cx);
    assert!(matches!(fixture.status(cx), ReplicationStatus::Detached));
    assert!(
        fixture
            .store
            .read_with(cx, |store, cx| store.profiles(cx).is_empty())
    );
    let state = fixture.persisted_state();
    assert!(state.cursor().is_none());
    assert_eq!(state.entries().count(), 0);
    assert!(fixture.replica.writes().is_empty());
}

#[gpui::test]
fn a_replacement_replica_waits_for_the_whole_mirror_to_clear(cx: &mut gpui::TestAppContext) {
    let original: Vec<_> = (0..96)
        .map(|index| profile(&format!("original-{index:03}")))
        .collect();
    let replica = Arc::new(MemoryReplica::new());
    for profile in &original {
        replica.write_remote(profile.clone());
    }
    let (writer, release, writes) = gated_writer().into_parts();
    let store = ConnectionStore::with_backends(
        profiles_of(&original),
        Recents::default(),
        writer,
        Arc::new(|_| Box::pin(async { Ok(()) })),
    );
    let fixture = Fixture::over(cx, store, ReplicaState::default(), replica);
    fixture.attach(cx);
    assert!(matches!(fixture.status(cx), ReplicationStatus::Synced));
    let replacement = Arc::new(MemoryReplica::new());
    fixture.replication.update(cx, |replication, cx| {
        replication.detach(cx);
        replication.attach(replacement.clone(), cx);
    });
    cx.run_until_parked();
    assert!(replacement.calls().is_empty());
    assert!(
        fixture
            .store
            .read_with(cx, |store, cx| store.profiles(cx).iter().eq(&original))
    );
    assert_eq!(writes.lock().unwrap().len(), 1);
    assert!(writes.lock().unwrap()[0].is_empty());

    let failed = nocterm_store::StoreError::backend(std::io::Error::other("clear failed"));
    release.send(Err(failed)).unwrap();
    cx.run_until_parked();
    assert!(matches!(
        fixture.status(cx),
        ReplicationStatus::Failed(ReplicationFailure::Local(_))
    ));
    assert!(replacement.calls().is_empty());

    fixture.replication.update(cx, |replication, cx| {
        replication.detach(cx);
        replication.attach(replacement.clone(), cx);
    });
    cx.run_until_parked();
    assert!(matches!(fixture.status(cx), ReplicationStatus::Synced));
    assert_eq!(writes.lock().unwrap().len(), 2);
    assert!(
        fixture
            .store
            .read_with(cx, |store, cx| store.profiles(cx).is_empty())
    );
    assert!(!replacement.calls().is_empty());
    assert!(replacement.writes().is_empty());
}

#[gpui::test]
fn clearing_the_mirror_publishes_once_and_keeps_legacy_folder_and_recent_semantics(
    cx: &mut gpui::TestAppContext,
) {
    use nocterm_connections_model::{jump_route::JumpHostEntry, profiles::Recent};

    let direct = profile("direct");
    let mut repeated = profile("repeated");
    repeated.group = Some("first".into());
    let mut routed = repeated.clone();
    routed.group = Some("last".into());
    routed.jump_hosts = vec![JumpHostEntry::Address(Target::new(
        "ci",
        "gateway.example",
        22,
    ))];
    let mut document =
        toml::Value::try_from(profiles_of(&[direct.clone(), repeated.clone()])).unwrap();
    document
        .get_mut("connection")
        .unwrap()
        .as_array_mut()
        .unwrap()
        .push(toml::Value::try_from(&routed).unwrap());
    document
        .as_table_mut()
        .unwrap()
        .insert("future".into(), toml::Value::String("metadata".into()));
    let profiles: Profiles = document.try_into().unwrap();
    let mut expected = profiles.clone();
    for item in profiles.iter() {
        expected.remove(item.id);
    }
    let mut recents = Recents::default();
    for profile in [&direct, &repeated] {
        recents.record(Recent {
            options: profile.options.clone(),
            target: profile.target.clone(),
            auth: profile.auth.clone(),
            profile: Some(profile.id),
            last_used: 12,
            credential: None,
            launch: None,
        });
    }
    let fixture = Fixture::over(
        cx,
        ConnectionStore::with_documents(profiles, recents),
        ReplicaState::default(),
        Arc::new(MemoryReplica::new()),
    );
    let carrier = fixture.store.update(cx, |store, cx| store.publications(cx));
    let published = Arc::new(Mutex::new(Vec::new()));
    let observed = published.clone();
    let _subscription = cx.update(|cx| {
        cx.observe(&carrier, move |carrier, cx| {
            observed
                .lock()
                .unwrap()
                .push(carrier.read(cx).current().iter().count());
        })
    });
    fixture.detach(cx);
    assert_eq!(*published.lock().unwrap(), [0]);
    fixture.store.read_with(cx, |store, cx| {
        assert_eq!(store.profiles(cx), &expected);
        let recents: Vec<_> = store.recents(cx).iter().collect();
        assert_eq!(recents.len(), 1);
        assert_eq!(recents[0].target, direct.target);
        assert!(recents[0].profile.is_none());
    });
}
