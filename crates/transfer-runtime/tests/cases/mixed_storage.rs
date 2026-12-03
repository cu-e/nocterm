use std::{
    io::Write as _,
    path::Path,
    sync::{Arc, mpsc},
    thread,
    time::{Duration, Instant},
};

use nocterm_session::{
    RemoteFs as _,
    testing::{FsOperation, Gate},
};
use nocterm_transfers::{
    CollisionPolicy, TransferId, TransferLimits, TransferRequests as _, TransferState,
};

use super::{Fixture, native};

fn downloads_waiting_for_sync(fixture: &Fixture) -> (TransferId, Gate) {
    let gate = Gate::pending();
    let hold = gate.clone();
    let (at_sync, syncs) = mpsc::channel();
    fixture
        .local
        .observe_local(Arc::new(move |operation, _: &Path| {
            if operation == FsOperation::Sync {
                let _ = at_sync.send(());
                futures::executor::block_on(hold.wait());
            }
        }));
    let parallel = TransferLimits::default().queue().parallel();
    let sources = (0..parallel)
        .map(|file| {
            let name = format!("/incoming-{file}");
            fixture.remote.seed_file(&name, b"incoming").unwrap();
            name
        })
        .collect();
    let id = fixture.download(sources, CollisionPolicy::Skip);
    for _ in 0..parallel {
        if let Err(error) = syncs.recv_timeout(Duration::from_secs(5)) {
            gate.release();
            panic!("a download did not start syncing: {error}");
        }
    }
    (id, gate)
}

fn check_downloads(fixture: &Fixture, download: TransferId) {
    let done = fixture.finished(download);
    assert_eq!(done.state, TransferState::Completed);
    let parallel = TransferLimits::default().queue().parallel();
    assert_eq!(done.completed_files, parallel as u64);
    for file in 0..parallel {
        assert_eq!(
            fixture.local_bytes(&format!("incoming-{file}")),
            b"incoming"
        );
    }
}

#[test]
fn an_empty_directory_upload_finishes_while_download_syncs_are_held() {
    let fixture = Fixture::new();
    let source = native("input/empty");
    fixture.local.seed_native_directory(&source).unwrap();
    let (download, gate) = downloads_waiting_for_sync(&fixture);
    let upload = fixture.upload(vec![source], CollisionPolicy::Skip);
    let deadline = Instant::now() + Duration::from_secs(3);
    let observed = loop {
        let progress = fixture.runtime.progress(upload).unwrap();
        if progress.state.finished() || Instant::now() >= deadline {
            break progress;
        }
        thread::sleep(Duration::from_millis(1));
    };
    let still_waiting = fixture.runtime.progress(download).unwrap();
    gate.release();
    check_downloads(&fixture, download);

    assert!(!still_waiting.state.finished());
    assert_eq!(observed.state, TransferState::Completed);
    assert_eq!(observed.prepared_directories, 1);
    assert!(
        futures::executor::block_on(fixture.remote.stat("/dest/empty"))
            .unwrap()
            .is_some()
    );
}

#[test]
#[ignore = "manual release timing fixture for simultaneous uploads and local syncs"]
fn measure_upload_discovery_during_held_download_syncs() {
    for hold in [Duration::ZERO, Duration::from_millis(120)] {
        let mut samples = Vec::new();
        for _ in 0..8 {
            let fixture = Fixture::new();
            let source = native("input/outgoing");
            fixture
                .local
                .seed_native_file(&source, b"outgoing")
                .unwrap();
            let (download, gate) = downloads_waiting_for_sync(&fixture);
            let started = Instant::now();
            let upload = fixture.upload(vec![source], CollisionPolicy::Skip);
            let mut first_file = None;
            loop {
                let progress = fixture.runtime.progress(upload).unwrap();
                let elapsed = started.elapsed();
                if progress.discovered_files == 1 {
                    first_file.get_or_insert(elapsed);
                }
                if elapsed >= hold {
                    gate.release();
                }
                if progress.state.finished() {
                    assert_eq!(progress.sent_bytes, 8);
                    samples.push((
                        first_file.unwrap().as_secs_f64() * 1_000.,
                        elapsed.as_secs_f64() * 1_000.,
                    ));
                    break;
                }
                if elapsed >= Duration::from_secs(5) {
                    panic!("upload stalled");
                }
                thread::sleep(Duration::from_micros(250));
            }
            assert_eq!(fixture.remote.bytes("/dest/outgoing").unwrap(), b"outgoing");
            check_downloads(&fixture, download);
        }
        writeln!(
            std::io::stdout().lock(),
            "hold_ms={} discovery_and_finish_ms={samples:?}",
            hold.as_millis()
        )
        .unwrap();
    }
}
