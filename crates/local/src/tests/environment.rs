//! Terminal defaults, explicit session overrides and isolated commands.
use super::*;

#[test]
fn interactive_color_defaults_distinguish_headless_and_interactive_launchers() {
    use std::ffi::OsStr;
    for (term, no_color) in [("dumb", None), ("xterm-256color", Some(OsStr::new("1")))] {
        let mut command = CommandBuilder::new("/bin/sh");
        command.env("TERM", term);
        command.env("NO_COLOR", "1");
        command.env("COLORTERM", "");
        advertise_terminal(&mut command);
        assert_eq!(command.get_env("COLORTERM"), Some(OsStr::new("truecolor")));
        assert_eq!(command.get_env("NO_COLOR"), no_color);
    }
}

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

#[test]
fn launch_cwd_environment_and_resize_use_real_pty() {
    let directory = tempfile::tempdir().unwrap();
    let cwd = directory.path().join("space ' directory");
    std::fs::create_dir(&cwd).unwrap();
    let launch = ShellLaunch {
        program: Some("/bin/sh".into()),
        args: vec![
            "-c".into(),
            "pwd; printf '%s %s %s %s' \"$TERM_PROGRAM\" \"$COLORTERM\" \"$NO_COLOR\" \"$NOCTERM_PTY_TEST\"; stty size".into(),
        ],
        cwd: Some(cwd.to_string_lossy().into_owned()),
        env: [
            ("NOCTERM_PTY_TEST".into(), "env-ok ".into()),
            ("TERM_PROGRAM".into(), "custom".into()),
            ("COLORTERM".into(), "other".into()),
            ("NO_COLOR".into(), "1".into()),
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
    assert!(output.contains("custom other 1 env-ok 31 97"), "{output}");
}
