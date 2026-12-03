use std::{hint::black_box, io::Write as _, time::Instant};

use nocterm_session::{
    FsError,
    testing::{FsOperation, Gate},
};
use nocterm_transfers::{CollisionPolicy, TransferCause, TransferService as _};

use super::{Fixture, wait};

#[test]
#[ignore = "manual release timing fixture for published transfer progress"]
fn measure_snapshots_with_retained_transfer_diagnostics() {
    for (history, issues) in [(0, 0), (64, 0), (64, 100)] {
        let fixture = Fixture::new();
        let mut ids = Vec::new();
        for index in 0..history {
            let source = format!("/completed-{index}");
            fixture
                .remote
                .seed_file(&source, b"complete".to_vec())
                .unwrap();
            let mut sources = vec![source];
            sources.extend((0..issues).map(|issue| format!("/missing-{index}-{issue}")));
            let id = fixture.download(sources, CollisionPolicy::Skip);
            let done = fixture.finished(id);
            assert_eq!(done.sent_bytes, 8);
            assert_eq!(done.errors.len(), issues);
            assert!(done.errors.iter().all(|issue| matches!(
                issue.cause(),
                TransferCause::Remote(FsError::NotFound { .. })
            )));
            ids.push(id);
        }

        let payload = vec![0x5a; 256 * 1024];
        fixture
            .remote
            .seed_file("/active", payload.clone())
            .unwrap();
        let gate = Gate::pending();
        fixture
            .remote
            .suspend_next(FsOperation::Read, "/active", gate.clone());
        let active = fixture.download(vec!["/active".into()], CollisionPolicy::Skip);
        wait(|| fixture.remote.activity().live_downloads == 1);
        ids.push(active);
        let snapshot = fixture.runtime.snapshot();
        assert!(snapshot.iter().map(|row| row.id).eq(ids.into_iter().rev()));
        assert!(!snapshot[0].state.finished());

        let mut samples = Vec::with_capacity(2_000);
        for _ in 0..2_000 {
            let start = Instant::now();
            drop(black_box(fixture.runtime.snapshot()));
            samples.push(start.elapsed().as_nanos());
        }
        samples.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "history={history}, issues={issues}, snapshot median/p95 ns: {}/{}",
            samples[1_000],
            samples[1_900]
        )
        .unwrap();

        gate.release();
        assert_eq!(fixture.finished(active).sent_bytes, payload.len() as u64);
        assert_eq!(fixture.local_bytes("active"), payload);
        assert!(!snapshot[0].state.finished());
    }
}
