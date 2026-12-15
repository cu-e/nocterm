//! Original runtime, policy and host capabilities shared by every agent window.
use crate::{AgentServices, ImageDeps, TerminalAuthOpener, runtime};
use gpui_kit::{App, Subscription};
use nocterm_agent_directory::AgentsHandle;
use nocterm_store::{SettingsHandle, ShutdownCoordinator, StoreError};
use nocterm_ui::{LayoutHandle, UiReady};
use std::{rc::Rc, sync::Arc};
mod source;
use crate::hub_access::HubAgentsAccess;
use nocterm_project_model::{ContextId, ProjectId};
use source::SourceBinding;
type PrivateHistory = Rc<dyn Fn(ProjectId, &App) -> bool>;
#[derive(Clone)]
pub struct Installed {
    inner: Rc<Installation>,
    private_history: PrivateHistory,
    source: SourceBinding,
    hubs: Option<HubAgentsAccess>,
}
struct Installation {
    agents: AgentsHandle,
    settings: SettingsHandle,
    metadata: Arc<dyn nocterm_ai::metadata::ChatMetadataSource>,
    images: ImageDeps,
    layout: LayoutHandle,
    auth: Option<TerminalAuthOpener>,
    _settings_observation: Subscription,
}
impl Installed {
    pub fn with_private_history(
        mut self,
        private: impl Fn(ProjectId, &App) -> bool + 'static,
    ) -> Self {
        self.private_history = Rc::new(private);
        self
    }
    pub(crate) fn history_context(&self, surface: ContextId, cx: &App) -> ContextId {
        match surface {
            ContextId::Project(id) if !(self.private_history)(id, cx) => ContextId::General,
            _ => surface,
        }
    }
    pub fn runtime(&self) -> &runtime::RuntimeHandle {
        self.source.runtime()
    }
    pub fn for_environment(
        &self,
        access: nocterm_ai::local_environment::LocalEnvironmentAccess,
    ) -> Result<Self, nocterm_ai::storage::AgentStorageError> {
        Ok(Self {
            inner: self.inner.clone(),
            private_history: self.private_history.clone(),
            hubs: self.hubs.clone(),
            source: SourceBinding::fixed(self.runtime().for_environment(access)?),
        })
    }
    /// A hub window without an authenticated capture provider has no Local environment.
    pub fn unavailable_account(&self) -> Self {
        Self {
            inner: self.inner.clone(),
            private_history: self.private_history.clone(),
            hubs: self.hubs.clone(),
            source: SourceBinding::fixed(self.runtime().unavailable_account()),
        }
    }
    pub fn with_account_source(
        &self,
        factory: Arc<dyn nocterm_hubs_model::source_identity::LocalAccountSourceFactory>,
    ) -> Self {
        Self {
            inner: self.inner.clone(),
            private_history: self.private_history.clone(),
            hubs: self.hubs.clone(),
            source: SourceBinding::account(self.runtime(), factory),
        }
    }
    /// A window of one hub offers that hub's agents beside the local ones, and lists its chats.
    pub fn for_hub_window(&self, hub: &nocterm_hubs_model::HubId) -> Self {
        Self {
            hubs: self.hubs.as_ref().map(|access| access.for_hub_window(hub)),
            ..self.clone()
        }
    }
    pub(crate) fn hub_agents(&self) -> Option<&HubAgentsAccess> {
        self.hubs.as_ref()
    }
    pub(crate) fn capture_runtime(
        &self,
    ) -> Result<runtime::RuntimeHandle, nocterm_ai::storage::AgentStorageError> {
        self.source.capture()
    }
    /// The agents available to start, for other surfaces such as settings.
    pub fn agents(&self) -> &AgentsHandle {
        &self.inner.agents
    }
    pub(crate) fn settings(&self) -> &SettingsHandle {
        &self.inner.settings
    }
    pub(crate) fn images(&self) -> &ImageDeps {
        &self.inner.images
    }
    pub(crate) fn layout(&self) -> &LayoutHandle {
        &self.inner.layout
    }
    pub(crate) fn auth(&self) -> Option<TerminalAuthOpener> {
        self.inner.auth.clone()
    }
    pub(crate) fn metadata(&self) -> Arc<dyn nocterm_ai::metadata::ChatMetadataSource> {
        self.inner.metadata.clone()
    }
}
pub(crate) fn install(
    services: AgentServices,
    images: ImageDeps,
    layout: LayoutHandle,
    ready: &UiReady,
    shutdown: &ShutdownCoordinator,
    hubs: Option<HubAgentsAccess>,
    cx: &mut App,
) -> (Installed, Result<(), StoreError>) {
    let settings = ready.settings().clone();
    let mut agents = AgentsHandle::new(services.catalog, settings.clone(), cx);
    if let Some(hubs) = &hubs {
        let service = hubs.agents().clone();
        agents = agents.with_hub_agents(Rc::new(move |cx| service.read(cx).launches()));
    }
    let runtime = runtime::RuntimeHandle::new(
        runtime::RuntimeServices {
            settings: settings.clone(),
            agents: agents.clone(),
            connector: services.connector,
            bridge: services.bridge,
            command_jobs: services.command_jobs,
            transfers: services.transfers,
            storage: services.storage,
            workdir_resolver: services.workdir_resolver,
            workdir: services.workdir,
            terminal_auth: services.terminal_auth.is_some(),
            private_dirs: services.private_dirs,
            shared_dirs: services.shared_dirs,
        },
        cx,
    );
    let observation = runtime.observe_settings(&settings, cx);
    let captured = runtime.clone();
    let registered = shutdown.register_capture(move |cx| captured.capture_shutdown(cx));
    (
        Installed {
            hubs,
            source: SourceBinding::fixed(runtime.clone()),
            private_history: Rc::new(|_, _| true),
            inner: Rc::new(Installation {
                agents,
                settings,
                metadata: services.metadata,
                images,
                layout,
                auth: services.terminal_auth,
                _settings_observation: observation,
            }),
        },
        registered,
    )
}
