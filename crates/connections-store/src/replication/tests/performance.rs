use super::*;
use nocterm_core::persist::RevisionedFile;
use nocterm_store::{SnapshotWriter, StoreError};
use std::{
    io::Write as _,
    sync::atomic::{AtomicUsize, Ordering},
    time::{Duration, Instant},
};

fn agreed_catalog(cx: &mut gpui::TestAppContext, count: usize) -> (Fixture, Profile) {
    let local: Vec<_> = (0..count)
        .map(|index| profile(&format!("connection-{index:04}")))
        .collect();
    let replica = Arc::new(MemoryReplica::new());
    let mut state = ReplicaState::default();
    for entry in &local {
        let version = replica.write_remote(entry.clone());
        state.agree(
            entry.id,
            SyncedEntry {
                version,
                profile: entry.clone(),
            },
        );
    }
    state.advance(ReplicaCursor::new(count.to_string()));
    let last = local.last().unwrap().clone();
    (Fixture::resumed(cx, &local, state, replica), last)
}

#[gpui::test]
#[ignore = "manual release benchmark"]
fn measure_steady_profile_replication_rounds(cx: &mut gpui::TestAppContext) {
    for count in [32, 512, 4096] {
        let (fixture, last) = agreed_catalog(cx, count);
        fixture.attach(cx);
        assert!(matches!(fixture.status(cx), ReplicationStatus::Synced));
        assert!(fixture.writes.lock().unwrap().is_empty());
        let mut unchanged = Vec::with_capacity(9);
        let mut changed = Vec::with_capacity(9);
        for trial in 0..9 {
            let reads = fixture.replica.calls().len();
            let start = Instant::now();
            fixture.replica.set_locked(false);
            cx.run_until_parked();
            unchanged.push(start.elapsed());
            assert_eq!(fixture.replica.calls().len(), reads + 1);
            assert!(fixture.writes.lock().unwrap().is_empty());

            let edit = at_host(&last, &format!("updated-{trial}.example"));
            let start = Instant::now();
            let version = fixture.replica.write_remote(edit.clone());
            cx.run_until_parked();
            changed.push(start.elapsed());
            assert_eq!(fixture.local(cx, &last).as_ref(), Some(&edit));
            assert!(matches!(fixture.status(cx), ReplicationStatus::Synced));
            assert_eq!(
                fixture.persisted_state().entry(last.id).unwrap().version,
                version
            );
            fixture.writes.lock().unwrap().clear();
        }
        assert!(fixture.replica.writes().is_empty());
        unchanged.sort_unstable();
        changed.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{count} profiles, unchanged {:?}, one incoming edit {:?}",
            unchanged[4],
            changed[4]
        )
        .unwrap();
    }
}

#[gpui::test]
#[ignore = "manual release benchmark"]
fn measure_profile_replication_detach(cx: &mut gpui::TestAppContext) {
    for count in [32, 512, 4096] {
        let mut durations = Vec::new();
        for _ in 0..5 {
            let (fixture, _) = agreed_catalog(cx, count);
            fixture.attach(cx);
            assert!(matches!(fixture.status(cx), ReplicationStatus::Synced));
            let start = Instant::now();
            fixture
                .replication
                .update(cx, |replication, cx| replication.detach(cx));
            cx.run_until_parked();
            durations.push(start.elapsed());
            assert!(matches!(fixture.status(cx), ReplicationStatus::Detached));
            assert!(
                fixture
                    .store
                    .read_with(cx, |store, cx| store.profiles(cx).is_empty())
            );
            let state = fixture.persisted_state();
            assert_eq!(state.entries().count(), 0);
            assert!(state.cursor().is_none());
            assert!(fixture.replica.writes().is_empty());
        }
        durations.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{count} profiles, detach median {:?}",
            durations[2]
        )
        .unwrap();
    }
}

#[gpui::test]
#[ignore = "manual release benchmark; use TMPDIR to select the filesystem"]
fn measure_first_profile_replication(cx: &mut gpui::TestAppContext) {
    for count in [32, 256, 512] {
        let expected: Vec<_> = (0..count)
            .map(|index| profile(&format!("initial-{index:04}")))
            .collect();
        for disk in [false, true] {
            let mut samples = Vec::new();
            for _ in 0..3 {
                samples.push(first_replication(cx, &expected, disk));
            }
            samples.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "{count} profiles, file={disk}, {:?}, {} profile file writes",
                samples[1].0,
                samples[1].1
            )
            .unwrap();
        }
    }
}

#[gpui::test]
#[ignore = "manual release benchmark"]
fn measure_replication_with_large_profile_fields(cx: &mut gpui::TestAppContext) {
    for count in [32, 128, 256] {
        let expected: Vec<_> = (0..count)
            .map(|index| {
                let mut item = profile(&format!("large-{index:04}"));
                item.description = "a".repeat(48 * 1024);
                item
            })
            .collect();
        let mut samples: Vec<_> = (0..3)
            .map(|_| first_replication(cx, &expected, false).0)
            .collect();
        samples.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{count} profiles with 48 KiB descriptions, import median {:?}",
            samples[1]
        )
        .unwrap();
    }
}

fn first_replication(
    cx: &mut gpui::TestAppContext,
    expected: &[Profile],
    disk: bool,
) -> (Duration, usize) {
    let directory = tempfile::tempdir().unwrap();
    let file = RevisionedFile::new(directory.path().join("connections.toml"));
    let writes = Arc::new(AtomicUsize::new(0));
    let store = if disk {
        let profiles = file.load::<Profiles>().unwrap().unwrap_or_default();
        let observed = writes.clone();
        let destination = file.clone();
        let writer: SnapshotWriter<Profiles> = Arc::new(move |profiles| {
            let observed = observed.clone();
            let destination = destination.clone();
            Box::pin(async move {
                destination
                    .save_preserving(&profiles)
                    .map_err(StoreError::backend)?;
                observed.fetch_add(1, Ordering::Relaxed);
                Ok(())
            })
        });
        ConnectionStore::with_backends(
            profiles,
            Recents::default(),
            writer,
            Arc::new(|_| Box::pin(async { Ok(()) })),
        )
    } else {
        ConnectionStore::in_memory()
    };
    let store = cx.new(|_| store);
    let document = cx.new(|_| {
        ProfileReplication::state_document(
            ReplicaState::default(),
            Arc::new(|_| Box::pin(async { Ok(()) })),
        )
    });
    let replication = cx.new(|cx| ProfileReplication::new(store.clone(), document.clone(), cx));
    let replica = Arc::new(MemoryReplica::new());
    for profile in expected {
        replica.write_remote(profile.clone());
    }
    replica.page_size(64);
    let start = Instant::now();
    replication.update(cx, |replication, cx| {
        replication.attach(replica.clone(), cx)
    });
    cx.run_until_parked();
    let duration = start.elapsed();
    assert!(replication.read_with(cx, |replication, _| {
        matches!(replication.status(), ReplicationStatus::Synced)
    }));
    assert!(store.read_with(cx, |store, cx| store.profiles(cx).iter().eq(expected)));
    if disk {
        assert!(
            file.load::<Profiles>()
                .unwrap()
                .unwrap()
                .iter()
                .eq(expected)
        );
    }
    assert!(replica.writes().is_empty());
    assert!(document.read_with(cx, |state, _| {
        state.durable().entries().count() == expected.len() && state.durable().cursor().is_some()
    }));
    (duration, writes.load(Ordering::Relaxed))
}
