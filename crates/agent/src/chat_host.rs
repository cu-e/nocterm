//! Explicit immutable host collaborators retained by each panel.
use crate::chat_deps::ChatDeps;
use gpui_kit::WeakEntity;
use nocterm_workspace::{ProjectSurfaceReceipt, Workspace};
use std::rc::Rc;
#[derive(Clone)]
pub(crate) struct ChatHost {
    workspace: WeakEntity<Workspace>,
    deps: ChatDeps,
    installed: crate::Installed,
    source: ProjectSurfaceReceipt,
}
#[derive(Debug, thiserror::Error)]
pub(crate) enum ChatHostError {
    #[error("The account source is not available for a new chat action")]
    Account(#[from] nocterm_ai::storage::AgentStorageError),
    #[error("The originating root window no longer matches this chat host.")]
    WindowMismatch,
}
impl ChatHost {
    pub(crate) fn new(
        workspace: WeakEntity<Workspace>,
        installed: crate::Installed,
        source: ProjectSurfaceReceipt,
        cx: &gpui_kit::App,
    ) -> Result<Self, ChatHostError> {
        if source.window().workspace_id() != workspace.entity_id() {
            return Err(ChatHostError::WindowMismatch);
        }
        let runtime = installed
            .capture_runtime()
            .unwrap_or_else(|_| installed.runtime().unavailable_account())
            .for_scope(installed.history_context(source.context(), cx));
        let seat = Rc::new(
            crate::workspace_seat::WorkspaceSeat::new(workspace.clone(), source)
                .with_runtime(runtime.clone()),
        );
        let sign_in = installed.auth().map(|opener| {
            Rc::new(crate::workspace_sign_in::WorkspaceSignIn::new(
                opener,
                workspace.clone(),
            )) as Rc<dyn crate::sign_in::SignInTerminal>
        });
        Ok(Self {
            deps: ChatDeps::new(
                runtime,
                installed.agents().clone(),
                installed.settings().clone(),
                installed.metadata(),
                seat,
                sign_in,
            ),
            workspace,
            installed,
            source,
        })
    }
    pub(crate) fn source(&self) -> ProjectSurfaceReceipt {
        self.source
    }
    /// The hub agents this window offers, if the application has hubs.
    pub(crate) fn hub_agents(&self) -> Option<&crate::HubAgentsAccess> {
        self.installed.hub_agents()
    }

    /// The agents the window's new-chat menu offers: the local ones, and in a hub window also
    /// that hub's agents.
    pub(crate) fn window_agents(&self, cx: &gpui_kit::App) -> nocterm_ai::AvailableAgents {
        let hub = self.hub_agents().and_then(|access| access.hub());
        self.agents().available(cx).offered_in(hub)
    }

    pub(crate) fn deps_for_source(
        &self,
        source: ProjectSurfaceReceipt,
        cx: &gpui_kit::App,
    ) -> Result<ChatDeps, ChatHostError> {
        if source.window().workspace_id() != self.workspace.entity_id() {
            return Err(ChatHostError::WindowMismatch);
        }
        let runtime = self
            .installed
            .capture_runtime()?
            .for_scope(self.installed.history_context(source.context(), cx));
        Ok(ChatDeps::new(
            runtime.clone(),
            self.installed.agents().clone(),
            self.installed.settings().clone(),
            self.installed.metadata(),
            Rc::new(
                crate::workspace_seat::WorkspaceSeat::new(self.workspace.clone(), source)
                    .with_runtime(runtime),
            ),
            self.deps.sign_in().cloned(),
        ))
    }
    /// The panel's workspace; chats use the seat in [`Self::deps`].
    pub(crate) fn workspace(&self) -> &WeakEntity<Workspace> {
        &self.workspace
    }
    /// What the panel's chats receive.
    pub(crate) fn deps(&self) -> &ChatDeps {
        &self.deps
    }
    pub(crate) fn sign_in(&self) -> Option<&Rc<dyn crate::sign_in::SignInTerminal>> {
        self.deps.sign_in()
    }
    pub(crate) fn runtime(&self) -> &crate::runtime::RuntimeHandle {
        self.deps.runtime()
    }
    pub(crate) fn agents(&self) -> &nocterm_agent_directory::AgentsHandle {
        self.deps.agents()
    }
    pub(crate) fn settings(&self) -> &nocterm_store::SettingsHandle {
        self.deps.settings()
    }
    pub(crate) fn images(&self) -> &crate::ImageDeps {
        self.installed.images()
    }
    pub(crate) fn layout(&self) -> &nocterm_ui::LayoutHandle {
        self.installed.layout()
    }
    pub(crate) fn timestamp(&self) -> u64 {
        self.deps.timestamp()
    }
}
