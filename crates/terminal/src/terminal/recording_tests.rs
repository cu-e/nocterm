use super::*;
use gpui_kit::{AppContext as _, TestAppContext};
use nocterm_session::testing::Gate;
use nocterm_session::{Auth, Command, Reply, SecretRequest, Target};
#[gpui_kit::test]
fn oversized_bracketed_paste_is_rejected_without_a_partial_protocol_sequence(
    cx: &mut TestAppContext,
) {
    use futures::FutureExt as _;
    let (session, driver) = nocterm_session::channel(None);
    let terminal = cx.update(|cx| {
        gpui_kit::init(cx);
        let ui = nocterm_ui::init(
            nocterm_ui::DesignTokens::builtin(),
            (SettingsConfig::in_memory(Default::default())).install(cx),
            cx,
        );
        let transport = Arc::new(nocterm_session::testing::ScriptedTransport::default());
        transport.enqueue_session(session);
        let installed = crate::install(
            crate::Deps::new(
                transport,
                crate::LocalSessions::disabled("/bin/bash".into()),
            ),
            &ui,
            cx,
        );
        cx.new(|cx| {
            let mut terminal = Terminal::new(
                installed.clone(),
                SessionSpec {
                    profile: None,
                    options: Default::default(),
                    title: "test".into(),
                    target: Target::new("me", "host", 22),
                    auth: Auth::Password,
                    launch: None,
                    credential: None,
                    jumps: Vec::new(),
                },
                cx,
            );
            terminal.handle_event(Event::Connected, cx);
            terminal
        })
    });
    let paste = format!("\x1b[200~{}\x1b[201~", "x".repeat(4 * 1024 * 1024));
    cx.update(|cx| {
        terminal.update(cx, |terminal, cx| {
            terminal.send_text(&paste, cx);
            assert!(terminal.text_error().unwrap().contains("4 MiB"));
        });
    });
    assert!(driver.next_command().now_or_never().is_none());
    cx.update(|cx| {
        terminal.update(cx, |terminal, cx| {
            terminal.send_text("\x1b[200~small\x1b[201~", cx);
            assert!(terminal.text_error().is_none());
        })
    });
    assert_eq!(
        futures::executor::block_on(driver.next_command()),
        Some(Command::Input(b"\x1b[200~small\x1b[201~".to_vec()))
    );
}
fn setup_recording_test(
    directory: &std::path::Path,
    create_gate: Gate,
    cx: &mut gpui_kit::TestAppContext,
) -> (
    gpui_kit::Entity<Terminal>,
    nocterm_session::Session,
    nocterm_session::SessionDriver,
    std::sync::Arc<nocterm_session::testing::recording::ScriptedOutputLog>,
) {
    let (session, driver) = nocterm_session::channel(None);
    let (terminal, log) = cx.update(|cx| {
        gpui_kit::init(cx);
        let mut settings = nocterm_settings::SettingsDocument::default();
        settings.update::<nocterm_session::LoggingOptions>(|section| section.auto_start = true);
        let ui = nocterm_ui::init(
            nocterm_ui::DesignTokens::builtin(),
            (SettingsConfig::in_memory(settings)).install(cx),
            cx,
        );
        let transport = Arc::new(nocterm_session::testing::ScriptedTransport::default());
        transport.enqueue_session(session.clone());
        let log_factory = std::sync::Arc::new(
            nocterm_session::testing::recording::ScriptedOutputLogFactory::default(),
        );
        let log = std::sync::Arc::new(nocterm_session::testing::recording::ScriptedOutputLog::new(
            directory.join("session.log"),
        ));
        log_factory.enqueue(
            create_gate,
            Ok(log.clone() as std::sync::Arc<dyn nocterm_session::recording::OutputLog>),
        );
        log.enqueue_append(
            nocterm_session::testing::Gate::open(),
            nocterm_session::recording::AppendOutcome::new(
                nocterm_session::recording::PhysicalPrefix::new(1, 23, 0, false, false),
                None,
            ),
        );
        log.enqueue_seal(
            nocterm_session::testing::Gate::open(),
            nocterm_session::recording::AppendOutcome::new(
                nocterm_session::recording::PhysicalPrefix::new(1, 23, 0, true, true),
                None,
            ),
        );
        let registry = std::sync::Arc::new(nocterm_store::RecordingRegistry::new(log_factory));
        let installed = crate::install(
            crate::Deps::new(
                transport,
                crate::LocalSessions::disabled("/bin/bash".into()),
            )
            .with_recording(registry),
            &ui,
            cx,
        );
        let terminal = cx.new(|cx| {
            Terminal::new(
                installed.clone(),
                SessionSpec {
                    profile: None,
                    options: Default::default(),
                    title: "test".into(),
                    target: Target::new("me", "host", 22),
                    auth: Auth::Password,
                    launch: None,
                    credential: None,
                    jumps: Vec::new(),
                },
                cx,
            )
        });
        (terminal, log)
    });
    (terminal, session, driver, log)
}

#[gpui_kit::test]
fn automatic_logs_exclude_authentication_and_input_and_drain_on_disconnect(
    cx: &mut TestAppContext,
) {
    let directory = tempfile::tempdir().unwrap();
    let (terminal, _session, driver, _log) =
        setup_recording_test(directory.path(), Gate::open(), cx);
    let (reply, answer) = Reply::channel();
    cx.update(|cx| {
        terminal.update(cx, |terminal, cx| {
            terminal.handle_event(
                Event::Prompt(Prompt::Secret {
                    request: SecretRequest::Password {
                        target: terminal.spec().target.clone(),
                        retry: false,
                    },
                    reply,
                    hop: None,
                }),
                cx,
            );
            assert!(
                terminal.recording_status().is_none(),
                "do not open logs during authentication"
            );
            terminal.answer_secret(Some(Secret::new("never-log-auth-password")), cx);
            terminal.handle_event(Event::Connected, cx);
            terminal.send_text("never-log-input", cx);
            terminal.handle_event(Event::Output("Привет output\n".as_bytes().to_vec()), cx);
        })
    });
    cx.run_until_parked();
    cx.update(|cx| {
        terminal.update(cx, |terminal, cx| {
            terminal.handle_event(Event::Closed(CloseReason::ClosedByUser), cx);
        });
    });
    cx.run_until_parked();
    assert_eq!(
        futures::executor::block_on(answer)
            .unwrap()
            .unwrap()
            .expose(),
        "never-log-auth-password"
    );
    assert_eq!(
        futures::executor::block_on(driver.next_command()),
        Some(Command::Input(b"never-log-input".to_vec()))
    );
    let status = cx.update(|cx| terminal.read(cx).recording_status());
    assert!(status.is_some());
    let status = status.unwrap();
    assert!(status.finished());
    assert!(status.error().is_none());
}

fn recorded(log: &nocterm_session::testing::recording::ScriptedOutputLog) -> Vec<u8> {
    log.requests()
        .iter()
        .flat_map(|block| block.bytes().to_vec())
        .collect()
}

#[gpui_kit::test]
fn recording_device_replies_preserves_bytes_without_repainting_the_grid(cx: &mut TestAppContext) {
    use futures::FutureExt as _;
    use std::{cell::Cell, rc::Rc};

    let directory = tempfile::tempdir().unwrap();
    let (terminal, _session, driver, log) =
        setup_recording_test(directory.path(), Gate::open(), cx);
    terminal.update(cx, |terminal, cx| {
        terminal.handle_event(Event::Connected, cx)
    });
    cx.run_until_parked();
    let outputs = Rc::new(Cell::new(0));
    let _subscription = cx.update(|cx| {
        let outputs = outputs.clone();
        cx.subscribe(&terminal, move |_, event, _| {
            if *event == TerminalEvent::Output {
                outputs.set(outputs.get() + 1);
            }
        })
    });

    let queries = b"\x1b[6n\x1b[6n\x1b[6n\x1b[6n\x1b[6n\x1b[m";
    terminal.update(cx, |terminal, cx| {
        terminal.handle_event(Event::Output(queries.to_vec()), cx);
    });
    cx.run_until_parked();
    for _ in 0..5 {
        assert_eq!(
            driver.next_command().now_or_never(),
            Some(Some(Command::Input(b"\x1b[1;1R".to_vec())))
        );
    }
    assert_eq!(recorded(&log), queries);
    assert_eq!(
        terminal.read_with(cx, |terminal, _| terminal
            .recording_status()
            .unwrap()
            .bytes()),
        23
    );
    assert_eq!(outputs.get(), 0);
}

#[gpui_kit::test]
fn recording_publishes_its_path_and_error_while_the_screen_is_idle(cx: &mut TestAppContext) {
    use nocterm_session::recording::{AppendOutcome, PhysicalPrefix, RecordingError};
    use std::{cell::RefCell, rc::Rc};

    let directory = tempfile::tempdir().unwrap();
    let create_gate = Gate::pending();
    let (terminal, _session, _driver, log) =
        setup_recording_test(directory.path(), create_gate.clone(), cx);
    let path = directory.path().join("session.log");
    let error = RecordingError::append(&path, 23, std::io::ErrorKind::StorageFull.into());
    log.enqueue_append(
        Gate::open(),
        AppendOutcome::new(
            PhysicalPrefix::new(1, 23, 0, false, false),
            Some(error.clone()),
        ),
    );
    let events = Rc::new(RefCell::new(Vec::new()));
    let _subscription = cx.update(|cx| {
        let events = events.clone();
        cx.subscribe(&terminal, move |terminal, event, cx| {
            if *event == TerminalEvent::RecordingChanged {
                events
                    .borrow_mut()
                    .push(terminal.read(cx).recording_status().unwrap());
            }
        })
    });

    terminal.update(cx, |terminal, cx| {
        terminal.handle_event(Event::Connected, cx)
    });
    cx.run_until_parked();
    assert!(events.borrow().is_empty());
    create_gate.release();
    cx.run_until_parked();

    terminal.update(cx, |terminal, cx| {
        terminal.handle_event(Event::Output(vec![b' '; 23]), cx)
    });
    cx.run_until_parked();
    assert_eq!(
        events.borrow().len(),
        1,
        "byte progress leaves the metadata unchanged"
    );
    terminal.update(cx, |terminal, cx| {
        terminal.handle_event(Event::Output(b"\x1b[?1000h".to_vec()), cx);
    });
    cx.run_until_parked();
    let statuses = events.borrow();
    assert_eq!(statuses.len(), 2);
    assert_eq!(statuses[0].path(), Some(path.clone()));
    assert_eq!(statuses[0].error(), None);
    assert_eq!(statuses[1].path(), Some(path));
    assert_eq!(statuses[1].error(), Some(error.to_string().as_str()));
}

#[gpui_kit::test]
fn stopping_recording_retires_pending_file_notifications(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let gate = Gate::pending();
    let (terminal, _session, _driver, log) =
        setup_recording_test(directory.path(), gate.clone(), cx);
    let _subscription = cx.update(|cx| {
        cx.subscribe(&terminal, |_, event, _| {
            assert_ne!(*event, TerminalEvent::RecordingChanged);
        })
    });
    terminal.update(cx, |terminal, cx| {
        terminal.handle_event(Event::Connected, cx)
    });
    cx.run_until_parked();
    terminal.update(cx, Terminal::stop_recording);
    gate.release();
    cx.run_until_parked();
    assert_eq!(log.seal_count(), 1);
    assert!(!terminal.read_with(cx, |terminal, _| terminal.is_recording()));
}

#[gpui_kit::test]
fn restored_screens_are_not_recorded_as_program_output(cx: &mut TestAppContext) {
    let directory = tempfile::tempdir().unwrap();
    let (terminal, _session, _driver, log) =
        setup_recording_test(directory.path(), Gate::open(), cx);
    cx.update(|cx| {
        terminal.update(cx, |terminal, cx| {
            terminal.handle_event(Event::Connected, cx);
            terminal.handle_event(Event::Output(b"live\n".to_vec()), cx);
            terminal.handle_event(Event::Restore(b"picture\n".to_vec()), cx);
            terminal.handle_event(Event::Closed(CloseReason::ClosedByUser), cx);
        })
    });
    cx.run_until_parked();
    assert_eq!(recorded(&log), b"live\n".to_vec());
}

#[gpui_kit::test]
fn connected_again_after_a_reconnect_does_not_start_another_automatic_recording(
    cx: &mut TestAppContext,
) {
    let directory = tempfile::tempdir().unwrap();
    let (terminal, _session, _driver, _log) =
        setup_recording_test(directory.path(), Gate::open(), cx);
    cx.update(|cx| {
        terminal.update(cx, |terminal, cx| {
            terminal.handle_event(Event::Connected, cx);
            assert!(terminal.is_recording(), "the first connection records");
            terminal.stop_recording(cx);
            terminal.handle_event(
                Event::Connecting(ConnectStage::Connecting { hop: None }),
                cx,
            );
            terminal.handle_event(Event::Connected, cx);
            assert!(
                !terminal.is_recording(),
                "the same connection continuing is not a new start"
            );
        })
    });
}
