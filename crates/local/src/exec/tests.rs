use std::time::{Duration, Instant};

use super::*;

fn collect(mut output: ExecOutput) -> String {
    block_on(async {
        let mut collected = Vec::new();
        while let Some(chunk) = output.next().await {
            collected.extend(chunk);
        }
        String::from_utf8(collected).unwrap()
    })
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "native performance measurement; run alone with --ignored --nocapture"]
fn idle_native_commands_benchmark() {
    fn worker_counters() -> (u64, u64, u64) {
        let mut counters = (0, 0, 0);
        for worker in std::fs::read_dir("/proc/self/task").unwrap() {
            let worker = worker.unwrap().path();
            let Ok(name) = std::fs::read_to_string(worker.join("comm")) else {
                continue;
            };
            if !matches!(
                name.trim_end(),
                "nocterm-exec-ou" | "nocterm-exec-er" | "nocterm-exec-wa"
            ) {
                continue;
            }
            // A worker can exit while cancellation is being observed.
            let Ok(times) = std::fs::read_to_string(worker.join("schedstat")) else {
                continue;
            };
            let fields: Vec<u64> = times
                .split_whitespace()
                .map(|field| field.parse().unwrap())
                .collect();
            counters.0 += fields[0];
            counters.1 += fields[2];
            counters.2 += 1;
        }
        counters
    }
    for count in [1, 16] {
        let executor = LocalExec::default();
        let jobs: Vec<_> = (0..count)
            .map(|_| {
                block_on(
                    executor.exec(
                        ExecRequest::new("sh")
                            .arg("-c")
                            .arg("echo ready; exec sleep 30"),
                    ),
                )
                .unwrap()
            })
            .collect();
        let mut jobs = jobs;
        for job in &mut jobs {
            assert_eq!(block_on(job.next()).as_deref(), Some(&b"ready\n"[..]));
        }
        thread::sleep(Duration::from_millis(200));
        let before = worker_counters();
        assert_eq!(before.2, count * 3);
        let started = Instant::now();
        thread::sleep(Duration::from_secs(2));
        let after = worker_counters();
        assert_eq!(after.2, before.2);
        writeln!(
            std::io::stdout().lock(),
            "{count} quiet commands over {:.3}s: {:.3}ms worker CPU, {} scheduler slices",
            started.elapsed().as_secs_f64(),
            (after.0 - before.0) as f64 / 1_000_000.,
            after.1 - before.1
        )
        .unwrap();
        drop(jobs);
        let deadline = Instant::now() + Duration::from_secs(2);
        while worker_counters().2 != 0 {
            assert!(
                Instant::now() < deadline,
                "idle worker cancellation stalled"
            );
            thread::sleep(Duration::from_millis(20));
        }
    }
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "native performance measurement; run alone with --ignored --nocapture"]
fn measure_native_command_exit_with_inherited_pipes() {
    use nix::{sys::stat::Mode, unistd::mkfifo};

    let directory = tempfile::tempdir().unwrap();
    let trigger = directory.path().join("trigger");
    mkfifo(&trigger, Mode::S_IRUSR | Mode::S_IWUSR).unwrap();
    let exec = LocalExec::default();
    let mut timings = Vec::new();
    for sample in 0..20 {
        let request = ExecRequest::new("sh")
            .args([
                "-c",
                "sleep 10 & printf 'ready\\n'; IFS= read -r trigger < \"$1\"; exit 7",
                "measure",
            ])
            .arg(trigger.to_str().unwrap());
        let mut output = block_on(exec.exec(request)).unwrap();
        assert_eq!(block_on(output.next()).as_deref(), Some(&b"ready\n"[..]));
        let mut signal = std::fs::OpenOptions::new()
            .write(true)
            .open(&trigger)
            .unwrap();
        thread::sleep(Duration::from_millis(180 + (sample * 37) % 100));
        let started = Instant::now();
        signal.write_all(b"go\n").unwrap();
        let exit = block_on(output.exit());
        timings.push(started.elapsed());
        assert_eq!(exit.status, Some(7));
    }
    timings.sort_unstable();
    writeln!(
        std::io::stdout().lock(),
        "FIFO release to collected exit with inherited pipes: p50 {:.3}ms p95 {:.3}ms",
        timings[timings.len() / 2].as_secs_f64() * 1_000.,
        timings[timings.len() * 95 / 100 - 1].as_secs_f64() * 1_000.
    )
    .unwrap();
}

#[test]
fn runs_a_script_from_its_input() {
    let request = ExecRequest::new("sh")
        .arg("-s")
        .stdin("echo one; echo \"$((40 + 2))\"\n");
    let output = block_on(LocalExec::default().exec(request)).unwrap();
    assert_eq!(collect(output), "one\n42\n");
}

#[test]
fn dropping_the_output_stops_the_program_and_its_children() {
    let marker = tempfile::tempdir().unwrap();
    let file = marker.path().join("alive");
    let script = format!(
        "echo started; (sleep 0.3; touch '{}') & wait",
        file.display()
    );
    let request = ExecRequest::new("sh").arg("-c").arg(script);
    let mut output = block_on(LocalExec::default().exec(request)).unwrap();
    assert_eq!(block_on(output.next()).as_deref(), Some(&b"started\n"[..]));
    drop(output);
    thread::sleep(Duration::from_millis(600));
    assert!(!file.exists(), "the background child was stopped too");
}

#[test]
fn revoking_a_running_command_stops_its_children_while_its_output_is_retained() {
    use nocterm_session::testing::ScriptedConnectionSource;

    let marker = tempfile::tempdir().unwrap();
    let file = marker.path().join("alive");
    let source = ScriptedConnectionSource::default();
    let exec = ScopedLocalExec::new(source.source());
    let request = ExecRequest::new("sh")
        .args([
            "-c",
            "(sleep 0.5; touch \"$1\") & echo started; wait",
            "revocation",
        ])
        .arg(file.to_str().unwrap());
    let mut output = block_on(exec.exec(request)).unwrap();
    assert_eq!(block_on(output.next()).as_deref(), Some(&b"started\n"[..]));
    source.revoke();
    thread::sleep(Duration::from_millis(700));
    assert!(!file.exists());
    assert_eq!(block_on(output.next()), None);
}

#[test]
fn programs_report_their_exit_and_errors() {
    let request = ExecRequest::new("sh")
        .arg("-c")
        .arg("echo out; echo 'no such container' >&2; exit 3");
    let collected = block_on(
        block_on(LocalExec::default().exec(request))
            .unwrap()
            .collect(1024),
    );
    assert_eq!(collected.text(), "out\n");
    assert_eq!(collected.exit.status, Some(3));
    assert_eq!(collected.exit.error(), "no such container");
    let fine = block_on(LocalExec::default().exec(ExecRequest::new("true"))).unwrap();
    assert!(block_on(fine.exit()).success());
}

#[test]
fn programs_run_on_a_terminal_of_their_own() {
    use nocterm_session::{CloseReason, Event, PtySize};
    let session = LocalExec::default().terminal(TerminalRequest {
        program: ExecRequest::new("sh")
            .arg("-c")
            .arg("test -t 1 && echo on-a-tty; exit 4"),
        term: "xterm-256color".into(),
        size: PtySize::default(),
    });
    let mut output = String::new();
    let reason = block_on(async {
        loop {
            match session.next_event().await {
                Some(Event::Output(bytes)) => output.push_str(&String::from_utf8_lossy(&bytes)),
                Some(Event::Closed(reason)) => break reason,
                Some(_) => {}
                None => panic!("the session ended without saying why"),
            }
        }
    });
    assert!(output.contains("on-a-tty"), "{output:?}");
    assert_eq!(reason, CloseReason::Exited(Some(4)));
}

#[test]
fn a_missing_program_is_an_error() {
    let started = Instant::now();
    let error =
        block_on(LocalExec::default().exec(ExecRequest::new("/nonexistent/nocterm"))).unwrap_err();
    assert_eq!(error, ExecError::NotFound("/nonexistent/nocterm".into()));
    assert!(started.elapsed() < Duration::from_secs(5));
}

#[test]
fn constructing_or_dropping_an_unpolled_exec_never_spawns() {
    let directory = tempfile::tempdir().unwrap();
    let marker = directory.path().join("unexpected");
    let request = ExecRequest::new("touch").arg(marker.to_string_lossy().to_string());
    let future = LocalExec::default().exec(request);
    thread::sleep(Duration::from_millis(50));
    assert!(!marker.exists());
    drop(future);
    thread::sleep(Duration::from_millis(50));
    assert!(!marker.exists());
}

#[test]
fn exited_leader_does_not_leave_descendants_or_hold_stdout_open() {
    let directory = tempfile::tempdir().unwrap();
    let marker = directory.path().join("unexpected");
    let request = ExecRequest::new("sh").arg("-c").arg(format!(
        "echo started; (sleep 1; touch '{}') & exit 7",
        marker.display()
    ));
    let started = Instant::now();
    let collected = block_on(
        block_on(LocalExec::default().exec(request))
            .unwrap()
            .collect(1024),
    );
    assert_eq!(collected.text(), "started\n");
    assert_eq!(collected.exit.status, Some(7));
    assert!(started.elapsed() < Duration::from_millis(900));
    thread::sleep(Duration::from_millis(1200));
    assert!(!marker.exists());
}

#[test]
fn cancellation_after_parent_exit_kills_a_child_that_closed_its_output() {
    let directory = tempfile::tempdir().unwrap();
    let marker = directory.path().join("unexpected");
    let request = ExecRequest::new("sh").arg("-c").arg(format!(
        "echo started; (exec >/dev/null 2>&1; sleep 0.3; touch '{}') & exit",
        marker.display()
    ));
    let output = block_on(LocalExec::default().exec(request)).unwrap();
    thread::sleep(Duration::from_millis(100));
    drop(output);
    thread::sleep(Duration::from_millis(500));
    assert!(!marker.exists());
}

#[test]
fn exit_observation_does_not_discard_buffered_output() {
    let request = ExecRequest::new("sh")
        .arg("-c")
        .arg("i=0; while [ $i -lt 4096 ]; do printf '1234567890\\n'; i=$((i+1)); done; exit 9");
    let collected = block_on(
        block_on(LocalExec::default().exec(request))
            .unwrap()
            .collect(128 * 1024),
    );
    assert_eq!(collected.stdout.len(), 4096 * 11);
    assert_eq!(collected.exit.status, Some(9));
}

#[test]
fn dropping_the_startup_process_guard_stops_the_whole_group() {
    let directory = tempfile::tempdir().unwrap();
    let marker = directory.path().join("unexpected");
    let request = ExecRequest::new("sh")
        .arg("-c")
        .arg(format!("(sleep 0.3; touch '{}') & wait", marker.display()));
    let process = process::Process::spawn(&request, &Default::default()).unwrap();
    thread::sleep(Duration::from_millis(50));
    // This is also the cleanup path when pipe/worker setup fails.
    drop(process);
    thread::sleep(Duration::from_millis(500));
    assert!(!marker.exists());
}

#[test]
fn cancellation_interrupts_a_backpressured_output_worker_and_stops_descendants() {
    let directory = tempfile::tempdir().unwrap();
    let marker = directory.path().join("unexpected");
    let request = ExecRequest::new("sh").arg("-c").arg(format!(
        "(sleep 1; touch '{}') & while :; do printf '%01024d\\n' 0; done",
        marker.display()
    ));
    let mut output = block_on(LocalExec::default().exec(request)).unwrap();
    assert!(block_on(output.next()).is_some());
    // Leave stdout unread long enough to fill the bounded ExecOutput queue.
    thread::sleep(Duration::from_millis(100));
    drop(output);
    thread::sleep(Duration::from_millis(1200));
    assert!(
        !marker.exists(),
        "cancellation must bypass output backpressure"
    );
}

#[test]
fn cloned_executors_share_the_native_command_capacity_and_release_it_after_cleanup() {
    let exec = LocalExec::default();
    let clone = exec.clone();
    let mut outputs = Vec::new();
    for _ in 0..32 {
        let mut output =
            block_on(exec.exec(ExecRequest::new("sh").args(["-c", "echo ready; sleep 60"])))
                .unwrap();
        assert!(block_on(output.next()).is_some());
        outputs.push(output);
    }
    assert!(matches!(
        block_on(clone.exec(ExecRequest::new("true"))),
        Err(ExecError::Failed(_))
    ));
    drop(outputs.pop());
    let deadline = Instant::now() + Duration::from_secs(5);
    let output = loop {
        match block_on(clone.exec(ExecRequest::new("true"))) {
            Ok(output) => break output,
            Err(_) if Instant::now() < deadline => thread::sleep(Duration::from_millis(10)),
            error => panic!("command capacity did not recover: {error:?}"),
        }
    };
    assert!(block_on(output.exit()).success());
}
