//! Window-level close prompts and their app-wide settings.
use gpui_kit::{
    App, Context, FocusHandle, Focusable, Subscription, Window,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogFooter,
        switch::Switch,
        v_flex,
    },
    prelude::*,
};
use nocterm_settings::SettingsSection;
use nocterm_store::SettingsHandle;
use nocterm_ui::{IconName, SettingsPage, SettingsPageContext, SettingsPageSpec, form};
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use std::{
    cell::RefCell,
    rc::{Rc, Weak},
};

/// Ask before closing open sessions, including local terminals.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct CloseSettings {
    /// Ask before closing a workspace with open sessions.
    pub workspace: bool,
    /// Ask before closing a window or quitting Nocterm with open sessions.
    pub application: bool,
}
impl Default for CloseSettings {
    fn default() -> Self {
        Self {
            workspace: true,
            application: true,
        }
    }
}
impl SettingsSection for CloseSettings {
    const KEY: &'static str = "confirmations";
}

pub fn settings_page() -> SettingsPageSpec {
    SettingsPageSpec::contextual("confirmations", "Confirmations", |context, _, cx| {
        cx.new(|cx: &mut Context<ConfirmationsPage>| {
            context.settings().register::<CloseSettings>(cx);
            let weak = cx.weak_entity();
            let subscription = context
                .settings()
                .observe_section::<CloseSettings>(cx, move |cx| {
                    let _ = weak.update(cx, |_, cx| cx.notify());
                });
            ConfirmationsPage {
                context,
                focus: cx.focus_handle(),
                _subscription: subscription,
            }
        })
    })
    .with_icon(IconName::ShieldCheck)
}

struct ConfirmationsPage {
    context: SettingsPageContext,
    focus: FocusHandle,
    _subscription: Subscription,
}

impl Focusable for ConfirmationsPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl SettingsPage for ConfirmationsPage {}
impl Render for ConfirmationsPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = *self.context.settings().setting::<CloseSettings>(cx);
        let toggle =
            |id: &'static str, label: &'static str, checked, edit: fn(&mut CloseSettings, bool)| {
                Switch::new(id)
                    .accessibility_label(label)
                    .checked(checked)
                    .on_change(cx.listener(move |this, checked: &bool, _, cx| {
                        let checked = *checked;
                        let task = this
                            .context
                            .settings()
                            .update(cx, move |settings| edit(settings, checked));
                        this.context.feedback().report(task, cx);
                    }))
            };
        v_flex().w_full()
            .child(form::page_header("Confirmations", None, cx))
            .child(form::section("Open connections", [
                form::row(
                    "Close a workspace",
                    "Ask before closing a workspace with open connections or local terminals.",
                    toggle("confirmations.workspace", "Confirm workspace closure", settings.workspace, |s, value| s.workspace = value),
                    cx,
                ),
                form::row(
                    "Close a window or quit",
                    "Ask before closing a window with open sessions. Quitting checks all windows.",
                    toggle("confirmations.application", "Confirm closing a window or quitting", settings.application, |s, value| s.application = value),
                    cx,
                ),
            ], cx))
    }
}

pub(crate) enum CloseScope {
    Workspace,
    Tabs,
    Window,
    Application,
}

/// The dialog owns the request. Repeated close shortcuts cannot stack prompts, and
/// dismissing the dialog or replacing the window root drops the request.
pub(crate) struct ClosePrompts {
    settings: SettingsHandle,
    pending: RefCell<Weak<()>>,
}
impl ClosePrompts {
    pub(crate) fn new(settings: SettingsHandle, cx: &mut App) -> Self {
        settings.register::<CloseSettings>(cx);
        Self {
            settings,
            pending: RefCell::default(),
        }
    }

    pub(crate) fn settings(&self, cx: &App) -> CloseSettings {
        *self.settings.setting::<CloseSettings>(cx)
    }

    pub(crate) fn ask(
        &self,
        scope: CloseScope,
        window: &mut Window,
        cx: &mut App,
        close: impl Fn(&mut Window, &mut App) + 'static,
    ) {
        if self.pending.borrow().strong_count() > 0 {
            return;
        }
        let pending = Rc::new(());
        self.pending.replace(Rc::downgrade(&pending));
        let (title, action, message) = match scope {
            CloseScope::Workspace => (
                "Close workspace?",
                "Close workspace",
                "This workspace has open sessions. Closing it will disconnect them.",
            ),
            CloseScope::Tabs => (
                "Close tabs?",
                "Close tabs",
                "These tabs include a workspace with open sessions. Closing the tabs will disconnect them.",
            ),
            CloseScope::Window => (
                "Close window?",
                "Close window",
                "This window has open sessions. Closing it will disconnect them.",
            ),
            CloseScope::Application => (
                "Quit Nocterm?",
                "Quit",
                "You have open sessions. Quitting will disconnect them in all windows.",
            ),
        };
        let keep_window = matches!(scope, CloseScope::Workspace | CloseScope::Tabs);
        let close = Rc::new(close);
        window.open_alert_dialog(cx, move |alert, _, _| {
            let _keep_pending = &pending;
            let close = close.clone();
            alert
                .title(title)
                .description(message)
                // Enter and Escape both keep the user's terminals alive.
                .on_ok(|_, _, _| true)
                .footer(
                    DialogFooter::new()
                        .child(
                            Button::new("cancel-session-close")
                                .label("Cancel")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("confirm-session-close")
                                .danger()
                                .label(action)
                                .on_click(move |_, window, cx| {
                                    // Restoring focus on a closing window can reinstall
                                    // a terminal input handler on its platform window.
                                    if keep_window {
                                        window.close_dialog(cx);
                                    }
                                    close(window, cx);
                                }),
                        ),
                )
        });
    }
}
