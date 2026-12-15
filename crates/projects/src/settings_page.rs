//! Workspace defaults edit the original installed settings through shared checked text receipts.
use crate::history::{self, Consent};
use gpui_kit::component::{Disableable as _, switch::Switch};
use gpui_kit::{App, AppContext as _, Context, FocusHandle, Focusable, Window, prelude::*};
use nocterm_project_model::RootPath;
use nocterm_project_providers::WorkspacesSettings;
use nocterm_ui::{FieldPresentation, SettingsPage, SettingsPageSpec, SettingsTextField, form};

pub(super) struct WorkspacesPage {
    installed: crate::Installed,
    pending: bool,
    _observation: gpui_kit::Subscription,
    directory: FieldPresentation,
}
impl WorkspacesPage {
    pub(super) fn new(
        installed: crate::Installed,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settings = installed.settings().clone();
        let weak = cx.weak_entity();
        let observation = settings.observe_section::<WorkspacesSettings>(cx, move |cx| {
            let _ = weak.update(cx, |_, cx| cx.notify());
        });
        let field = SettingsTextField::new(
            settings,
            "workspace-default-directory",
            |document| {
                document
                    .get::<WorkspacesSettings>()
                    .container_directory
                    .clone()
            },
            |document, text| {
                let root = RootPath::parse(text).map_err(nocterm_store::StoreError::edit)?;
                document.set(WorkspacesSettings {
                    container_directory: root.as_str().to_owned(),
                    ..document.get::<WorkspacesSettings>().clone()
                });
                Ok(())
            },
            window,
            cx,
        );
        Self {
            installed,
            pending: false,
            _observation: observation,
            directory: FieldPresentation::new(field, window, cx),
        }
    }
    fn toggle(&mut self, enabled: bool, window: &mut Window, cx: &mut Context<Self>) {
        if enabled {
            self.apply(true, Vec::new(), Consent::Unconfirmed, window, cx);
            return;
        }
        let targets = history::inherited(&self.installed, cx);
        if !targets.is_empty() && self.installed.empty_history_check().is_none() {
            self.confirm(targets, window, cx);
        } else {
            self.apply(false, targets, Consent::Unconfirmed, window, cx);
        }
    }
    fn confirm(
        &self,
        targets: Vec<nocterm_project_model::ContextId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let page = cx.weak_entity();
        history::confirm(
            format!(
                "This will stop and permanently delete private AI chats on this device for {} workspaces using the default, including temporary ones. They will use shared history. Overrides and chats on the hub are unchanged.",
                targets.len()
            ),
            "Delete chats and turn off",
            window,
            cx,
            move |window, cx| {
                let _ = page.update(cx, |page, cx| {
                    page.apply(false, targets.clone(), Consent::Confirmed, window, cx)
                });
            },
        );
    }
    fn apply(
        &mut self,
        enabled: bool,
        targets: Vec<nocterm_project_model::ContextId>,
        consent: Consent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pending {
            return;
        }
        self.pending = true;
        cx.notify();
        let saved = history::change_default(&self.installed, enabled, targets.clone(), consent, cx);
        cx.spawn_in(window, async move |page, cx| {
            let result = saved.await;
            let _ = page.update_in(cx, |page, window, cx| {
                page.pending = false;
                match result {
                    Ok(true) => {}
                    Ok(false) => page.confirm(targets, window, cx),
                    Err(error) => nocterm_ui::notice::error(
                        window,
                        cx,
                        "workspace-history",
                        "Could not change AI history",
                        error.to_string(),
                    ),
                }
                cx.notify();
            });
        })
        .detach();
    }
}
impl Focusable for WorkspacesPage {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.directory.field().focus_handle(cx)
    }
}
impl SettingsPage for WorkspacesPage {
    fn flush(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.directory.field().flush(window, cx);
    }
    fn on_deactivate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.directory.field().deactivate(window, cx);
    }
    fn on_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.directory.field().flush_for_close(window, cx);
    }
}
impl Render for WorkspacesPage {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        gpui_kit::component::v_flex().w_full()
            .child(form::page_header("Workspaces", None, cx))
            .child(form::section("AI chats", [form::row(
                "Private chat history",
                "Keep AI chats separate for each workspace, including temporary ones. Individual workspaces can override this default.",
                Switch::new("workspaces.private_chat_history").accessibility_label("Private AI chat history")
                    .checked(history::default_enabled(&self.installed, cx))
                    .disabled(self.pending)
                    .on_change(cx.listener(|page, value: &bool, window, cx| page.toggle(*value, window, cx))),
                cx,
            )], cx))
            .child(form::section("Container defaults", [form::stacked_row(
                "Project directory",
                "Used when the directory is left empty for a new or existing container. Applies to future workspace drafts.",
                self.directory.field().input(), self.directory.field().error(cx), cx,
            )], cx))
    }
}
pub fn settings_page(installed: &crate::Installed) -> SettingsPageSpec {
    let installed = installed.clone();
    SettingsPageSpec::new("workspaces", "Workspaces", move |window, cx| {
        cx.new(|cx| WorkspacesPage::new(installed.clone(), window, cx))
    })
    .with_icon(nocterm_ui::IconName::Folder)
}
