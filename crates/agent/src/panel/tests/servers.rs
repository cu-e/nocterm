//! Saved servers: opening them from the attach menu, and agents connecting
//! to attached servers in the background.
use super::*;
mod menu;
use nocterm_workspace::ConnectionDirectory as _;
use std::{
    cell::{Cell, RefCell},
    time::Duration,
};

pub(super) fn summary(id: &str, group: Option<&str>) -> nocterm_workspace::ConnectionSummary {
    nocterm_workspace::ConnectionSummary {
        id: id.to_owned().into(),
        name: id.to_owned().into(),
        group: group.map(|group| group.to_owned().into()),
        description: Default::default(),
        target: serde_json::from_value(
            serde_json::json!({"host":"example.test", "port":22, "user":"user"}),
        )
        .unwrap(),
        icon: None,
        flag: None,
    }
}

/// Opens sessions the way the connections feature does: by updating the
/// workspace it is handed.
struct OpeningDirectory {
    after_background_open: RefCell<Option<AfterBackgroundOpen>>,
    servers: Vec<nocterm_workspace::ConnectionSummary>,
    opened: Cell<usize>,
    background: RefCell<Vec<gpui_kit::EntityId>>,
    sign_in: Rc<SignIn>,
    /// Every session opened, in order.
    accesses: RefCell<Vec<Rc<Access>>>,
}
type AfterBackgroundOpen = Box<dyn FnOnce(&mut Window, &mut App)>;

impl OpeningDirectory {
    fn terminal(&self, id: &str, cx: &mut Context<Workspace>) -> Entity<FakeTerminal> {
        let access = Access::new(Some(id.to_owned().into()), self.sign_in.clone());
        self.accesses.borrow_mut().push(access.clone());
        cx.new(|cx| FakeTerminal::new(access, cx))
    }
}
impl nocterm_workspace::ConnectionDirectory for OpeningDirectory {
    fn connections(&self, _: &App) -> Vec<nocterm_workspace::ConnectionSummary> {
        self.servers.clone()
    }
    fn open(
        &self,
        id: &str,
        workspace: &gpui_kit::WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut App,
    ) -> bool {
        self.opened.set(self.opened.get() + 1);
        workspace
            .update(cx, |workspace, cx| {
                let item = self.terminal(id, cx);
                workspace.add_item(item, window, cx)
            })
            .is_ok()
    }
    fn open_background(
        &self,
        id: &str,
        workspace: &gpui_kit::WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<gpui_kit::EntityId> {
        let item = workspace
            .update(cx, |workspace, cx| {
                let item = self.terminal(id, cx);
                workspace.add_background_item(item, window, cx)
            })
            .ok()?;
        self.background.borrow_mut().push(item);
        let after_open = self.after_background_open.borrow_mut().take();
        if let Some(after_open) = after_open {
            after_open(window, cx);
        }
        Some(item)
    }
}

impl nocterm_workspace::ChatConnectionOpen for OpeningDirectory {
    fn open(
        &self,
        profile: &str,
        source: nocterm_workspace::ProjectSurfaceReceipt,
        workspace: &gpui_kit::WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut App,
    ) -> Result<gpui_kit::EntityId, nocterm_workspace::ChatConnectionOpenError> {
        let item = workspace
            .update(cx, |workspace, cx| {
                workspace.validate_context_source(source, window, cx)?;
                let item = self.terminal(profile, cx);
                workspace.add_context_background_from(source, item, window, cx)
            })
            .map_err(|_| nocterm_workspace_ports::ContextSelectionError::StaleWindow)??;
        self.background.borrow_mut().push(item);
        let after_open = self.after_background_open.borrow_mut().take();
        if let Some(after_open) = after_open {
            after_open(window, cx);
        }
        Ok(item)
    }
}

fn install(f: &Fixture, cx: &mut TestAppContext) -> Rc<OpeningDirectory> {
    let directory = Rc::new(OpeningDirectory {
        after_background_open: RefCell::default(),
        servers: vec![summary("web", Some("prod")), summary("db", Some("prod"))],
        opened: Cell::new(0),
        background: RefCell::new(Vec::new()),
        sign_in: Default::default(),
        accesses: Default::default(),
    });
    cx.update(|cx| {
        f.workspace.update(cx, |workspace, _| {
            workspace.set_connection_directory(directory.clone());
            workspace.set_chat_connection_opener(directory.clone());
        })
    });
    directory
}

#[gpui_kit::test]
fn open_in_the_attach_menu_opens_a_tab(cx: &mut TestAppContext) {
    let f = fixture(cx);
    let directory = install(&f, cx);
    new_chat(&f, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("agent-attach-context", cx);
        window.render_frame(cx);
        assert!(window.try_find("attach-local-terminal").is_some());
        assert!(window.try_find("Saved servers").is_some());
        // A server inside a folder is indented, yet its button stays in the menu.
        let menu = window.try_find("agent-picker").unwrap().bounds();
        let open = window.try_find("open-connection-web").unwrap().bounds();
        assert!(open.right() <= menu.right(), "{open:?} overflows {menu:?}");
        window.click("open-connection-web", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        assert_eq!(directory.opened.get(), 1);
        assert_eq!(f.workspace.read(cx).items(cx).count(), 2);
    });
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("agent-picker").is_none(), "the menu closes");
    })
    .unwrap();
}

#[gpui_kit::test]
fn agents_open_attached_offline_servers_in_the_background(cx: &mut TestAppContext) {
    let f = fixture(cx);
    let directory = install(&f, cx);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    let (server, context) = cx.update(|cx| {
        thread.update(cx, |thread, cx| {
            thread.attach(Attachment::Group("prod".into()), cx);
            let servers = thread.offline_servers(cx);
            assert_eq!(servers.len(), 2, "both servers in the folder are offline");
            let web = servers
                .iter()
                .find(|(_, summary)| summary.id.as_ref() == "web")
                .unwrap()
                .0
                .server_id
                .clone();
            (web, thread.context(cx))
        })
    });
    assert!(context.contains("offline_servers"), "{context}");
    assert!(context.contains(&server));
    let (respond, response) = oneshot::channel();
    cx.update(|cx| {
        thread.update(cx, |thread, _| {
            let registration = thread.registration().as_ref().unwrap().id;
            f.calls
                .try_send(BridgeCall {
                    arguments: None,
                    display_token: None,
                    registration_id: registration,
                    call: nocterm_ai::TerminalCall::OpenTerminal(nocterm_ai::OpenTerminal {
                        server_id: server.clone(),
                    }),
                    respond,
                })
                .unwrap();
        })
    });
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        if thread.read(cx).has_pending_approvals() {
            window.click(("tool-Allow for this server", 0usize), cx);
        }
    })
    .unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let answer = response.now_or_never().unwrap().unwrap().unwrap();
    let terminal = answer["terminal"]["id"].as_str().unwrap().to_owned();
    let background = directory.background.borrow()[0];
    cx.update(|cx| {
        let workspace = f.workspace.read(cx);
        assert!(workspace.is_background(background, cx));
        assert_eq!(workspace.items(cx).count(), 1, "no tab was opened");
        thread.update(cx, |thread, cx| {
            assert_eq!(thread.background_items(), vec![background]);
            assert!(thread.resolved(cx).iter().any(|(id, _, _)| *id == terminal));
            assert_eq!(thread.offline_servers(cx).len(), 1, "web is online now");
            // Detaching the folder ends the session the chat opened.
            thread.attach(Attachment::Group("prod".into()), cx);
        });
    });
    cx.run_until_parked();
    cx.update(|cx| assert!(!f.workspace.read(cx).is_background(background, cx)));
}

#[gpui_kit::test]
fn a_background_session_can_be_shown_in_a_tab(cx: &mut TestAppContext) {
    let f = fixture(cx);
    let directory = install(&f, cx);
    new_chat(&f, cx);
    let item = cx
        .update_window(f.handle, |_, window, cx| {
            let workspace = f.workspace.downgrade();
            directory.open_background("db", &workspace, window, cx)
        })
        .unwrap()
        .unwrap();
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("agent-attach-context", cx);
        window.render_frame(cx);
        window.click(format!("show-background-{item:?}"), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update(|cx| {
        let workspace = f.workspace.read(cx);
        assert!(!workspace.is_background(item, cx));
        assert!(workspace.items(cx).any(|open| open.item_id() == item));
    });
}

#[gpui_kit::test]
fn a_locked_vault_is_unlocked_from_the_chat_even_after_a_long_wait(cx: &mut TestAppContext) {
    let f = fixture(cx);
    let directory = install(&f, cx);
    directory.sign_in.vault_locked().set(true);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    let server = cx.update(|cx| {
        thread.update(cx, |thread, cx| {
            thread.attach(Attachment::Group("prod".into()), cx);
            thread.offline_servers(cx)[0].0.server_id.clone()
        })
    });
    let mut response = queue_server_open(&f, &thread, &server, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        if thread.read(cx).has_pending_approvals() {
            window.click(("tool-Allow for this server", 0usize), cx);
        }
    })
    .unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(response.try_recv().unwrap().is_none(), "still signing in");
    cx.executor().advance_clock(Duration::from_secs(240));
    cx.run_until_parked();
    assert!(
        response.try_recv().unwrap().is_none(),
        "the original vault wait survives"
    );
    let unlocks = Rc::new(Cell::new(0));
    let counter = unlocks.clone();
    cx.update_window(f.handle, |_, window, cx| {
        assert_eq!(thread.read(cx).sign_in_waits().len(), 1);
        assert!(thread.read(cx).sign_in_waits()[0].vault());
        assert_eq!(
            f.workspace.read(cx).items(cx).count(),
            1,
            "no tab was opened"
        );
        window.render_frame(cx);
        assert!(window.try_find("agent-approvals").is_some());

        cx.on_action(move |_: &nocterm_workspace::UnlockVault, _| counter.set(counter.get() + 1));
        window.click(("vault-unlock", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    assert_eq!(
        unlocks.get(),
        1,
        "the button asks to open the unlock dialog"
    );
    // Unlocking answers the session's prompt with the saved secret.
    directory.sign_in.vault_locked().set(false);
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        if thread.read(cx).has_pending_approvals() {
            window.click(("tool-Allow for this server", 0usize), cx);
        }
    })
    .unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let answer = response.try_recv().unwrap().unwrap().unwrap();
    assert!(answer["terminal"]["id"].is_string());
    cx.update(|cx| {
        assert!(thread.read(cx).sign_in_waits().is_empty());
        assert_eq!(f.workspace.read(cx).items(cx).count(), 1, "still no tab");
    });
}

#[gpui_kit::test]
fn a_delayed_password_answer_gets_a_fresh_connection_deadline(cx: &mut TestAppContext) {
    let f = fixture(cx);
    let directory = install(&f, cx);
    directory.sign_in.asks().set(true);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    let server = cx.update(|cx| {
        thread.update(cx, |thread, cx| {
            thread.attach(Attachment::Group("prod".into()), cx);
            thread.offline_servers(cx)[0].0.server_id.clone()
        })
    });
    let mut response = queue_server_open(&f, &thread, &server, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        if thread.read(cx).has_pending_approvals() {
            window.click(("tool-Allow for this server", 0usize), cx);
        }
    })
    .unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(response.try_recv().unwrap().is_none(), "still signing in");
    cx.executor().advance_clock(Duration::from_secs(240));
    cx.run_until_parked();
    assert!(
        response.try_recv().unwrap().is_none(),
        "the password prompt is still pending"
    );
    let access = directory.accesses.borrow()[0].clone();
    access.link().connecting().set(true);
    cx.update_window(f.handle, |_, window, cx| {
        assert!(!thread.read(cx).sign_in_waits()[0].vault());
        assert_eq!(
            f.workspace.read(cx).items(cx).count(),
            1,
            "no tab was opened"
        );
        window.render_frame(cx);
        assert!(window.try_find(("vault-unlock", 0usize)).is_none());
        window.click(("sign-in-input", 0usize), cx);
        window.input("hunter2", cx);
        window.click(("sign-in-submit", 0usize), cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        if thread.read(cx).has_pending_approvals() {
            window.click(("tool-Allow for this server", 0usize), cx);
        }
    })
    .unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(
        response.try_recv().unwrap().is_none(),
        "still connecting after the answer"
    );
    cx.executor().advance_clock(Duration::from_secs(50));
    cx.run_until_parked();
    assert!(
        response.try_recv().unwrap().is_none(),
        "the answer started a fresh network budget"
    );
    access.link().connecting().set(false);
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert_eq!(*directory.sign_in.answers().borrow(), ["hunter2"]);
    let answer = response.try_recv().unwrap().unwrap().unwrap();
    assert!(answer["terminal"]["id"].is_string());
    cx.update(|cx| {
        assert!(thread.read(cx).sign_in_waits().is_empty());
        assert_eq!(f.workspace.read(cx).items(cx).count(), 1, "still no tab");
    });
}

#[gpui_kit::test]
fn a_stalled_connection_after_sign_in_still_times_out(cx: &mut TestAppContext) {
    let f = fixture(cx);
    let directory = install(&f, cx);
    directory.sign_in.asks().set(true);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    let server = cx.update(|cx| {
        thread.update(cx, |thread, cx| {
            thread.attach(Attachment::Group("prod".into()), cx);
            thread.offline_servers(cx)[0].0.server_id.clone()
        })
    });
    let mut response = queue_server_open(&f, &thread, &server, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(("tool-Allow for this server", 0usize), cx);
    })
    .unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let access = directory.accesses.borrow()[0].clone();
    access.link().connecting().set(true);
    directory.sign_in.asks().set(false);
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    assert!(response.try_recv().unwrap().is_none());
    cx.executor().advance_clock(Duration::from_secs(61));
    cx.run_until_parked();
    let error = response.try_recv().unwrap().unwrap().unwrap_err();
    assert!(
        error
            .message()
            .contains("Connecting to the server timed out.")
    );
    let item = directory.background.borrow()[0];
    cx.update(|cx| {
        assert!(!f.workspace.read(cx).is_background(item, cx));
        assert!(thread.read(cx).sign_in_waits().is_empty());
    });
}

#[gpui_kit::test]
fn stopping_the_chat_cancels_the_sign_in_wait(cx: &mut TestAppContext) {
    let f = fixture(cx);
    let directory = show_hidden_sign_in(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    cx.update(|cx| thread.update(cx, |thread, cx| thread.stop(cx)));
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    let item = directory.background.borrow()[0];
    cx.update(|cx| {
        assert!(!f.workspace.read(cx).is_background(item, cx));
        assert!(thread.read(cx).sign_in_waits().is_empty());
    });
}

#[gpui_kit::test]
fn rows_attached_through_a_folder_do_not_toggle_on_their_own(cx: &mut TestAppContext) {
    let f = fixture(cx);
    install(&f, cx);
    // The chat's terminal is a session of `web`, filed under `prod`.
    *f.access.profile().borrow_mut() = Some("web".into());
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    let attachments = |cx: &mut gpui_kit::App| thread.read(cx).composer().attachments().to_vec();
    cx.update(|cx| {
        thread.update(cx, |thread, cx| {
            thread.attach(Attachment::Terminal(f.terminal), cx);
            assert!(thread.composer().attachments().is_empty());
        })
    });
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click("agent-attach-context", cx);
        window.render_frame(cx);
        window.click("attach-group-prod", cx);
        window.render_frame(cx);
        let prod = vec![Attachment::Group("prod".into())];
        assert_eq!(attachments(cx), prod);
        // Its servers and their sessions show as attached, and a click
        // cannot leave a duplicate behind once the folder is detached.
        for row in ["attach-connection-db", "attach-connection-web"] {
            window.click(row.to_owned(), cx);
            window.render_frame(cx);
            assert_eq!(attachments(cx), prod, "{row}");
        }
        window.click("attach-group-prod", cx);
        window.render_frame(cx);
        assert!(attachments(cx).is_empty());
        window.click("attach-connection-db", cx);
        window.render_frame(cx);
        assert_eq!(attachments(cx), [Attachment::Connection("db".into())]);
    })
    .unwrap();
    cx.update(|cx| {
        thread.update(cx, |thread, cx| {
            assert!(thread.resolved(cx).is_empty(), "web is no longer attached");
            let servers = thread.offline_servers(cx);
            assert_eq!(servers.len(), 1);
            assert_eq!(servers[0].1.id.as_ref(), "db");
        })
    });
}

#[gpui_kit::test]
fn a_folder_without_servers_says_so(cx: &mut TestAppContext) {
    let f = fixture(cx);
    install(&f, cx);
    new_chat(&f, cx);
    cx.update(|cx| {
        let thread = f.panel.read(cx).current().unwrap();
        let labels =
            super::super::attachments::AttachmentLabels::new(thread.read(cx).workspace_seat(), cx);
        assert_eq!(
            labels.label(&Attachment::Group("prod".into())),
            "Group prod"
        );
        // Renamed away, or emptied: the chat keeps the folder, the agent gets nothing.
        assert_eq!(
            labels.label(&Attachment::Group("homelab".into())),
            "Group homelab · no servers"
        );
        assert_eq!(
            labels.label(&Attachment::Connection("deleted".into())),
            "Unavailable connection"
        );
    });
}

fn queue_server_open(
    f: &Fixture,
    thread: &Entity<crate::thread::AgentThread>,
    server: &str,
    cx: &mut TestAppContext,
) -> oneshot::Receiver<Result<serde_json::Value, nocterm_ai::ToolFailure>> {
    let (respond, response) = oneshot::channel();
    cx.update(|cx| {
        thread.update(cx, |thread, _| {
            let registration = thread.registration().as_ref().unwrap().id;
            f.calls
                .try_send(BridgeCall {
                    arguments: None,
                    display_token: None,
                    registration_id: registration,
                    call: nocterm_ai::TerminalCall::OpenTerminal(nocterm_ai::OpenTerminal {
                        server_id: server.to_owned(),
                    }),
                    respond,
                })
                .unwrap();
        })
    });
    cx.run_until_parked();
    response
}

fn open_server(
    f: &Fixture,
    thread: &Entity<crate::thread::AgentThread>,
    server: &str,
    cx: &mut TestAppContext,
) -> serde_json::Value {
    let mut response = queue_server_open(f, thread, server, cx);
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        if thread.read(cx).has_pending_approvals() {
            window.click(("tool-Allow for this server", 0usize), cx);
        }
    })
    .unwrap();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    response.try_recv().unwrap().expect("answered").unwrap()
}

#[gpui_kit::test]
fn a_dropped_background_session_is_reconnected_rather_than_replaced(cx: &mut TestAppContext) {
    let f = fixture(cx);
    let directory = install(&f, cx);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    let server = cx.update(|cx| {
        thread.update(cx, |thread, cx| {
            thread.attach(Attachment::Connection("web".into()), cx);
            thread.offline_servers(cx)[0].0.server_id.clone()
        })
    });
    let first = open_server(&f, &thread, &server, cx);
    let access = directory.accesses.borrow()[0].clone();
    access.link().remote().set(true);
    access.link().closed().set(true);
    cx.update(|cx| {
        thread.update(cx, |thread, cx| {
            assert_eq!(
                thread.offline_servers(cx).len(),
                1,
                "the dropped server is offline"
            )
        })
    });

    let again = open_server(&f, &thread, &server, cx);
    assert_eq!(again["terminal"]["id"], first["terminal"]["id"]);
    assert_eq!(access.link().reconnects().get(), 1);
    assert_eq!(directory.background.borrow().len(), 1, "no second session");
    cx.update(|cx| {
        thread.update(cx, |thread, cx| {
            assert!(thread.offline_servers(cx).is_empty())
        })
    });
}

fn show_hidden_sign_in(f: &Fixture, cx: &mut TestAppContext) -> Rc<OpeningDirectory> {
    let directory = install(f, cx);
    directory.sign_in.asks().set(true);
    new_chat(f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    let server = cx.update(|cx| {
        thread.update(cx, |thread, cx| {
            thread.attach(Attachment::Group("prod".into()), cx);
            thread.offline_servers(cx)[0].0.server_id.clone()
        })
    });
    let (respond, _response) = oneshot::channel();
    cx.update(|cx| {
        thread.update(cx, |thread, _| {
            f.calls
                .try_send(BridgeCall {
                    arguments: None,
                    display_token: None,
                    registration_id: thread.registration().as_ref().unwrap().id,
                    call: nocterm_ai::TerminalCall::OpenTerminal(nocterm_ai::OpenTerminal {
                        server_id: server,
                    }),
                    respond,
                })
                .unwrap();
        })
    });
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        window.click(("tool-Allow for this server", 0usize), cx);
    })
    .unwrap();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    directory
}

#[gpui_kit::test]
fn old_sign_in_click_and_enter_never_answer_an_identical_replacement_prompt(
    cx: &mut TestAppContext,
) {
    for enter in [false, true] {
        let f = fixture(cx);
        let directory = show_hidden_sign_in(&f, cx);
        cx.update_window(f.handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(("sign-in-input", 0usize), cx);
            window.input("old draft", cx);
        })
        .unwrap();
        directory.accesses.borrow()[0].replace_prompt();
        cx.update_window(f.handle, |_, window, cx| {
            // Submit the still-painted original card before the waiter publishes its new token.
            if enter {
                window.press("enter", cx);
            } else {
                window.click(("sign-in-submit", 0usize), cx);
            }
        })
        .unwrap();
        assert!(directory.sign_in.answers().borrow().is_empty());
        cx.executor().advance_clock(Duration::from_secs(1));
        cx.run_until_parked();
        cx.update_window(f.handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(("sign-in-submit", 0usize), cx);
        })
        .unwrap();
        assert!(
            directory.sign_in.answers().borrow().is_empty(),
            "replacement field is empty"
        );
        cx.update_window(f.handle, |_, window, cx| {
            window.render_frame(cx);
            window.click(("sign-in-input", 0usize), cx);
            window.input("new answer", cx);
            window.click(("sign-in-submit", 0usize), cx);
        })
        .unwrap();
        assert_eq!(*directory.sign_in.answers().borrow(), ["new answer"]);
    }
}

#[gpui_kit::test]
fn stale_background_opening_cannot_close_a_replacement_session(cx: &mut TestAppContext) {
    let f = fixture(cx);
    let directory = show_hidden_sign_in(&f, cx);
    let item = directory.background.borrow()[0];
    let original = cx.update(|cx| {
        f.workspace
            .read(cx)
            .terminals(cx)
            .into_iter()
            .find(|entry| entry.item == item)
            .unwrap()
            .capabilities
            .state()
            .info(cx)
            .unwrap()
            .expected
    });
    directory.accesses.borrow()[0].replace_connection();
    cx.executor().advance_clock(Duration::from_secs(1));
    cx.run_until_parked();
    cx.update(|cx| {
        let workspace = f.workspace.read(cx);
        assert!(workspace.is_background(item, cx));
        let current = workspace
            .terminals(cx)
            .into_iter()
            .find(|entry| entry.item == item)
            .unwrap()
            .capabilities
            .state()
            .info(cx)
            .unwrap()
            .expected;
        assert_eq!(current.item(), original.item());
        assert_ne!(current.epoch(), original.epoch());
    });
}

mod background_opening;
mod workspaces;

#[gpui_kit::test]
fn a_saved_server_chip_shows_a_live_session_and_loses_its_dot_when_closed(cx: &mut TestAppContext) {
    let f = fixture(cx);
    install(&f, cx);
    *f.access.profile().borrow_mut() = Some("web".into());
    f.access.link().remote().set(true);
    new_chat(&f, cx);
    let thread = cx.update(|cx| f.panel.read(cx).current().unwrap());
    thread.update(cx, |thread, cx| {
        thread.attach(Attachment::Connection("web".into()), cx)
    });
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("attachment-connected-web").is_some());
    })
    .unwrap();
    f.access.link().closed().set(true);
    f.workspace.update(cx, |_, cx| {
        cx.emit(nocterm_workspace::WorkspaceEvent::ActiveSessionChanged)
    });
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("attachment-connected-web").is_none());
        assert!(window.try_find("chip-web").is_some());
    })
    .unwrap();
    // A folder is connected when at least one of its saved servers is live.
    thread.update(cx, |thread, cx| {
        thread.attach(Attachment::Connection("web".into()), cx);
        thread.attach(Attachment::Group("prod".into()), cx);
    });
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("attachment-connected-Group prod").is_none());
    })
    .unwrap();
    f.access.link().closed().set(false);
    f.workspace.update(cx, |_, cx| {
        cx.emit(nocterm_workspace::WorkspaceEvent::ActiveSessionChanged)
    });
    cx.run_until_parked();
    cx.update_window(f.handle, |_, window, cx| {
        window.render_frame(cx);
        assert!(window.try_find("attachment-connected-Group prod").is_some());
    })
    .unwrap();
}
