//! Foreground opens from the main tab strip. The window and its settings
//! page share the same installation. Only saved choices need a durable key.
use crate::{
    Installed,
    session_intents::{record_use, report_route_error, spec_for_profile, spec_for_recent},
};
use gpui_kit::{App, Context, Window};
use nocterm_connections_model::{jump_route::JumpRouteError, profiles::Profile};
use nocterm_store::SettingsHandle;
use nocterm_workspace::{
    SessionSpec, Workspace,
    tab_settings::{TabAction, TabSettings},
};
use std::rc::Rc;

mod settings;
#[cfg(test)]
mod tests;

#[derive(Clone)]
pub struct TabBar {
    installed: Option<Installed>,
    account: Option<Rc<dyn Fn() -> Option<String>>>,
}

impl TabBar {
    pub fn local(installed: Option<Installed>) -> Self {
        Self {
            installed,
            account: None,
        }
    }

    /// The callback supplies the current account's opaque partition key,
    /// or None when this hub window has no usable account.
    pub fn hub(installed: Installed, account: impl Fn() -> Option<String> + 'static) -> Self {
        Self {
            installed: Some(installed),
            account: Some(Rc::new(account)),
        }
    }

    pub fn settings_page(&self) -> nocterm_ui::SettingsPageSpec {
        settings::page(self.clone())
    }

    pub fn register(&self, workspace: &mut Workspace, settings: SettingsHandle) {
        let bar = self.clone();
        workspace.set_tab_bar_opener(move |workspace, window, cx| {
            let choice = settings.setting::<TabSettings>(cx).clone();
            bar.open(workspace, &choice, window, cx);
        });
    }

    fn selected<'a>(&'a self, settings: &TabSettings, cx: &'a App) -> Option<&'a Profile> {
        let id = settings.profile.as_deref()?;
        let account = match &self.account {
            Some(current) => Some(current()?),
            None => None,
        };
        if settings.account != account {
            return None;
        }
        let profiles = self.installed.as_ref()?.connections().read(cx).profiles(cx);
        profiles.get_by_canonical_id(id)
    }

    fn open(
        &self,
        workspace: &mut Workspace,
        choice: &TabSettings,
        window: &mut Window,
        cx: &mut Context<Workspace>,
    ) {
        let spec = match choice.double_click {
            TabAction::Local => return workspace.new_local_tab(window, cx),
            TabAction::Active => {
                let Some(item) = workspace.active_item(cx) else {
                    return;
                };
                if let Some(terminal) = item.terminal_capabilities(cx) {
                    let Some(info) = terminal.state().info(cx) else {
                        return;
                    };
                    if info.local {
                        return workspace.new_local_tab(window, cx);
                    }
                    if !info.source_current {
                        return workspace.show_new_tab_menu(true, cx);
                    }
                }
                // Never reconstruct the active route by title or host: even two
                // profiles for one host may use different bastions and keys.
                item.session_spec(cx).map(Ok)
            }
            TabAction::Last | TabAction::Saved => self.lookup(choice, cx),
        };
        match spec {
            Some(Ok(spec)) => {
                if let Some(installed) = &self.installed {
                    let profile = spec.profile.as_deref().and_then(|id| id.parse().ok());
                    installed.connections().update(cx, |store, cx| {
                        record_use(store, &spec, profile, cx);
                    });
                }
                workspace.open_session(spec, window, cx);
            }
            Some(Err(error)) => report_route_error(&error, window, cx),
            None => {
                if choice.double_click == TabAction::Saved || self.installed.is_none() {
                    nocterm_ui::notice::error(
                        window,
                        cx,
                        "tab-connection",
                        "Connection unavailable",
                        "Choose a connection in Settings → Tabs.",
                    );
                }
                workspace.show_new_tab_menu(true, cx);
            }
        }
    }

    fn lookup(
        &self,
        choice: &TabSettings,
        cx: &App,
    ) -> Option<Result<SessionSpec, JumpRouteError>> {
        let installed = self.installed.as_ref()?;
        let store = installed.connections().read(cx);
        let profiles = store.profiles(cx);
        if choice.double_click == TabAction::Saved {
            let profile = self.selected(choice, cx)?;
            return Some(spec_for_profile(profile, profiles));
        }
        if let Some(current) = &self.account {
            current()?;
        }
        let recent = store.recents(cx).iter().next()?;
        // Never reinterpret a missing saved route as a direct quick connection.
        if let Some(id) = recent.profile {
            return Some(spec_for_profile(profiles.get(id)?, profiles));
        }
        Some(spec_for_recent(installed, recent, cx))
    }
}
