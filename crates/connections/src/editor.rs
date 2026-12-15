//! The form that creates and edits a saved connection.

use gpui_kit::{
    App, Context, Entity, FocusHandle, Focusable, ScrollHandle, SharedString, Subscription,
    WeakEntity, Window,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _, WindowExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{InputEvent, InputState},
        v_flex,
    },
    div,
    prelude::*,
    rems,
};
use nocterm_connections_model::{jump_route::resolve_jump_route, profiles::Profile};

use nocterm_ui::ActiveDesign as _;
use nocterm_workspace::Workspace;

use crate::{Installed, PasswordNotKept, session_intents::open_profile};
use futures::future::BoxFuture;
use nocterm_session::{Auth, CredentialId};

/// Two rows of icon tiles: 28 px tiles with a 4 px gap.
const ICON_ROWS_HEIGHT: f32 = 60.;

mod appearance;
mod profile;
mod render;
use profile::build_profile;

#[derive(Clone, Copy, PartialEq, Eq)]
enum EditorSection {
    Connection,
    Authentication,
    JumpHosts,
    Session,
    Launch,
}
impl EditorSection {
    const ALL: [(Self, &'static str, &'static str); 5] = [
        (Self::Connection, "editor-section-connection", "Connection"),
        (
            Self::Authentication,
            "editor-section-authentication",
            "Authentication",
        ),
        (Self::JumpHosts, "editor-section-jump-hosts", "Jump Hosts"),
        (Self::Session, "editor-section-session", "Session"),
        (Self::Launch, "editor-section-launch", "Launch"),
    ];
}

use agent_access::AgentAccessField;
use appearance::AppearanceFields;
use authentication::AuthenticationFields;
use connection::ConnectionFields;
use jump_hosts::JumpHostsFields;
use launch::LaunchFields;
use nocterm_connections_model::draft::{AuthKind, ProfileDraft, ValidationField, expand_home};
use state::EditState;
use vault_key::VaultKeyEvent;
mod agent_access;
mod authentication;
mod connection;
mod jump_hosts;
mod launch;
mod password;
mod state;
mod vault_key;

#[derive(Debug)]
struct FormError {
    field: ValidationField,
    message: String,
}
impl FormError {
    fn new(field: ValidationField, message: impl Into<String>) -> Self {
        Self {
            field,
            message: message.into(),
        }
    }
}

/// Opens the form in a dialog: empty for a new connection, filled in for
/// `profile`.
pub fn open_editor(
    installed: Installed,
    profile: Option<Profile>,
    workspace: WeakEntity<Workspace>,
    window: &mut Window,
    cx: &mut App,
) {
    // A change the account does not receive would be lost.
    if !crate::panel::account_state::AccountState::of(&installed, cx).editable() {
        return;
    }
    let _ = open_editor_view(installed, profile, workspace, window, cx);
}
fn open_editor_view(
    installed: Installed,
    profile: Option<Profile>,
    workspace: WeakEntity<Workspace>,
    window: &mut Window,
    cx: &mut App,
) -> Entity<ConnectionEditor> {
    let title = if profile.is_some() {
        "Edit Connection"
    } else {
        "New Connection"
    };
    let width = rems(cx.design().layout.connection_editor_width).to_pixels(window.rem_size());
    let settings = installed.settings().clone();
    let editor = cx.new(|cx| ConnectionEditor::new(installed, profile, workspace, window, cx));
    let footer = cx.new(|cx| EditorFooter {
        editor: editor.clone(),
        _subscription: cx.observe(&editor, |_, _, cx| cx.notify()),
    });
    let dismissed = editor.read(cx).edit.dismissal();
    let focus = editor.read(cx).focus_handle(cx);
    let content = editor.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let editor = content.clone();
        let dismissed = dismissed.clone();
        dialog
            .title(title)
            .w(width)
            .bg(nocterm_ui::hsla(
                nocterm_ui::TerminalStyle::with_settings(
                    settings.setting::<nocterm_ui::TerminalSettings>(cx),
                    cx,
                )
                .background,
            ))
            .child(editor.clone())
            .footer(footer.clone())
            .on_close(move |_, _, _| dismissed.dismiss())
            .on_ok(move |_, window, cx| {
                editor.update(cx, |editor, cx| editor.confirm(window, cx));
                // Saving closes the dialog only after validation succeeds.
                false
            })
    });
    window.focus(&focus, cx);
    editor
}

/// The connection form.
pub struct ConnectionEditor {
    deps: Installed,
    focus: FocusHandle,
    edit: EditState,
    workspace: WeakEntity<Workspace>,
    connection: ConnectionFields,
    authentication: AuthenticationFields,
    launch: LaunchFields,
    appearance: AppearanceFields,
    jump_hosts: JumpHostsFields,
    options: Entity<nocterm_ui::SessionOptionsEditor>,
    agent_access: AgentAccessField,
    section: EditorSection,
    /// The page's scroll, to bring a row that just appeared into view.
    scroll: ScrollHandle,
    error: Option<SharedString>,
    _subscriptions: Vec<Subscription>,
}

fn field(
    placeholder: &str,
    value: String,
    window: &mut Window,
    cx: &mut Context<ConnectionEditor>,
) -> Entity<InputState> {
    let placeholder = placeholder.to_owned();
    cx.new(|cx| {
        InputState::new(window, cx)
            .placeholder(placeholder)
            .default_value(value)
    })
}
fn watch(
    input: &Entity<InputState>,
    window: &mut Window,
    cx: &mut Context<ConnectionEditor>,
) -> Subscription {
    cx.subscribe_in(input, window, |this, _, event, _, cx| {
        if matches!(event, InputEvent::Change) && this.error.take().is_some() {
            cx.notify();
        }
    })
}
fn text(input: &Entity<InputState>, cx: &App) -> String {
    input.read(cx).value().to_string()
}
impl ConnectionEditor {
    fn new(
        installed: Installed,
        profile: Option<Profile>,
        workspace: WeakEntity<Workspace>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let inputs = installed.inputs().clone();
        let id = profile
            .as_ref()
            .map_or_else(|| inputs.next_id(), |profile| profile.id);
        let existing = profile.as_ref();
        let connection = ConnectionFields::new(existing, inputs.defaults(), window, cx);
        let authentication = AuthenticationFields::new(existing, &inputs, window, cx);
        let launch = LaunchFields::new(existing, inputs.directories().is_some(), window, cx);
        let appearance = AppearanceFields::new(existing, &installed, window, cx);
        let choices = JumpHostsFields::choices(id, &installed, cx);
        let jump_hosts = JumpHostsFields::new(existing, choices, window, cx);
        let options = cx.new(|cx| {
            nocterm_ui::SessionOptionsEditor::new(
                existing.map(|p| p.options.clone()).unwrap_or_default(),
                true,
                window,
                cx,
            )
            .with_local_directories(
                inputs.directories().map(|dirs| dirs.local()),
                window,
                cx,
            )
        });
        let agent_access = AgentAccessField::new(inputs.agent_access().cloned());
        let mut subscriptions = vec![cx.observe(installed.facts(), |_, _, cx| cx.notify())];
        subscriptions.extend(agent_access.observe(cx));
        let editor = Self {
            deps: installed,
            focus: cx.focus_handle(),
            edit: EditState::new(id, profile),
            workspace,
            connection,
            authentication,
            launch,
            appearance,
            jump_hosts,
            options,
            agent_access,
            section: EditorSection::Connection,
            scroll: ScrollHandle::new(),
            error: None,
            _subscriptions: subscriptions,
        };
        if editor.authentication.kind() == AuthKind::VaultKey {
            editor.refresh_vault_keys(window, cx);
        }
        editor
    }
    fn fields(&self, cx: &App) -> ProfileDraft {
        let (metadata, endpoint) = self.connection.snapshot(cx);
        ProfileDraft {
            metadata,
            endpoint,
            authentication: self.authentication.snapshot(cx),
            options: Default::default(),
            launch: self.launch.snapshot(cx),
            appearance: self.appearance.snapshot(cx),
            jump_hosts: self.jump_hosts.snapshot(),
        }
    }

    /// Enter in the dialog: adds the typed jump host, leaves a multi-line
    /// description alone, and otherwise saves and connects.
    fn confirm(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let address = self.jump_hosts.address().read(cx).focus_handle(cx);
        let description = self.connection.description().read(cx).focus_handle(cx);
        let notes = self.connection.notes().read(cx).focus_handle(cx);
        if address.contains_focused(window, cx) {
            self.add_jump_address(window, cx);
        } else if !description.contains_focused(window, cx) && !notes.contains_focused(window, cx) {
            self.save(true, window, cx);
        }
    }

    /// Adds the typed address as a jump host, or explains why it is not one.
    fn add_jump_address(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let user = self.deps.inputs().defaults().user.clone();
        match self.jump_hosts.add_address(user.as_deref(), window, cx) {
            Ok(()) => {
                self.error = None;
                cx.notify();
            }
            Err(error) => self.show_validation(error, window, cx),
        }
    }

    /// Saves the connection, and opens it when `and_connect` is set. A typed password is kept
    /// in the window's vault first, and the connection names the record it went to.
    fn save(&mut self, and_connect: bool, window: &mut Window, cx: &mut Context<Self>) {
        if !self.edit.try_begin() {
            return;
        }
        let mut profile = match self.validated_profile(cx) {
            Ok(profile) => profile,
            Err(error) => {
                if self.edit.finish() {
                    self.show_validation(error, window, cx);
                    cx.notify();
                }
                return;
            }
        };
        let original = self.edit.original().cloned();
        let kept = self.kept_password(&profile, original.as_ref(), cx);
        self.error = None;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            if let Some(kept) = kept {
                match kept.await {
                    Ok(credential) => profile.credential = Some(credential),
                    Err(error) => {
                        let _ = this.update(cx, |this, cx| {
                            if this.edit.finish() {
                                this.error = Some(error.to_string().into());
                                cx.notify();
                            }
                        });
                        return;
                    }
                }
            }
            let Ok(saved) = this.update(cx, |this, cx| {
                this.deps.connections().update(cx, |connections, cx| {
                    connections.save_profile_checked(profile.clone(), original, cx)
                })
            }) else {
                return;
            };
            let result = saved.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if !this.edit.finish() {
                    return;
                }
                match result {
                    Err(error) => {
                        this.error = Some(error.to_string().into());
                        cx.notify();
                    }
                    Ok(()) => {
                        this.edit.accept(profile.clone());
                        this.edit.dismiss();
                        window.close_dialog(cx);
                        if and_connect {
                            open_profile(&this.deps, &this.workspace, &profile, window, cx);
                        }
                    }
                }
            });
        })
        .detach();
    }

    /// What the vault does with the connection's password before it is saved: a typed one
    /// becomes the new password of the chosen record (every server it signs in to takes it)
    /// or of a new one; a chosen saved password gains the address when the connection is new
    /// to it. Resolves to the record the connection names; none when nothing changes.
    fn kept_password(
        &self,
        profile: &Profile,
        original: Option<&Profile>,
        cx: &App,
    ) -> Option<BoxFuture<'static, Result<CredentialId, PasswordNotKept>>> {
        let passwords = self.deps.inputs().passwords();
        let target = profile.target.clone();
        if let Some(password) = self.authentication.typed_password(cx) {
            let kept = passwords.keep(profile.credential, profile.name.clone(), target, password);
            return Some(kept);
        }
        let chosen = profile.credential?;
        let unchanged = original.is_some_and(|original| {
            original.credential == Some(chosen) && original.target == profile.target
        });
        if unchanged || !matches!(profile.auth, Auth::Auto | Auth::Password) {
            return None;
        }
        let attached = passwords.attach(chosen, target);
        Some(Box::pin(async move { attached.await.map(|()| chosen) }))
    }

    fn validated_profile(&self, cx: &App) -> Result<Profile, FormError> {
        let mut fields = self.fields(cx);
        fields.options = self
            .options
            .read(cx)
            .options(cx)
            .map_err(|error| FormError::new(ValidationField::Session, error.to_string()))?;
        let profile = build_profile(
            self.edit.id(),
            &fields,
            self.authentication.kind(),
            self.deps.inputs().defaults().user.as_deref(),
            self.deps.inputs().defaults().home.as_deref(),
        )?;
        // The unsaved edit takes part in the check in place of the stored profile.
        resolve_jump_route(self.deps.connections().read(cx).profiles(cx), &profile)
            .map_err(|error| FormError::new(ValidationField::JumpHosts, error.to_string()))?;
        Ok(profile)
    }

    fn set_auth(&mut self, auth: AuthKind, window: &mut Window, cx: &mut Context<Self>) {
        self.authentication.select(auth);
        self.error = None;
        match auth {
            AuthKind::Key => self
                .authentication
                .key_path()
                .update(cx, |input, cx| input.focus(window, cx)),
            AuthKind::VaultKey => self.refresh_vault_keys(window, cx),
            AuthKind::Auto | AuthKind::Password => {}
        }
        cx.notify();
    }

    fn refresh_vault_keys(&self, window: &mut Window, cx: &mut Context<Self>) {
        self.authentication
            .vault_key()
            .update(cx, |field, cx| field.refresh(window, cx));
    }

    /// What a vault key operation came to: a chosen key signs the connection
    /// in, a failure is the error the editor shows.
    fn on_vault_key(&mut self, event: &VaultKeyEvent, cx: &mut Context<Self>) {
        match event {
            VaultKeyEvent::Chosen => {
                self.authentication.select(AuthKind::VaultKey);
                self.error = None;
            }
            VaultKeyEvent::PassphraseAsked => self.scroll.scroll_to_bottom(),
            VaultKeyEvent::Failed(message) => self.error = Some(message.clone().into()),
        }
        cx.notify();
    }

    /// The name a key created or imported here gets when none is typed.
    fn key_label(&self, cx: &App) -> String {
        let (metadata, endpoint) = self.connection.snapshot(cx);
        [metadata.name, endpoint.host]
            .into_iter()
            .map(|text| text.trim().to_owned())
            .find(|text| !text.is_empty())
            .unwrap_or_else(|| "SSH key".to_owned())
    }

    fn create_vault_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let label = self.key_label(cx);
        self.error = None;
        self.authentication
            .vault_key()
            .update(cx, |field, cx| field.create(&label, window, cx));
        cx.notify();
    }

    /// Stores the key file named in the editor in the vault. Both "Import"
    /// and "Move to vault" end with the connection using the stored copy.
    fn import_vault_key(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let typed = self.authentication.snapshot(cx).key_path;
        let typed = typed.trim();
        if typed.is_empty() {
            self.show_validation(
                FormError::new(
                    ValidationField::Key,
                    "Enter the path of the key file to import.",
                ),
                window,
                cx,
            );
            return;
        }
        let path = expand_home(typed, self.deps.inputs().defaults().home.as_deref());
        let label = self.key_label(cx);
        self.error = None;
        self.authentication
            .vault_key()
            .update(cx, |field, cx| field.import(&label, path, window, cx));
        cx.notify();
    }

    fn show_validation(&mut self, error: FormError, window: &mut Window, cx: &mut Context<Self>) {
        let section = match error.field {
            ValidationField::Key => EditorSection::Authentication,
            ValidationField::Arguments | ValidationField::Environment | ValidationField::Launch => {
                EditorSection::Launch
            }
            ValidationField::Session => EditorSection::Session,
            ValidationField::JumpHosts => EditorSection::JumpHosts,
            _ => EditorSection::Connection,
        };
        self.select_section(section, window, cx);
        let input = match error.field {
            ValidationField::Host => Some(self.connection.host()),
            ValidationField::Port => Some(self.connection.port()),
            ValidationField::User => Some(self.connection.user()),
            ValidationField::Key => Some(self.authentication.key_path()),
            ValidationField::Arguments => Some(&self.launch.inputs()[1]),
            ValidationField::Environment => Some(&self.launch.inputs()[3]),
            ValidationField::Launch => Some(&self.launch.inputs()[0]),
            ValidationField::IconColor => Some(self.appearance.color()),
            ValidationField::Country => Some(self.appearance.country()),
            ValidationField::JumpHosts => Some(self.jump_hosts.address()),
            _ => None,
        };
        let focus = input
            .map(|input| input.read(cx).focus_handle(cx))
            .or_else(|| match error.field {
                ValidationField::Description => {
                    Some(self.connection.description().read(cx).focus_handle(cx))
                }
                ValidationField::Notes => Some(self.connection.notes().read(cx).focus_handle(cx)),
                _ => None,
            });
        if let Some(focus) = focus {
            self.focus_after_render(section, focus, window, cx);
        }
        self.error = Some(error.message.into());
    }
}

impl Focusable for ConnectionEditor {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        let first = if self.edit.editing() {
            self.connection.name()
        } else {
            self.connection.host()
        };
        first.read(cx).focus_handle(cx)
    }
}

struct EditorFooter {
    editor: Entity<ConnectionEditor>,
    _subscription: Subscription,
}
impl Render for EditorFooter {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.editor
            .update(cx, |editor, cx| editor.render_footer(cx))
    }
}
impl ConnectionEditor {
    fn render_footer(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let danger = cx.theme().danger;
        v_flex().id("editor-footer").gap_2()
            .when_some(self.error.clone(), |form, error| {
                form.child(div().text_sm().text_color(danger).child(error))
                    .when(self.edit.original().is_some(), |form| form.child(
                        Button::new("editor-reload-current").small().ghost().label("Reload connection").disabled(self.edit.pending())
                            .tooltip("Discard this draft and load the current saved connection")
                            .on_click(cx.listener(|this, _, window, cx| {
                                if this.edit.pending() || this.edit.is_dismissed() { return; }
                                let latest = this.deps.connections().read(cx).profiles(cx).get(this.edit.id()).cloned();
                                if let Some(profile) = latest {
                                    this.edit.dismiss();
                                    let workspace = this.workspace.clone();
                                    let installed = this.deps.clone();
                                    window.close_dialog(cx);
                                    // Finish dismissal before mounting the replacement and focusing its input.
                                    window.defer(cx, move |window, cx| open_editor(installed, Some(profile), workspace, window, cx));
                                }
                                else { this.error = Some("This connection was deleted. Close the editor to create a new connection.".into()); cx.notify(); }
                            }))
                    ))
            })
            .child(
                h_flex()
                    .justify_end()
                    .gap_2()
                    .pt_1()
                    .child(
                        Button::new("editor-cancel")
                            .ghost()
                            .label("Cancel")
                            .on_click(cx.listener(|this, _, window, cx| {
                                this.edit.dismiss();
                                window.close_dialog(cx);
                            })),
                    )
                    .child(
                        Button::new("editor-save").label(if self.edit.pending() { "Saving…" } else { "Save" }).disabled(self.edit.pending()).on_click(
                            cx.listener(|this, _, window, cx| this.save(false, window, cx)),
                        ),
                    )
                    .child(
                        Button::new("editor-save-connect")
                            .disabled(self.edit.pending())
                            .primary()
                            .label(if self.edit.editing() {
                                "Save and Connect"
                            } else {
                                "Connect"
                            })
                            .font_semibold()
                            .on_click(
                                cx.listener(|this, _, window, cx| this.save(true, window, cx)),
                            ),
                    ),
            )
    }
    fn select_section(
        &mut self,
        section: EditorSection,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.section = section;
        let focus = match section {
            EditorSection::Connection => self.focus_handle(cx),
            EditorSection::Authentication => self.authentication.first_input(cx).map_or_else(
                || self.focus.clone(),
                |input| input.read(cx).focus_handle(cx),
            ),
            EditorSection::JumpHosts => self.jump_hosts.address().read(cx).focus_handle(cx),
            EditorSection::Session => self.options.read(cx).focus_handle(cx),
            EditorSection::Launch if self.launch.overridden() => {
                self.launch.inputs()[0].read(cx).focus_handle(cx)
            }
            EditorSection::Launch => self.focus.clone(),
        };
        // Mount the new section before moving focus into its native field.
        self.focus_after_render(section, focus, window, cx);
        cx.notify();
    }

    fn focus_after_render(
        &self,
        section: EditorSection,
        focus: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let editor = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let still_open = editor.upgrade().is_some_and(|editor| {
                let editor = editor.read(cx);
                editor.section == section && !editor.edit.is_dismissed()
            });
            if still_open {
                window.focus(&focus, cx);
            }
        });
    }
}
#[cfg(test)]
mod tests;
