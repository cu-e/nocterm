#![cfg(windows)]

use std::{env, os::windows::process::CommandExt as _, process::Command};

use futures::executor::block_on;
use nocterm_local::LocalExec;
use nocterm_session::{ExecRequest, HostExec as _};

#[test]
fn background_command_runs_without_a_console_window() {
    const DETACHED_PROCESS: u32 = 0x0000_0008;
    const DETACHED_PROBE: &str = "NOCTERM_TEST_DETACHED_CONSOLE_PROBE";
    if env::var_os(DETACHED_PROBE).is_none() {
        // Match the GUI release. A test runner's inherited console can hide the bug.
        let probe = Command::new(env::current_exe().unwrap())
            .args([
                "--exact",
                "background_command_runs_without_a_console_window",
            ])
            .env(DETACHED_PROBE, "1")
            .creation_flags(DETACHED_PROCESS)
            .output()
            .unwrap();
        assert!(
            probe.status.success(),
            "{}\n{}",
            String::from_utf8_lossy(&probe.stdout),
            String::from_utf8_lossy(&probe.stderr)
        );
        return;
    }

    let script = r#"
        $ErrorActionPreference = 'Stop'
        Add-Type -Namespace NoctermTest -Name ConsoleProbe -MemberDefinition '
            [DllImport("kernel32.dll")]
            public static extern IntPtr GetConsoleWindow();
        '
        [Console]::WriteLine([NoctermTest.ConsoleProbe]::GetConsoleWindow().ToInt64())
    "#;
    let request = ExecRequest::new("powershell.exe").args([
        "-NoLogo",
        "-NoProfile",
        "-NonInteractive",
        "-Command",
        script,
    ]);

    block_on(async {
        let output = LocalExec::default().exec(request).await.unwrap();
        let result = output.collect_bounded(1024).await.unwrap();
        assert!(result.exit.success(), "{}", result.exit.error());
        assert_eq!(String::from_utf8(result.stdout).unwrap().trim(), "0");
    });
}
