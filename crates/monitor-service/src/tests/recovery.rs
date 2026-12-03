use super::*;
use crate::MonitorWatch;
use gpui::Entity;
use nocterm_session::ExecSink;

fn subscribe(exec: &Arc<FakeExec>, cx: &mut TestAppContext) -> (Entity<MonitorWatch>, Entity<()>) {
    let registry = MonitorWatches::default();
    let result = cx.update(|cx| {
        let consumer = cx.new(|_| ());
        let watch = registry.watch(exec.clone(), false, Some(Platform::Linux), cx);
        watch.update(cx, |watch, cx| {
            watch.subscribe(consumer.entity_id(), plan(MonitorMetric::Memory, 2), cx)
        });
        (watch, consumer)
    });
    cx.run_until_parked();
    result
}

fn sample(sink: &ExecSink, available: u32, cx: &mut TestAppContext) {
    futures::executor::block_on(sink.send(
        format!("@@meminfo\nMemTotal: 1000\nMemAvailable: {available}\n@@end\n").into_bytes(),
    ));
    cx.run_until_parked();
}

fn advance(duration: Duration, cx: &mut TestAppContext) {
    cx.executor().advance_clock(duration);
    cx.run_until_parked();
}

fn stop(sink: ExecSink, cx: &mut TestAppContext) {
    sink.finish(ExecExit::default());
    drop(sink);
    cx.run_until_parked();
}

fn pause(seconds: u64, cx: &mut TestAppContext) {
    advance(Duration::from_secs(seconds), cx);
}

#[gpui::test]
fn a_running_monitor_resumes_with_a_new_reading_after_one_second(cx: &mut TestAppContext) {
    let exec = Arc::new(FakeExec::default());
    let ended = exec.queue_stream("sh");
    let restarted = exec.queue_stream("sh");
    let (watch, _consumer) = subscribe(&exec, cx);

    sample(&ended, 250, cx);
    pause(1, cx);
    sample(&ended, 251, cx);
    stop(ended, cx);
    watch.read_with(cx, |watch, _| {
        assert!(matches!(watch.status(), WatchStatus::Failed(_)))
    });

    advance(Duration::from_millis(999), cx);
    assert_eq!(exec.requests().len(), 1);
    advance(Duration::from_millis(1), cx);
    assert_eq!(exec.requests().len(), 2);
    sample(&restarted, 300, cx);
    watch.read_with(cx, |watch, _| {
        assert_eq!(watch.status(), &WatchStatus::Running);
        assert_eq!(
            watch.reading().unwrap().1.memory,
            Some((1000 * 1024, 300 * 1024))
        );
    });
}

#[gpui::test]
fn another_short_run_waits_ten_seconds_and_sustained_collection_rearms_recovery(
    cx: &mut TestAppContext,
) {
    let exec = Arc::new(FakeExec::default());
    let first = exec.queue_stream("sh");
    let short = exec.queue_stream("sh");
    let sustained = exec.queue_stream("sh");
    let resumed = exec.queue_stream("sh");
    let (_watch, _consumer) = subscribe(&exec, cx);

    sample(&first, 200, cx);
    pause(1, cx);
    sample(&first, 201, cx);
    stop(first, cx);
    pause(1, cx);
    assert_eq!(exec.requests().len(), 2);

    sample(&short, 202, cx);
    pause(1, cx);
    sample(&short, 203, cx);
    stop(short, cx);
    pause(9, cx);
    assert_eq!(exec.requests().len(), 2);
    pause(1, cx);
    assert_eq!(exec.requests().len(), 3);

    sample(&sustained, 204, cx);
    pause(10, cx);
    sample(&sustained, 205, cx);
    stop(sustained, cx);
    pause(1, cx);
    assert_eq!(exec.requests().len(), 4);
    assert!(!resumed.is_closed());
}

#[gpui::test]
fn burst_only_collector_waits_ten_seconds_and_unsubscribe_cancels_recovery(
    cx: &mut TestAppContext,
) {
    let exec = Arc::new(FakeExec::default());
    let burst = exec.queue_stream("sh");
    let retry = exec.queue_stream("sh");
    let (watch, consumer) = subscribe(&exec, cx);

    sample(&burst, 250, cx);
    sample(&burst, 260, cx);
    stop(burst, cx);
    pause(9, cx);
    assert_eq!(exec.requests().len(), 1);
    pause(1, cx);
    assert_eq!(exec.requests().len(), 2);
    stop(retry, cx);
    watch.update(cx, |watch, cx| watch.unsubscribe(consumer.entity_id(), cx));
    pause(20, cx);
    assert_eq!(exec.requests().len(), 2);
    watch.read_with(cx, |watch, _| assert_eq!(watch.status(), &WatchStatus::Off));
}

#[gpui::test]
#[ignore = "manual retry work count over three virtual minutes"]
fn measure_monitor_retry_attempts(cx: &mut TestAppContext) {
    use std::io::Write as _;
    for warmed in [false, true] {
        let exec = Arc::new(FakeExec::new(vec![(
            "sh",
            Ok((
                "@@meminfo\nMemTotal: 1000\nMemAvailable: 250\n@@end\n",
                17,
                "",
            )),
        )]));
        let first = warmed.then(|| exec.queue_stream("sh"));
        let (_watch, _consumer) = subscribe(&exec, cx);
        if let Some(first) = first {
            sample(&first, 249, cx);
            pause(1, cx);
            sample(&first, 250, cx);
            stop(first, cx);
        }
        pause(1, cx);
        let first_second = exec.requests().len();
        pause(179, cx);
        let launches = exec.requests().len();
        assert_eq!(first_second, if warmed { 2 } else { 1 });
        assert_eq!(launches, 19);
        writeln!(
            std::io::stdout().lock(),
            "previously running={warmed} starts by 1 s={first_second} by 180 s={launches}"
        )
        .unwrap();
    }
}
