//! Real PTY fixtures use Unix shells, tools and process-group semantics.
#![cfg(unix)]

use super::*;
pub(super) fn request(launch: ShellLaunch) -> ConnectRequest {
    ConnectRequest {
        launch,
        target: nocterm_session::Target::new("user", "localhost", 22),
        auth: nocterm_session::Auth::Auto,
        term: "xterm-256color".into(),
        size: Default::default(),
        connect_timeout: std::time::Duration::from_secs(5),
        keepalive_interval: None,
        proxy: Default::default(),
        jumps: Vec::new(),
    }
}
pub(super) fn events(session: &Session) -> std::sync::mpsc::Receiver<Event> {
    let session = session.clone();
    let (tx, rx) = std::sync::mpsc::channel();
    thread::spawn(move || {
        block_on(async move {
            while let Some(event) = session.next_event().await {
                let closed = matches!(event, Event::Closed(_));
                if tx.send(event).is_err() || closed {
                    break;
                }
            }
        })
    });
    rx
}
pub(super) fn next(rx: &std::sync::mpsc::Receiver<Event>) -> Event {
    rx.recv_timeout(std::time::Duration::from_secs(10))
        .expect("PTY event timed out")
}

#[cfg(target_os = "linux")]
mod leader_exit;

#[test]
fn invalid_launch_reports_typed_failure_before_starting_a_pty() {
    let launch = ShellLaunch {
        program: Some("/a/nonexistent/program".into()),
        env: [("AUTH_TOKEN".into(), "private-value\0tail".into())].into(),
        ..Default::default()
    };
    let session = LocalTransport(launch.clone()).open(request(launch));
    let event = block_on(session.next_event()).unwrap();
    assert!(
        matches!(event, Event::Closed(CloseReason::Failed(SessionError::InvalidLaunch(
        nocterm_session::LaunchValidationError::NulEnvironmentValue { ref key }
    ))) if key == "AUTH_TOKEN")
    );
    assert!(!format!("{event:?}").contains("private-value"));
    assert!(block_on(session.next_event()).is_none());
}

#[cfg(unix)]
#[test]
fn isolated_command_has_only_explicit_environment() {
    let launch = ShellLaunch {
        program: Some("/usr/bin/env".into()),
        env: [
            ("AUTH_TEST_VALUE".into(), "literal value".into()),
            ("SHELL".into(), "/bin/sh".into()),
        ]
        .into(),
        integration: false,
        ..Default::default()
    };
    let session = IsolatedLocalTransport(launch.clone()).open(request(launch));
    let rx = events(&session);
    let mut output = Vec::new();
    loop {
        match next(&rx) {
            Event::Output(bytes) => output.extend(bytes),
            Event::Closed(reason) => {
                assert_eq!(reason, CloseReason::Exited(Some(0)));
                break;
            }
            _ => {}
        }
    }
    let output = String::from_utf8(output).unwrap();
    let mut lines = output.lines().collect::<Vec<_>>();
    lines.sort_unstable();
    assert_eq!(
        lines,
        vec![
            "AUTH_TEST_VALUE=literal value",
            "SHELL=/bin/sh",
            "TERM=xterm-256color"
        ]
    );
}

#[cfg(unix)]
#[test]
fn isolated_command_preserves_argv_and_nonzero_exit() {
    let launch = ShellLaunch {
        program: Some("/bin/sh".into()),
        args: vec![
            "-c".into(),
            "printf '%s' \"$1\"; exit 7".into(),
            "auth".into(),
            "$(printf injected); spaces & quotes'".into(),
        ],
        integration: false,
        ..Default::default()
    };
    let session = IsolatedLocalTransport(launch.clone()).open(request(launch));
    let rx = events(&session);
    let mut output = Vec::new();
    loop {
        match next(&rx) {
            Event::Output(bytes) => output.extend(bytes),
            Event::Closed(reason) => {
                assert_eq!(reason, CloseReason::Exited(Some(7)));
                break;
            }
            _ => {}
        }
    }
    assert_eq!(output, b"$(printf injected); spaces & quotes'");
}

#[cfg(unix)]
#[test]
fn isolated_command_user_close_reaps_process() {
    let launch = ShellLaunch {
        program: Some("/bin/sh".into()),
        args: vec!["-c".into(), "printf auth-ready; exec sleep 30".into()],
        env: [("PATH".into(), "/usr/bin:/bin".into())].into(),
        integration: false,
        ..Default::default()
    };
    let session = IsolatedLocalTransport(launch.clone()).open(request(launch));
    let rx = events(&session);
    while !matches!(next(&rx), Event::Output(_)) {}
    session.close();
    loop {
        if let Event::Closed(reason) = next(&rx) {
            assert_eq!(reason, CloseReason::ClosedByUser);
            break;
        }
    }
}

#[cfg(unix)]
#[test]
fn local_pty_emits_output_and_reaps_exit() {
    let launch = ShellLaunch {
        program: Some("/bin/sh".into()),
        args: vec![
            "-c".into(),
            "printf 'local-pty-ok %s %s' \"$TERM\" \"$TERM_PROGRAM\"; exit 7".into(),
        ],
        integration: false,
        ..Default::default()
    };
    let session = LocalTransport(launch.clone()).open(request(launch));
    let rx = events(&session);
    let mut output = Vec::new();
    loop {
        match next(&rx) {
            Event::Output(bytes) => output.extend(bytes),
            Event::Closed(CloseReason::Exited(Some(7))) => break,
            Event::Closed(other) => panic!("{other:?}"),
            _ => {}
        }
    }
    assert!(
        String::from_utf8_lossy(&output)
            .contains("local-pty-ok xterm-256color nocterm-kitty-graphics")
    );
}
#[cfg(unix)]
#[test]
fn launch_cwd_environment_and_resize_use_real_pty() {
    let directory = tempfile::tempdir().unwrap();
    let cwd = directory.path().join("space ' directory");
    std::fs::create_dir(&cwd).unwrap();
    let launch = ShellLaunch {
        program: Some("/bin/sh".into()),
        args: vec![
            "-c".into(),
            "pwd; printf '%s %s' \"$TERM_PROGRAM\" \"$NOCTERM_PTY_TEST\"; stty size".into(),
        ],
        cwd: Some(cwd.to_string_lossy().into_owned()),
        env: [
            ("NOCTERM_PTY_TEST".into(), "env-ok ".into()),
            ("TERM_PROGRAM".into(), "custom".into()),
        ]
        .into(),
        integration: false,
    };
    let mut req = request(launch.clone());
    req.size.cols = 97;
    req.size.rows = 31;
    let session = LocalTransport(launch).open(req);
    let rx = events(&session);
    let mut out = Vec::new();
    loop {
        match next(&rx) {
            Event::Output(bytes) => out.extend(bytes),
            Event::Closed(CloseReason::Exited(Some(0))) => break,
            Event::Closed(e) => panic!("{e:?}"),
            _ => {}
        }
    }
    let output = String::from_utf8_lossy(&out);
    assert!(output.contains(cwd.to_str().unwrap()));
    assert!(output.contains("custom env-ok 31 97"), "{output}");
}
#[cfg(unix)]
#[test]
fn close_terminates_and_reaps_an_interactive_process() {
    let launch = ShellLaunch {
        program: Some("/bin/sh".into()),
        args: vec!["-c".into(), "echo pid=$$; exec sleep 60".into()],
        integration: false,
        ..Default::default()
    };
    let session = LocalTransport(launch.clone()).open(request(launch));
    let rx = events(&session);
    let mut out = Vec::new();
    while !out.contains(&b'\n') {
        if let Event::Output(bytes) = next(&rx) {
            out.extend(bytes);
        }
    }
    let output = String::from_utf8_lossy(&out);
    let pid = output
        .trim()
        .strip_prefix("pid=")
        .unwrap()
        .parse::<i32>()
        .unwrap();
    session.close();
    loop {
        if let Event::Closed(reason) = next(&rx) {
            assert_eq!(reason, CloseReason::ClosedByUser);
            break;
        }
    }
    assert_eq!(
        nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None),
        Err(nix::errno::Errno::ESRCH)
    );
}
#[cfg(unix)]
#[test]
fn bash_integration_reports_prompt_cwd_and_execution() {
    let directory = tempfile::tempdir().unwrap();
    let launch = ShellLaunch {
        program: Some("/bin/bash".into()),
        cwd: Some(directory.path().to_string_lossy().into_owned()),
        env: std::collections::BTreeMap::from([(
            "HOME".into(),
            directory.path().to_string_lossy().into_owned(),
        )]),
        ..Default::default()
    };
    let session = LocalTransport(launch.clone()).open(request(launch));
    let rx = events(&session);
    let mut out = Vec::new();
    while !out.windows(6).any(|w| w == b"133;B\x07") {
        if let Event::Output(bytes) = next(&rx) {
            out.extend(bytes);
        }
    }
    assert!(String::from_utf8_lossy(&out).contains("7;file://localhost"));
    session.input(b"printf integration-ok\r".to_vec());
    out.clear();
    while !String::from_utf8_lossy(&out).contains("integration-ok\x1b]7;") {
        if let Event::Output(bytes) = next(&rx) {
            out.extend(bytes);
        }
    }
    assert!(out.windows(6).any(|w| w == b"133;C\x07"));
    session.close();
    loop {
        if matches!(next(&rx), Event::Closed(_)) {
            break;
        }
    }
}

#[cfg(unix)]
#[test]
fn zsh_and_fish_integration_keep_cwd_and_prompt_markers() {
    for executable in ["/usr/bin/zsh", "/usr/bin/fish"] {
        if !Path::new(executable).exists() {
            continue;
        }
        let directory = tempfile::tempdir().unwrap();
        let launch = ShellLaunch {
            program: Some(executable.into()),
            cwd: Some(directory.path().to_string_lossy().into_owned()),
            env: std::collections::BTreeMap::from([(
                "HOME".into(),
                directory.path().to_string_lossy().into_owned(),
            )]),
            ..Default::default()
        };
        let session = LocalTransport(launch.clone()).open(request(launch));
        let rx = events(&session);
        let mut out = Vec::new();
        while !out.windows(6).any(|w| w == b"133;A\x07") {
            match next(&rx) {
                Event::Output(bytes) => out.extend(bytes),
                Event::Closed(e) => {
                    panic!("{executable}: {e:?}: {}", String::from_utf8_lossy(&out))
                }
                _ => {}
            }
        }
        assert!(
            String::from_utf8_lossy(&out).contains(&format!(
                "file://localhost{}\x07",
                directory.path().display()
            )),
            "{executable} must report the directory exactly: {}",
            String::from_utf8_lossy(&out)
        );
        session.input(b"printf 'integration-zf-ok\\n'\r".to_vec());
        out.clear();
        while !out.windows(6).any(|w| w == b"133;C\x07") {
            if let Event::Output(bytes) = next(&rx) {
                out.extend(bytes);
            }
        }
        session.close();
        loop {
            if matches!(next(&rx), Event::Closed(_)) {
                break;
            }
        }
    }
}
#[cfg(unix)]
#[test]
fn close_interrupts_full_input_and_kills_shell_process_group() {
    use std::time::{Duration, Instant};
    let launch = ShellLaunch {
        program: Some("/bin/sh".into()),
        args: vec!["-c".into(), "stty -echo -icanon; sleep 30 & worker=$!; printf 'ready=%s child=%s\\n' \"$$\" \"$worker\"; wait".into()],
        integration: false, ..Default::default()
    };
    let session = LocalTransport(launch.clone()).open(request(launch));
    let rx = events(&session);
    let mut bytes = Vec::new();
    while !bytes.contains(&b'\n') {
        if let Event::Output(chunk) = next(&rx) {
            bytes.extend(chunk);
        }
    }
    let output = String::from_utf8_lossy(&bytes);
    let mut fields = output.split_whitespace();
    let parent: i32 = fields
        .next()
        .unwrap()
        .strip_prefix("ready=")
        .unwrap()
        .parse()
        .unwrap();
    let descendant: i32 = fields
        .next()
        .unwrap()
        .strip_prefix("child=")
        .unwrap()
        .parse()
        .unwrap();
    let mut rejected = false;
    for _ in 0..128 {
        rejected |= !session.input(vec![b'x'; 64 * 1024]);
    }
    assert!(rejected, "input queue must be bounded");
    thread::sleep(Duration::from_millis(100));
    let deadline = Instant::now() + Duration::from_secs(2);
    session.close();
    assert!(!session.input(b"closed".to_vec()));
    loop {
        let event = rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("close was blocked behind PTY write");
        if let Event::Closed(reason) = event {
            assert_eq!(reason, CloseReason::ClosedByUser);
            break;
        }
    }
    assert_eq!(
        nix::sys::signal::kill(nix::unistd::Pid::from_raw(parent), None),
        Err(nix::errno::Errno::ESRCH)
    );
    // The direct child is reaped by this adapter. A killed grandchild is
    // adopted/reaped by init; Linux containers can leave an init-owned
    // zombie or a dead (X) task briefly, but no descendant may remain executing.
    // Close sends SIGKILL to the whole group; on a loaded machine the grandchild
    // may not be scheduled to die yet, so it gets a bounded moment to do so.
    let executing = || -> Option<String> {
        nix::sys::signal::kill(nix::unistd::Pid::from_raw(descendant), None).ok()?;
        #[cfg(target_os = "linux")]
        {
            let stat =
                std::fs::read_to_string(format!("/proc/{descendant}/stat")).unwrap_or_default();
            let ended = stat.is_empty()
                || stat.rsplit_once(") ").is_some_and(|(_, fields)| {
                    matches!(fields.split_ascii_whitespace().next(), Some("Z" | "X"))
                });
            (!ended).then_some(stat)
        }
        #[cfg(not(target_os = "linux"))]
        Some(String::new())
    };
    let settle = Instant::now() + Duration::from_secs(2);
    let mut running = executing();
    while running.is_some() && Instant::now() < settle {
        thread::sleep(Duration::from_millis(10));
        running = executing();
    }
    if let Some(stat) = running {
        panic!("descendant still running: {stat}");
    }
}

#[cfg(unix)]
#[test]
fn close_interrupts_output_backpressure_before_listener_drains_events() {
    use std::time::{Duration, Instant};
    let launch = ShellLaunch {
        program: Some("/bin/sh".into()),
        args: vec!["-c".into(), "exec yes".into()],
        integration: false,
        ..Default::default()
    };
    let session = LocalTransport(launch.clone()).open(request(launch));
    thread::sleep(Duration::from_millis(150));
    let deadline = Instant::now() + Duration::from_secs(2);
    session.close();
    let rx = events(&session);
    loop {
        let event = rx
            .recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("close was blocked behind output backpressure");
        if let Event::Closed(reason) = event {
            assert_eq!(reason, CloseReason::ClosedByUser);
            break;
        }
    }
}
#[cfg(target_os = "linux")]
#[test]
#[expect(clippy::too_many_lines, reason = "predates the limit")]
fn close_kills_current_foreground_job_even_when_it_ignores_hangup() {
    use std::time::{Duration, Instant};
    let launch = ShellLaunch {
        program: Some("/bin/bash".into()),
        args: vec![
            "--noprofile".into(),
            "--norc".into(),
            "-ic".into(),
            "trap '' HUP; sleep 30 & job=$!; echo review-shell=$$ review-child=$job; fg".into(),
        ],
        integration: false,
        ..Default::default()
    };
    let session = LocalTransport(launch.clone()).open(request(launch));
    let rx = events(&session);
    let mut output = Vec::new();
    let (parent, foreground) = loop {
        if let Event::Output(bytes) = next(&rx) {
            output.extend(bytes);
        }
        let text = String::from_utf8_lossy(&output);
        if let Some(line) = text
            .lines()
            .find(|line| line.starts_with("review-shell=") && line.contains("review-child="))
        {
            if !output.ends_with(b"\n") {
                continue;
            }
            let mut fields = line.split_whitespace();
            let parent = fields
                .next()
                .unwrap()
                .strip_prefix("review-shell=")
                .unwrap()
                .parse::<i32>()
                .unwrap();
            let foreground = fields
                .next()
                .unwrap()
                .strip_prefix("review-child=")
                .unwrap()
                .parse::<i32>()
                .unwrap();
            break (parent, foreground);
        }
    };
    // Wait for Bash's real tcsetpgrp, rather than assuming that the ready
    // line and the foreground handoff happen in one scheduler turn.
    let ready_deadline = Instant::now() + Duration::from_secs(2);
    loop {
        let stat = std::fs::read_to_string(format!("/proc/{parent}/stat")).unwrap();
        let current = stat
            .rsplit_once(") ")
            .unwrap()
            .1
            .split_whitespace()
            .nth(5)
            .unwrap()
            .parse::<i32>()
            .unwrap();
        if current == foreground {
            break;
        }
        if Instant::now() >= ready_deadline {
            let _ = nix::sys::signal::killpg(
                nix::unistd::Pid::from_raw(foreground),
                nix::sys::signal::Signal::SIGKILL,
            );
            session.close();
            panic!("Bash never gave its job the terminal: {stat}");
        }
        thread::sleep(Duration::from_millis(5));
    }
    let deadline = Instant::now() + Duration::from_secs(2);
    session.close();
    loop {
        let event = rx.recv_timeout(deadline.saturating_duration_since(Instant::now()));
        if event.is_err() {
            // Rescue a failing implementation so it cannot retain the PTY
            // and an extra sleep process for the rest of the test suite.
            let _ = nix::sys::signal::killpg(
                nix::unistd::Pid::from_raw(foreground),
                nix::sys::signal::Signal::SIGKILL,
            );
            let _ = rx.recv_timeout(Duration::from_secs(1));
            panic!("Close left the foreground job alive holding the PTY");
        }
        if let Event::Closed(reason) = event.unwrap() {
            assert_eq!(reason, CloseReason::ClosedByUser);
            break;
        }
    }
    assert_eq!(
        nix::sys::signal::kill(nix::unistd::Pid::from_raw(parent), None),
        Err(nix::errno::Errno::ESRCH)
    );
    loop {
        let stat = std::fs::read_to_string(format!("/proc/{foreground}/stat")).unwrap_or_default();
        if stat.is_empty()
            || stat
                .rsplit_once(") ")
                .is_some_and(|(_, fields)| fields.starts_with('Z'))
        {
            break;
        }
        if Instant::now() >= deadline {
            let _ = nix::sys::signal::killpg(
                nix::unistd::Pid::from_raw(foreground),
                nix::sys::signal::Signal::SIGKILL,
            );
            panic!("foreground job still executing after close: {stat}");
        }
        thread::sleep(Duration::from_millis(5));
    }
}
#[cfg(target_os = "linux")]
#[test]
fn background_hangup_ignoring_job_cannot_block_close() {
    use std::time::{Duration, Instant};
    let launch = ShellLaunch {
        program: Some("/bin/bash".into()),
        args: vec![
            "--noprofile".into(),
            "--norc".into(),
            "-ic".into(),
            "trap '' HUP; sleep 30 & job=$!; echo bg-shell=$$ bg-child=$job; wait".into(),
        ],
        integration: false,
        ..Default::default()
    };
    let session = LocalTransport(launch.clone()).open(request(launch));
    let rx = events(&session);
    let mut out = Vec::new();
    let (parent, job) = loop {
        if let Event::Output(bytes) = next(&rx) {
            out.extend(bytes);
        }
        let text = String::from_utf8_lossy(&out);
        if !out.ends_with(b"\n") {
            continue;
        }
        if let Some(line) = text.lines().find(|line| line.starts_with("bg-shell=")) {
            let mut fields = line.split_whitespace();
            break (
                fields
                    .next()
                    .unwrap()
                    .strip_prefix("bg-shell=")
                    .unwrap()
                    .parse::<i32>()
                    .unwrap(),
                fields
                    .next()
                    .unwrap()
                    .strip_prefix("bg-child=")
                    .unwrap()
                    .parse::<i32>()
                    .unwrap(),
            );
        }
    };
    let deadline = Instant::now() + Duration::from_secs(2);
    session.close();
    let closed = loop {
        match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
            Ok(Event::Closed(reason)) => break Some(reason),
            Ok(_) => {}
            Err(_) => break None,
        }
    };
    // This intentionally detached job belongs to the test. The adapter
    // must close independently of its slave FD; it does not enumerate and
    // kill arbitrary detached/user daemon processes.
    let _ = nix::sys::signal::killpg(
        nix::unistd::Pid::from_raw(job),
        nix::sys::signal::Signal::SIGKILL,
    );
    assert_eq!(
        closed,
        Some(CloseReason::ClosedByUser),
        "background slave FD blocked close"
    );
    assert_eq!(
        nix::sys::signal::kill(nix::unistd::Pid::from_raw(parent), None),
        Err(nix::errno::Errno::ESRCH)
    );
}

#[cfg(unix)]
#[test]
fn large_input_survives_nonblocking_backpressure_without_partial_writes() {
    measure_pty_input(500_000, "sleep 0.2;");
}

#[test]
#[ignore = "native PTY performance fixture; run alone in both builds"]
fn measure_large_input_delivery_to_a_native_pty() {
    for _ in 0..9 {
        let elapsed = measure_pty_input(1024 * 1024, "");
        writeln!(
            std::io::stdout().lock(),
            "1 MiB input delivery: {:.3} ms",
            elapsed.as_secs_f64() * 1_000.0
        )
        .unwrap();
    }
}

fn measure_pty_input(count: usize, delay: &str) -> std::time::Duration {
    let command =
        format!("stty raw -echo; printf ready-input; {delay} head -c {count} | tr -cd x | wc -c");
    let launch = ShellLaunch {
        program: Some("/bin/sh".into()),
        args: vec!["-c".into(), command],
        integration: false,
        ..Default::default()
    };
    let session = LocalTransport(launch.clone()).open(request(launch));
    let rx = events(&session);
    let mut out = Vec::new();
    while !String::from_utf8_lossy(&out).contains("ready-input") {
        if let Event::Output(bytes) = next(&rx) {
            out.extend(bytes);
        }
    }
    let input = vec![b'x'; count];
    let start = std::time::Instant::now();
    assert!(session.input(input));
    out.clear();
    let received = loop {
        if let Event::Output(bytes) = next(&rx) {
            out.extend(bytes);
            if out.ends_with(b"\n") {
                break start.elapsed();
            }
        }
    };
    loop {
        if let Event::Closed(reason) = next(&rx) {
            assert_eq!(reason, CloseReason::Exited(Some(0)));
            break;
        }
    }
    assert_eq!(String::from_utf8_lossy(&out).trim(), count.to_string());
    received
}

#[cfg(target_os = "linux")]
#[test]
fn dropping_the_last_session_owner_reaps_shell_without_event_consumer() {
    use std::time::{Duration, Instant};
    let launch = ShellLaunch {
        program: Some("/bin/sh".into()),
        args: vec!["-c".into(), "echo drop-owner=$$; exec sleep 30".into()],
        integration: false,
        ..Default::default()
    };
    let session = LocalTransport(launch.clone()).open(request(launch));
    let (send, receive) = std::sync::mpsc::channel();
    thread::spawn(move || {
        let mut out = Vec::new();
        loop {
            match block_on(session.next_event()) {
                Some(Event::Output(bytes)) => out.extend(bytes),
                Some(Event::Closed(reason)) => panic!("shell exited before ready: {reason:?}"),
                _ => {}
            }
            if !out.ends_with(b"\n") {
                continue;
            }
            let text = String::from_utf8_lossy(&out);
            if let Some(line) = text.lines().find(|line| line.starts_with("drop-owner=")) {
                let pid = line
                    .strip_prefix("drop-owner=")
                    .unwrap()
                    .trim()
                    .parse::<i32>()
                    .unwrap();
                send.send(pid).unwrap();
                drop(session);
                break;
            }
        }
    });
    let pid = receive.recv_timeout(Duration::from_secs(2)).unwrap();
    let deadline = Instant::now() + Duration::from_secs(2);
    while nix::sys::signal::kill(nix::unistd::Pid::from_raw(pid), None).is_ok() {
        if Instant::now() >= deadline {
            let _ = nix::sys::signal::killpg(
                nix::unistd::Pid::from_raw(pid),
                nix::sys::signal::Signal::SIGKILL,
            );
            panic!("dropping the last owner left the shell unreaped");
        }
        thread::sleep(Duration::from_millis(5));
    }
}

#[test]
fn a_revoked_source_never_starts_a_new_local_pty_or_exec() {
    use nocterm_session::{
        ConnectionOpenOptions, ConnectionSourceError, testing::ScriptedConnectionSource,
    };
    let source = ScriptedConnectionSource::default();
    source.revoke();
    let launch = ShellLaunch {
        program: Some("/bin/sh".into()),
        ..Default::default()
    };
    let session = LocalTransport(launch.clone())
        .open_with(request(launch), ConnectionOpenOptions::new(source.source()));
    assert!(matches!(
        block_on(session.next_event()),
        Some(Event::Closed(CloseReason::Failed(SessionError::Source(
            ConnectionSourceError::Revoked
        ))))
    ));
}
#[test]
fn a_retained_local_executor_cannot_start_after_its_account_is_revoked() {
    use nocterm_session::{
        ConnectionOpenOptions, ExecError, ExecRequest, testing::ScriptedConnectionSource,
    };
    let source = ScriptedConnectionSource::default();
    let launch = ShellLaunch {
        program: Some("/bin/sh".into()),
        integration: false,
        ..Default::default()
    };
    let session = LocalTransport(launch.clone())
        .open_with(request(launch), ConnectionOpenOptions::new(source.source()));
    let executor = session.exec().unwrap();
    let pending = executor.exec(ExecRequest::new("/bin/echo").arg("never"));
    source.revoke();
    assert!(matches!(block_on(pending), Err(ExecError::Source(_))));
    assert!(session.exec().is_none());
    session.close();
}
