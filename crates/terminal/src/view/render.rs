use super::*;
use gpui_kit::base::TestSupportExt as _;
use nocterm_session::PromptHop;
use nocterm_workspace::UnlockVault;

impl TerminalView {
    #[expect(clippy::too_many_lines, reason = "predates the limit")]
    pub(super) fn render_find(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let field = self.find.as_ref()?;
        let find = self.terminal.read(cx).find();
        let label = if let Some(error) = find.error() {
            error.to_owned()
        } else if find.query().is_empty() {
            "".into()
        } else if find.searching() && !find.confirmed() {
            "Searching…".into()
        } else if find.result().count == 0 {
            if find.searching() {
                "No matches · Updating…".into()
            } else {
                "No matches".into()
            }
        } else {
            let suffix = if find.searching() {
                " · Updating…"
            } else {
                ""
            };
            format!(
                "{} of {}{suffix}",
                find.result().ordinal,
                find.result().count
            )
        };
        let disabled = find.query().is_empty()
            || find.searching()
            || find.result().count == 0
            || find.error().is_some();
        Some(
            v_flex()
                .flex_shrink_0()
                .px_2()
                .py_1()
                .gap_1()
                .bg(cx.theme().background)
                .on_action(cx.listener(|this, _: &native_input::Escape, window, cx| {
                    cx.stop_propagation();
                    this.hide_find(window, cx);
                }))
                .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                    if event.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.hide_find(window, cx);
                    }
                }))
                .child(
                    h_flex()
                        .gap_1()
                        .min_w_0()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&field.input).small()),
                        )
                        .child(
                            Button::new("find-regex")
                                .ghost()
                                .small()
                                .label(".*")
                                .selected(find.options().regex)
                                .tooltip("Use regular expression (per logical line)")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_find_option(
                                        |options| options.regex = !options.regex,
                                        window,
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            Button::new("find-case-sensitive")
                                .ghost()
                                .small()
                                .label("Aa")
                                .selected(find.options().case_sensitive)
                                .tooltip("Match case")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_find_option(
                                        |options| options.case_sensitive = !options.case_sensitive,
                                        window,
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            Button::new("find-whole-word")
                                .ghost()
                                .small()
                                .label("ab")
                                .selected(find.options().whole_word)
                                .tooltip("Match whole word")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.toggle_find_option(
                                        |options| options.whole_word = !options.whole_word,
                                        window,
                                        cx,
                                    );
                                })),
                        )
                        .child(
                            Button::new("find-previous")
                                .ghost()
                                .small()
                                .icon(IconName::ArrowUp)
                                .tooltip("Previous match (Shift+Enter)")
                                .disabled(disabled)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.terminal.update(cx, |t, cx| t.find_next(true, cx));
                                })),
                        )
                        .child(
                            Button::new("find-next")
                                .ghost()
                                .small()
                                .icon(IconName::ArrowDown)
                                .tooltip("Next match (Enter)")
                                .disabled(disabled)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.terminal.update(cx, |t, cx| t.find_next(false, cx));
                                })),
                        )
                        .child(
                            Button::new("find-close")
                                .ghost()
                                .small()
                                .icon(IconName::X)
                                .tooltip("Close search (Escape)")
                                .on_click(
                                    cx.listener(|this, _, window, cx| this.hide_find(window, cx)),
                                ),
                        ),
                )
                .when(!label.is_empty(), |bar| {
                    bar.child(
                        div()
                            .text_xs()
                            .min_w_0()
                            .truncate()
                            .text_color(if find.error().is_some() {
                                cx.theme().danger
                            } else {
                                cx.theme().muted_foreground
                            })
                            .child(label),
                    )
                })
                .into_any_element(),
        )
    }

    // ── Prompts ──────────────────────────────────────────────────────────────
}

impl TerminalView {
    fn render_prompt(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let card = match self.terminal.read(cx).prompt()? {
            Prompt::UnknownHostKey {
                host,
                algorithm,
                fingerprint,
                hop,
                ..
            } => {
                let (host, algorithm, fingerprint) =
                    (host.clone(), algorithm.clone(), fingerprint.clone());
                let hop = hop.clone();
                self.render_host_key(host, algorithm, fingerprint, hop, cx)
            }
            Prompt::ChangedHostKey {
                host,
                port,
                algorithm,
                old_fingerprints,
                fingerprint,
                known_hosts,
                line,
                replacement_error,
                hop,
                ..
            } => {
                let details = ChangedKey {
                    hop: hop.clone(),
                    host: if *port == 22 {
                        host.clone()
                    } else {
                        format!("[{host}]:{port}")
                    },
                    algorithm: algorithm.clone(),
                    old_fingerprints: old_fingerprints.clone(),
                    fingerprint: fingerprint.clone(),
                    known_hosts: known_hosts.clone(),
                    line: *line,
                    replacement_error: replacement_error.clone(),
                };
                self.render_changed_host_key(details, cx)
            }
            Prompt::Secret { request, hop, .. } => {
                let (request, hop) = (request.clone(), hop.clone());
                self.render_secret(&request, hop.as_ref(), cx)?
            }
        };

        Some(
            div()
                .absolute()
                .inset_0()
                .flex()
                .items_center()
                .justify_center()
                .bg(cx.theme().overlay)
                .occlude()
                .child(card)
                .into_any_element(),
        )
    }

    pub(super) fn card(&self, title: impl Into<SharedString>, cx: &App) -> gpui_kit::Div {
        let theme = cx.theme();
        v_flex()
            .w(rems(cx.design().layout.dialog_width))
            .max_w_full()
            .gap_3()
            .p_4()
            .rounded(theme.radius_lg)
            .border_1()
            .border_color(theme.border)
            .bg(theme.popover)
            .text_color(theme.popover_foreground)
            .shadow_lg()
            .child(div().font_semibold().child(title.into()))
    }

    #[expect(clippy::too_many_lines, reason = "predates the limit")]
    fn render_status(&self, cx: &mut Context<Self>) -> Option<AnyElement> {
        let terminal = self.terminal.read(cx);
        if terminal.prompt().is_some() {
            return None;
        }
        let destination = terminal.spec().target.to_string();
        let theme = cx.theme();
        // The jump host being reached, when the stage belongs to one.
        let named = |hop: Option<usize>| {
            hop.and_then(|index| terminal.spec().jumps.get(index))
                .map_or_else(
                    || destination.clone(),
                    |jump| format!("jump host {}", jump.host.target),
                )
        };

        match terminal.status().clone() {
            Status::Connected => None,
            Status::Connecting(stage) => {
                let text = match stage {
                    ConnectStage::Connecting { hop } => format!("Connecting to {}…", named(hop)),
                    ConnectStage::Authenticating { hop } => {
                        format!("Signing in to {}…", named(hop))
                    }
                    ConnectStage::StartingShell => "Starting the shell…".to_owned(),
                };
                Some(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            h_flex()
                                .id("connect-status")
                                .test_support()
                                .role(gpui_kit::Role::Label)
                                .aria_label(text.clone())
                                .gap_2()
                                .text_sm()
                                .text_color(theme.muted_foreground)
                                .child(Icon::new(IconName::Loader).small())
                                .child(text),
                        )
                        .into_any_element(),
                )
            }
            Status::Closed(reason) => {
                let (icon, color, text) = match &reason {
                    CloseReason::Exited(None | Some(0)) => (
                        IconName::Unplug,
                        theme.muted_foreground,
                        "The session ended.".to_owned(),
                    ),
                    CloseReason::Exited(Some(code)) => (
                        IconName::Unplug,
                        theme.muted_foreground,
                        format!("The shell exited with status {code}."),
                    ),
                    CloseReason::ClosedByUser => (
                        IconName::Unplug,
                        theme.muted_foreground,
                        "The session was closed.".to_owned(),
                    ),
                    CloseReason::Failed(error) => (
                        IconName::ServerOff,
                        theme.danger,
                        capitalize(&error.to_string()),
                    ),
                };
                Some(
                    h_flex()
                        .absolute()
                        .bottom_0()
                        .left_0()
                        .right_0()
                        .justify_center()
                        .p_3()
                        .child(
                            h_flex()
                                .occlude()
                                .max_w_full()
                                .gap_3()
                                .py_2()
                                .px_3()
                                .rounded(theme.radius_lg)
                                .border_1()
                                .border_color(theme.border)
                                .bg(theme.popover)
                                .text_color(theme.popover_foreground)
                                .shadow_lg()
                                .child(Icon::new(icon).small().text_color(color))
                                .child(div().text_sm().min_w_0().child(text))
                                .child(
                                    Button::new("reconnect")
                                        .primary()
                                        .small()
                                        .icon(IconName::Plug)
                                        .label("Reconnect")
                                        .disabled(self.terminal.read(cx).is_command())
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.reconnect(&Reconnect, window, cx);
                                        })),
                                )
                                .child(
                                    Button::new("close-ended-tab")
                                        .ghost()
                                        .small()
                                        .label("Close")
                                        .on_click(cx.listener(|_, _, _, cx| {
                                            cx.emit(ItemEvent::CloseRequested)
                                        })),
                                ),
                        )
                        .into_any_element(),
                )
            }
        }
    }
}

fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

impl Render for TerminalView {
    #[expect(clippy::too_many_lines, reason = "predates the limit")]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let style = self.terminal_style(cx);
        self.sync_palette(&style, cx);
        let background = nocterm_ui::hsla(style.background);

        let element = self.paint_element(cx.entity(), style, self.focus_handle.is_focused(window));
        let selected = self.terminal.read(cx).emulator().has_selection_text();

        let grid = div()
            .id("terminal-drop-target")
            .test_support()
            .flex_1()
            .min_h_0()
            .key_context(KEY_CONTEXT)
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(background)
            .drag_over::<nocterm_workspace::FileDrag>(|style, _, _, cx| {
                style.border_1().border_color(cx.theme().primary)
            })
            .on_drop(cx.listener(Self::drop_files))
            .on_key_down(cx.listener(Self::on_key_down))
            .on_key_up(cx.listener(Self::on_key_up))
            .on_action(cx.listener(Self::scroll_page_up))
            .on_action(cx.listener(Self::scroll_page_down))
            .on_action(cx.listener(Self::scroll_to_top))
            .on_action(cx.listener(Self::scroll_to_bottom))
            .on_action(cx.listener(Self::reconnect))
            .on_action(cx.listener(Self::toggle_recording))
            .child(
                self.on_edit_commands(div(), selected, cx)
                    .key_context(SCREEN_KEY_CONTEXT)
                    .track_focus(&self.focus_handle)
                    .on_action(cx.listener(Self::copy))
                    .on_action(cx.listener(Self::paste))
                    .size_full()
                    .child(element.render()),
            )
            .children(self.render_prompt(cx))
            .children(self.render_status(cx));
        let terminal = self.terminal.read(cx);
        let recording = terminal.recording_status();
        let active = terminal.is_recording();
        let command = terminal.is_command();
        let connected = terminal.is_connected();
        let path = recording
            .and_then(|recording| recording.path())
            .map(|path| path.to_string_lossy().into_owned());
        self.on_commands(v_flex(), selected, cx)
            .size_full()
            .min_h_0()
            .children(self.render_find(cx))
            .child(self.with_bar(grid.into_any_element(), cx))
            .child(
                v_flex()
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .gap_1()
                    .bg(cx.theme().background)
                    .child(
                        h_flex()
                            .gap_2()
                            .min_w_0()
                            .child(
                                Button::new("session-recording")
                                    .ghost()
                                    .small()
                                    .label(if active {
                                        "Stop recording"
                                    } else {
                                        "Record output"
                                    })
                                    .disabled(!connected || command)
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.terminal.update(cx, |terminal, cx| {
                                            terminal.toggle_recording(cx)
                                        })
                                    })),
                            )
                            .when_some(path, |row, path| {
                                row.child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .truncate()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child(path),
                                )
                            }),
                    ),
            )
    }
}

impl TerminalView {
    pub(super) fn render_host_key(
        &mut self,
        host: String,
        algorithm: String,
        fingerprint: String,
        hop: Option<PromptHop>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        self.card("Unknown host key", cx)
            .children(hop_line(hop.as_ref(), cx))
            .child(div().text_sm().child(format!(
                "This is the first connection to {host}. Check that the fingerprint \
                         below is the one the host's administrator gives you."
            )))
            .child(
                v_flex()
                    .gap_1()
                    .p_2()
                    .rounded(theme.radius)
                    .bg(theme.muted)
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(algorithm),
                    )
                    .child(
                        div()
                            .text_sm()
                            .font_family(theme.mono_font_family.clone())
                            .child(fingerprint),
                    ),
            )
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .child(
                        Button::new("host-key-reject")
                            .ghost()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.answer_host_key(HostKeyDecision::Reject, window, cx);
                            })),
                    )
                    .child(Button::new("host-key-once").label("Connect Once").on_click(
                        cx.listener(|this, _, window, cx| {
                            this.answer_host_key(HostKeyDecision::AcceptOnce, window, cx);
                        }),
                    ))
                    .child(
                        Button::new("host-key-remember")
                            .primary()
                            .label("Trust and Connect")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.answer_host_key(
                                    HostKeyDecision::AcceptAndRemember,
                                    window,
                                    cx,
                                );
                            })),
                    ),
            )
            .into_any_element()
    }
}

/// Names the jump host a host-key question is about; none for the destination.
fn hop_line(hop: Option<&PromptHop>, cx: &App) -> Option<AnyElement> {
    hop.map(|hop| {
        div()
            .id("prompt-hop")
            .test_support()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(crate::credentials::describe_hop(hop))
            .into_any_element()
    })
}

pub(super) struct ChangedKey {
    hop: Option<PromptHop>,
    host: String,
    algorithm: String,
    old_fingerprints: Vec<String>,
    fingerprint: String,
    known_hosts: std::path::PathBuf,
    line: usize,
    replacement_error: Option<String>,
}
impl TerminalView {
    pub(super) fn render_changed_host_key(
        &mut self,
        key: ChangedKey,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let theme = cx.theme();
        let unavailable = key.replacement_error.is_some();
        self.card("Host key changed", cx)
            .children(hop_line(key.hop.as_ref(), cx))
            .child(div().text_sm().child(format!(
                "The identity of {} has changed. This can happen after a server reinstall, or if someone intercepts the connection. Verify the new fingerprint with the host's administrator before connecting.", key.host
            )))
            .child(v_flex().id("changed-host-fingerprints").max_h(rems(12.)).overflow_y_scroll().overflow_x_scroll().gap_1().p_2().rounded(theme.radius).bg(theme.muted)
                .child(div().text_xs().text_color(theme.muted_foreground).child(key.algorithm))
                .child(div().text_xs().child("Previously trusted"))
                .children(key.old_fingerprints.into_iter().map(|fingerprint| div().text_sm().font_family(theme.mono_font_family.clone()).child(fingerprint)))
                .child(div().text_xs().child("New fingerprint"))
                .child(div().text_sm().font_family(theme.mono_font_family.clone()).child(key.fingerprint)))
            .child(div().text_xs().text_color(theme.muted_foreground).child(format!("Conflicting record: {} (line {})", key.known_hosts.display(), key.line)))
            .children(key.replacement_error.map(|reason| div().text_sm().child(reason)))
            .child(h_flex().flex_wrap().justify_end().gap_2()
                .child(Button::new("host-key-reject").ghost().label("Cancel").on_click(cx.listener(|this, _, window, cx| {
                    this.answer_host_key(HostKeyDecision::Reject, window, cx);
                })))
                .child(Button::new("host-key-once").label("Connect Once").on_click(cx.listener(|this, _, window, cx| {
                    this.answer_host_key(HostKeyDecision::AcceptOnce, window, cx);
                })))
                .child(Button::new("host-key-remember").primary().disabled(unavailable).label("Trust New Key and Connect").on_click(cx.listener(|this, _, window, cx| {
                    this.answer_host_key(HostKeyDecision::AcceptAndRemember, window, cx);
                }))))
            .into_any_element()
    }
}

impl TerminalView {
    pub(super) fn render_secret(
        &mut self,
        request: &SecretRequest,
        hop: Option<&PromptHop>,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if matches!(request, SecretRequest::PrivateKey { .. }) {
            return Some(self.render_vault_key(request, hop, cx));
        }
        let input = self.secret.as_ref()?.input.clone();
        let (title, retry, masked) = crate::credentials::describe(request, hop);
        let danger = cx.theme().danger;

        let rememberable = !matches!(request, SecretRequest::Interactive { .. }) && hop.is_none();
        let unlocked = self.terminal.read(cx).vault_unlocked(cx);
        // A saved secret behind the locked vault can answer any prompt, including
        // a jump host's, which never offers to remember.
        let unlockable = !unlocked && (rememberable || self.terminal.read(cx).awaiting_vault());
        let message = self
            .terminal
            .read(cx)
            .credential_message()
            .map(str::to_owned);
        let field = Input::new(&input).id("secret-input");
        let field = if masked { field.mask_toggle() } else { field };

        Some(
            self.card(title, cx)
                .when(retry, |card| {
                    card.child(
                        div()
                            .text_sm()
                            .text_color(danger)
                            .child("That was not accepted. Try again."),
                    )
                })
                .child(field)
                .when_some(message, |card, message| {
                    card.child(div().text_xs().child(message))
                })
                .children(self.secret_choices(rememberable, unlockable, cx))
                .child(
                    h_flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("secret-cancel")
                                .ghost()
                                .label("Cancel")
                                .on_click(cx.listener(|this, _, _, cx| this.cancel_secret(cx))),
                        )
                        .child(
                            Button::new("secret-submit")
                                .primary()
                                .label("Continue")
                                .on_click(cx.listener(|this, _, window, cx| {
                                    this.submit_secret(window, cx)
                                })),
                        ),
                )
                .into_any_element(),
        )
    }

    /// A key the vault answers: no field to type into, only the wait for the
    /// vault and a way out.
    fn render_vault_key(
        &mut self,
        request: &SecretRequest,
        hop: Option<&PromptHop>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let (title, _, _) = crate::credentials::describe(request, hop);
        let terminal = self.terminal.read(cx);
        let message = terminal.credential_message().map(str::to_owned);
        let unlockable = terminal.awaiting_vault();
        self.card(title, cx)
            .when_some(message, |card, message| {
                card.child(div().text_xs().child(message))
            })
            .children(self.secret_choices(false, unlockable, cx))
            .child(
                h_flex().justify_end().gap_2().child(
                    Button::new("secret-cancel")
                        .ghost()
                        .label("Cancel")
                        .on_click(cx.listener(|this, _, _, cx| this.cancel_secret(cx))),
                ),
            )
            .into_any_element()
    }

    /// The remember choice and the vault link under a secret field; none when
    /// neither applies.
    fn secret_choices(
        &self,
        rememberable: bool,
        unlockable: bool,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !rememberable && !unlockable {
            return None;
        }
        let unlocked = self.terminal.read(cx).vault_unlocked(cx);
        let remember = self.secret.as_ref().is_some_and(|field| field.remember);
        let label = if self.terminal.read(cx).remembers_for_account() {
            "Keep in the account's vault after sign in"
        } else {
            "Remember after sign in"
        };
        let choice = rememberable.then(|| {
            gpui_kit::component::checkbox::Checkbox::new("remember-credential")
                .small()
                .label(label)
                .checked(remember && unlocked)
                .disabled(!unlocked)
                .on_click(cx.listener(|this, checked: &bool, _, cx| {
                    if let Some(field) = &mut this.secret {
                        field.remember = *checked;
                        cx.notify();
                    }
                }))
                .into_any_element()
        });
        let link = unlockable.then(|| {
            Button::new("auth-open-vault")
                .link()
                .small()
                .icon(IconName::Lock)
                .label("Unlock vault…")
                .on_click(|_, window, cx| window.dispatch_action(Box::new(UnlockVault), cx))
        });
        Some(
            h_flex()
                .justify_between()
                .gap_2()
                // Keeps the link on the right when there is no choice beside it.
                .child(choice.unwrap_or_else(|| div().into_any_element()))
                .children(link)
                .into_any_element(),
        )
    }
}
