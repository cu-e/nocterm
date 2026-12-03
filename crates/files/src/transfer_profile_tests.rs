use super::*;
use gpui_kit::test::TestWindowExt as _;
use nocterm_session::{HostAddress, Target};
use nocterm_transfers::{
    TransferCause, TransferEvent, TransferIssue, TransferOperation, TransferService,
};
use std::{io::Write as _, time::Instant};

#[gpui_kit::test]
#[ignore = "manual measurement of progress publication to Explorer"]
fn measure_explorer_transfer_progress_with_retained_history(cx: &mut TestAppContext) {
    for (history, details) in [(0, 0), (64, 0), (64, 100)] {
        let directory = tempfile::tempdir().unwrap();
        let (deps, _, recording) = transfer_fixture_deps_at(directory.path());
        let remote = transfer_remote(true);
        let host = HostAddress::direct(Target::new("test", "host", 22));
        let enqueue = |index| {
            recording
                .enqueue(UploadRequest {
                    sources: vec![directory.path().join(format!("file-{index:03}"))],
                    host: host.clone(),
                    destination: format!("/home/test/incoming/{index:03}"),
                    fs: remote.clone(),
                    collisions: CollisionPolicy::Skip,
                })
                .unwrap()
        };
        for i in 0..history {
            let id = enqueue(i);
            for _ in 0..details {
                let notice = TransferIssue::new(
                    None,
                    TransferOperation::Discover,
                    TransferCause::SpecialFile,
                );
                recording
                    .advance(id, TransferEvent::Notice(notice))
                    .unwrap();
            }
            complete_recorded(&recording, id);
        }
        let active = enqueue(history);
        for event in [
            TransferEvent::FileStarted,
            TransferEvent::DiscoveredFile { bytes: 128 * 1024 },
            TransferEvent::DiscoveryComplete,
        ] {
            recording.advance(active, event).unwrap();
        }
        let (handle, workspace, _, panel, _installed) =
            panel_fixture_with_installation(cx, remote, deps);
        transfer_ui::show_local(cx, handle, &workspace, &panel, directory.path());
        let draw = |cx: &mut TestAppContext, active: bool| {
            cx.update_window(handle, |_, window, cx| {
                window.render_frame(cx);
                assert_eq!(window.try_find("remote-transfers").is_some(), active);
            })
            .unwrap();
        };
        draw(cx, true);
        let mut times = Vec::with_capacity(80);
        for _ in 0..80 {
            let start = Instant::now();
            recording
                .advance(active, TransferEvent::Acknowledged { bytes: 512 })
                .unwrap();
            cx.executor().advance_clock(Duration::from_millis(150));
            cx.run_until_parked();
            times.push(start.elapsed());
            draw(cx, true);
        }
        assert_eq!(recording.snapshot()[0].sent_bytes, 80 * 512);
        recording.cancel(active).unwrap();
        cx.executor().advance_clock(Duration::from_millis(150));
        cx.run_until_parked();
        draw(cx, false);
        times.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "history={history} details={details} publication p50={:?} p95={:?}",
            times[39],
            times[75],
        )
        .unwrap();
    }
}
