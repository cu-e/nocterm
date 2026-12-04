//! The Credentials tab of the Vault page: what the vault keeps, by name, searched by name or
//! server. A password can be added under a name of its own (in a dialog) and then sign in to
//! several servers, which are listed under it; any credential can be renamed or deleted, and a
//! password detached from a server.
use gpui_kit::base::TestSupportExt as _;
use gpui_kit::{
    AnyElement, AppContext as _, ClipboardItem, Context, Entity, Focusable as _, SharedString,
    Subscription, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div, list,
    prelude::*,
    rems,
};
use nocterm_session::CredentialId;
use nocterm_ui::{IconName, form};
use nocterm_vault::{CredentialBinding, CredentialInfo, VaultAccess, VaultFuture};
use std::sync::Arc;

mod catalog;
mod reveal;
use catalog::{Catalog, RenameFocus};
use reveal::Reveal;

pub(crate) struct CredentialsTab {
    service: Arc<dyn VaultAccess>,
    catalog: Catalog,
    /// Bumped when the vault locks or the page closes, so that a late answer is dropped.
    generation: u64,
    busy: bool,
    message: Option<(SharedString, bool)>,
    /// What the list is narrowed to: a name or a server.
    query: Entity<InputState>,
    renaming: Option<Renaming>,
    reveal: Reveal,
    _subscriptions: Vec<Subscription>,
}

/// The record being renamed, and its name field.
struct Renaming {
    id: CredentialId,
    input: Entity<InputState>,
    _subscription: Subscription,
}

impl CredentialsTab {
    pub(crate) fn new(
        service: Arc<dyn VaultAccess>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let query =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search by name or server"));
        let subscriptions = vec![cx.subscribe(&query, |this, input, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                let rename = this.rename_focus(cx);
                let hidden = this.hide_password();
                if this.catalog.search(&input.read(cx).value(), rename) || hidden {
                    cx.notify();
                }
            }
        })];
        Self {
            service,
            catalog: Catalog::default(),
            generation: 0,
            busy: false,
            message: None,
            query,
            renaming: None,
            reveal: Reveal::Hidden,
            _subscriptions: subscriptions,
        }
    }

    /// Reads the records again.
    pub(crate) fn refresh(&mut self, cx: &mut Context<Self>) {
        if self.hide_password() {
            cx.notify();
        }
        let generation = self.generation;
        let future = self.service.list();
        cx.spawn(async move |this, cx| {
            let result = future.await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.generation || !this.service.is_unlocked() {
                    return;
                }
                match result {
                    Ok(records) => {
                        this.hide_password();
                        let rename = this.rename_focus(cx);
                        this.catalog.replace(records, rename);
                    }
                    Err(error) => this.message = Some((error.to_string().into(), true)),
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// Forgets what the vault showed and every draft: it locked or the page closed.
    pub(crate) fn clear(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.generation = self.generation.wrapping_add(1);
        self.hide_password();
        self.catalog.clear();
        self.busy = false;
        self.message = None;
        self.renaming = None;
        self.query
            .update(cx, |input, cx| input.set_value("", window, cx));
        cx.notify();
    }

    /// Drops both the plaintext and any outstanding delivery before the tab is hidden.
    pub(crate) fn dismiss_password(&mut self, cx: &mut Context<Self>) {
        if self.hide_password() {
            cx.notify();
        }
    }

    pub(crate) fn vault_changed(&mut self, cx: &mut Context<Self>) {
        if !self.service.is_unlocked() || self.reveal.is_stale(self.service.revision()) {
            self.dismiss_password(cx);
        }
    }

    fn hide_password(&mut self) -> bool {
        let Some(id) = self.reveal.id() else {
            return false;
        };
        self.reveal = Reveal::Hidden;
        self.catalog.remeasure(id);
        true
    }

    fn toggle_password(&mut self, id: CredentialId, cx: &mut Context<Self>) {
        let was_selected = self.reveal.id() == Some(id);
        let hidden = self.hide_password();
        if was_selected
            || self.busy
            || !self.service.is_unlocked()
            || !self
                .catalog
                .record(id)
                .is_some_and(|record| record.binding.can_reveal_password())
        {
            if hidden {
                cx.notify();
            }
            return;
        }
        let revision = self.service.revision();
        let future = self.service.reveal_password(id);
        self.message = None;
        let task = cx.spawn(async move |this, cx| {
            let result = future.await;
            let _ = this.update(cx, |this, cx| {
                if this.reveal.id() != Some(id) || this.reveal.is_stale(revision) {
                    return;
                }
                if !this.service.is_unlocked() || revision != this.service.revision() {
                    this.dismiss_password(cx);
                    return;
                }
                this.reveal = match result {
                    Ok(secret) => Reveal::Shown {
                        id,
                        revision,
                        secret,
                    },
                    Err(error) => {
                        this.message = Some((error.to_string().into(), true));
                        Reveal::Hidden
                    }
                };
                this.catalog.remeasure(id);
                cx.notify();
            });
        });
        self.reveal = Reveal::Pending {
            id,
            revision,
            _task: task,
        };
        cx.notify();
    }

    fn rename_focus(&self, cx: &gpui_kit::App) -> Option<RenameFocus> {
        self.renaming
            .as_ref()
            .map(|rename| (rename.id, rename.input.read(cx).focus_handle(cx)))
    }

    fn start_rename(&mut self, id: CredentialId, window: &mut Window, cx: &mut Context<Self>) {
        let Some(record) = self.catalog.record(id) else {
            return;
        };
        let label = record.label.clone();
        let input = cx.new(|cx| InputState::new(window, cx).default_value(label));
        input.update(cx, |input, cx| input.focus(window, cx));
        let subscription = cx.subscribe_in(&input, window, |this, _, event, _, cx| match event {
            InputEvent::PressEnter { .. } | InputEvent::Blur => this.finish_rename(cx),
            _ => {}
        });
        self.catalog
            .rename_focus(id, Some(input.read(cx).focus_handle(cx)));
        self.renaming = Some(Renaming {
            id,
            input,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn finish_rename(&mut self, cx: &mut Context<Self>) {
        let Some(Renaming { id, input, .. }) = self.renaming.take() else {
            return;
        };
        self.catalog.rename_focus(id, None);
        let label = input.read(cx).value().trim().to_owned();
        let Some(record) = self.catalog.record(id) else {
            return;
        };
        if label.is_empty() || label == record.label {
            cx.notify();
            return;
        }
        let renamed = self.service.update(id, label, record.binding.clone());
        self.operation(renamed, cx);
    }

    /// Stops the password `id` signing in to its server at `index`.
    fn detach(&mut self, id: CredentialId, index: usize, cx: &mut Context<Self>) {
        let Some(record) = self.catalog.record(id) else {
            return;
        };
        let mut targets = record.binding.targets().to_vec();
        if index >= targets.len() {
            return;
        }
        targets.remove(index);
        let detached = self.service.update(
            id,
            record.label.clone(),
            CredentialBinding::password(targets),
        );
        self.operation(detached, cx);
    }

    fn operation(&mut self, future: VaultFuture<()>, cx: &mut Context<Self>) {
        self.hide_password();
        self.busy = true;
        self.message = None;
        let generation = self.generation;
        cx.spawn(async move |this, cx| {
            let result = future.await;
            let _ = this.update(cx, |this, cx| {
                if generation != this.generation {
                    return;
                }
                this.busy = false;
                if let Err(error) = result {
                    this.message = Some((error.to_string().into(), true));
                }
                this.refresh(cx);
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }
}

impl CredentialsTab {
    /// One credential: its name (or the field renaming it), what it is and where it signs in,
    /// and its buttons.
    fn row(&self, index: usize, record: &CredentialInfo, cx: &mut Context<Self>) -> AnyElement {
        let id = record.id;
        let theme = cx.theme().clone();
        let name = match &self.renaming {
            Some(renaming) if renaming.id == id => div()
                .w(rems(16.))
                .child(
                    Input::new(&renaming.input)
                        .id(("vault-rename-field", index))
                        .small(),
                )
                .into_any_element(),
            _ => div()
                .text_sm()
                .child(record.label.clone())
                .into_any_element(),
        };
        let servers = record.binding.targets();
        let detach = servers.iter().enumerate().map(|(at, target)| {
            Button::new(SharedString::from(format!("vault-detach-{index}-{at}")))
                .xsmall()
                .ghost()
                .label(target.to_string())
                .icon(IconName::X)
                .tooltip("Stop signing in to this server with it")
                .disabled(self.busy)
                .on_click(cx.listener(move |this, _, _, cx| this.detach(id, at, cx)))
        });
        let shared = matches!(record.binding, CredentialBinding::Password { .. });
        h_flex()
            .w_full()
            .py_3()
            .gap_2()
            .when(index > 0, |row| {
                row.border_t_1().border_color(theme.border.opacity(0.5))
            })
            .items_start()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_1()
                    .child(name)
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(crate::credential_row::describe(record)),
                    )
                    .when_some(
                        self.reveal.secret(id).filter(|_| {
                            self.service.is_unlocked()
                                && !self.reveal.is_stale(self.service.revision())
                        }),
                        |column, secret| {
                            column.child(
                                div()
                                    .id(("vault-revealed-password", index))
                                    .test_support()
                                    .w_full()
                                    .min_w_0()
                                    .max_w_full()
                                    .max_h(rems(6.))
                                    .overflow_x_scroll()
                                    .overflow_y_scroll()
                                    .rounded(theme.radius)
                                    .bg(theme.muted)
                                    .p_2()
                                    .text_sm()
                                    .font_family(theme.mono_font_family.clone())
                                    .whitespace_nowrap()
                                    .child(secret.expose().to_owned()),
                            )
                        },
                    )
                    .when(shared, |column| {
                        column.child(h_flex().flex_wrap().gap_1().children(detach))
                    }),
            )
            .child(self.actions(index, record, cx))
            .into_any_element()
    }

    /// Reveal a password, rename, copy the ID and delete.
    fn actions(&self, index: usize, record: &CredentialInfo, cx: &mut Context<Self>) -> AnyElement {
        let id = record.id;
        let selected = self.reveal.id() == Some(id);
        let pending = self.reveal.is_pending(id);
        h_flex()
            .when(record.binding.can_reveal_password(), |row| {
                row.child(
                    Button::new(("vault-reveal-password", index))
                        .small()
                        .ghost()
                        .icon(if pending {
                            IconName::LoaderCircle
                        } else if selected {
                            IconName::EyeOff
                        } else {
                            IconName::Eye
                        })
                        .tooltip(if pending {
                            "Retrieving password… Click to cancel"
                        } else if selected {
                            "Hide password"
                        } else {
                            "Show password"
                        })
                        .disabled(self.busy)
                        .on_click(cx.listener(move |this, _, _, cx| this.toggle_password(id, cx))),
                )
            })
            .child(
                Button::new(("vault-rename", index))
                    .small()
                    .ghost()
                    .icon(IconName::Pencil)
                    .tooltip("Rename")
                    .disabled(self.busy)
                    .on_click(
                        cx.listener(move |this, _, window, cx| this.start_rename(id, window, cx)),
                    ),
            )
            .child(
                Button::new(("vault-copy-id", index))
                    .small()
                    .ghost()
                    .icon(IconName::Copy)
                    .tooltip("Copy ID")
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(id.to_string()))
                    }),
            )
            .child(
                Button::new(("vault-delete", index))
                    .small()
                    .ghost()
                    .icon(IconName::Trash)
                    .tooltip("Delete")
                    .disabled(self.busy)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let deleted = this.service.delete(id);
                        this.operation(deleted, cx)
                    })),
            )
            .into_any_element()
    }

    /// The search and the button that adds a password.
    fn toolbar(&self, cx: &mut Context<Self>) -> AnyElement {
        h_flex()
            .w_full()
            .gap_2()
            .pt_2()
            .child(
                div().flex_1().child(
                    Input::new(&self.query)
                        .id("vault-search")
                        .small()
                        .prefix(gpui_kit::component::Icon::new(IconName::Search).small())
                        .cleanable(true),
                ),
            )
            .child(
                Button::new("vault-add-password")
                    .small()
                    .primary()
                    .icon(IconName::Plus)
                    .label("Add a password")
                    .disabled(self.busy)
                    .on_click(cx.listener(|this, _, window, cx| {
                        crate::add_password::AddPassword::open(
                            this.service.clone(),
                            cx.weak_entity(),
                            window,
                            cx,
                        );
                    })),
            )
            .into_any_element()
    }
}

impl Render for CredentialsTab {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let unlocked = self.service.is_unlocked();
        if !unlocked
            || (self.reveal.id().is_some() && self.reveal.is_stale(self.service.revision()))
        {
            self.hide_password();
        }
        if !unlocked {
            return form::section(
                "Saved credentials",
                [form::note(
                    "Unlock the vault on the Overview tab to see what it holds.",
                    cx,
                )],
                cx,
            );
        }
        let rows = if self.catalog.has_matches() {
            v_flex()
                .flex_1()
                .min_h_0()
                .child(form::section("Saved credentials", [], cx))
                .child(
                    div()
                        .id("vault-credential-results")
                        .test_support()
                        .flex_1()
                        .min_h_0()
                        .child(
                            list(
                                self.catalog.scroll(),
                                cx.processor(|this, index, _, cx| {
                                    this.catalog.row(index).map_or_else(
                                        || gpui_kit::Empty.into_any_element(),
                                        |record| this.row(index, record, cx),
                                    )
                                }),
                            )
                            .size_full(),
                        ),
                )
                .into_any_element()
        } else {
            let empty = if self.catalog.is_empty() {
                "Nothing saved yet. Add a password, or choose Remember when you sign in to a server."
            } else {
                "No saved credential has this name or server."
            };
            form::section("Saved credentials", [form::note(empty, cx)], cx)
        };
        v_flex()
            .size_full()
            .min_h_0()
            .child(self.toolbar(cx))
            .child(rows)
            .child(
                h_flex().pt_2().child(
                    Button::new("vault-refresh")
                        .small()
                        .ghost()
                        .icon(IconName::RefreshCw)
                        .label("Refresh")
                        .disabled(self.busy)
                        .on_click(cx.listener(|this, _, _, cx| this.refresh(cx))),
                ),
            )
            .when_some(self.message.clone(), |tab, (message, error)| {
                tab.child(div().id("vault-credentials-message").child(if error {
                    form::error_text(message, cx)
                } else {
                    form::note(message, cx)
                }))
            })
            .into_any_element()
    }
}
