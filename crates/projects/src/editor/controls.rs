//! Literal metadata and one current source retain their checked creation identity.
use super::navigation::WizardStep;
use super::options::{WorkspaceDraftChanged, WorkspaceOptions};
use crate::{Installed, ProjectOpenError};
use gpui_kit::{
    App, AppContext as _, Entity, FocusHandle, Focusable as _, SharedString, Subscription, Window,
    base::TestSupportExt as _,
    component::{
        ActiveTheme as _, StyledExt as _,
        input::{Input, InputEvent, InputState, Textarea, TextareaState},
        v_flex,
    },
    div,
    prelude::*,
    px,
};
use nocterm_project_model::{
    ProjectDefinition, ProjectDraft, ProjectId, ProjectIdentity, ProjectSource, ProjectTarget,
    RootPath,
};
use nocterm_project_providers::ProjectSetupRequest;
use nocterm_ui::directory::{DirectoryRead, PathInput};
use nocterm_workspace_ports::ProjectCreationSource;
use std::rc::Rc;

pub(super) struct ProjectControls {
    original: Option<ProjectDefinition>,
    private_history: Option<bool>,
    metadata: ProjectMetadata,
    name: Entity<InputState>,
    ai_description: Entity<TextareaState>,
    path: Entity<InputState>,
    path_field: Option<Entity<PathInput>>,
    options: Option<Entity<WorkspaceOptions>>,
    source: Option<ProjectCreationSource>,
    server: SharedString,
}
struct ProjectMetadata {
    id: ProjectId,
    target: Option<ProjectTarget>,
    source: ProjectSource,
}
impl ProjectControls {
    pub(super) fn create(
        identity: ProjectIdentity,
        source: &ProjectCreationSource,
        installed: &Installed,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Project name"));
        let path = cx.new(|cx| InputState::new(window, cx));
        let options =
            cx.new(|cx| WorkspaceOptions::new(source.clone(), installed.clone(), window, cx));
        Self {
            original: None,
            private_history: None,
            metadata: ProjectMetadata {
                id: identity.id,
                target: None,
                source: ProjectSource::Manual,
            },
            name,
            ai_description: cx.new(|cx| TextareaState::new(window, cx)),
            path,
            path_field: None,
            options: Some(options),
            source: Some(source.clone()),
            server: source.parent().title().clone(),
        }
    }
    pub(super) fn edit(
        original: ProjectDefinition,
        reader: Option<std::sync::Arc<dyn DirectoryRead>>,
        window: &mut Window,
        cx: &mut App,
    ) -> Self {
        let server = crate::location::host(original.target())
            .map(|host| match host {
                nocterm_project_model::HostLocator::Local => "This computer".into(),
                nocterm_project_model::HostLocator::Ssh { target, .. }
                | nocterm_project_model::HostLocator::SshDirect { target, .. } => {
                    target.to_string().into()
                }
            })
            .unwrap_or_else(|| crate::location::label(original.target()).into());
        let name = cx.new(|cx| {
            let mut input = InputState::new(window, cx).placeholder("Project name");
            input.set_value(original.name(), window, cx);
            input
        });
        let path = cx.new(|cx| {
            let mut input = InputState::new(window, cx).placeholder("/srv/my-project");
            input.set_value(crate::location::label(original.target()), window, cx);
            input
        });
        let path_field = reader.map(|reader| {
            let base = reader.absolute(path.read(cx).value().as_ref());
            cx.new(|cx| {
                PathInput::field(path.clone(), base, reader, window, cx)
                    .configure_input(|input, _| input.id("input").aria_label("Project directory"))
            })
        });
        let ai_description = cx.new(|cx| {
            TextareaState::new(window, cx).default_value(original.ai_description().to_owned())
        });
        Self {
            metadata: ProjectMetadata {
                id: original.id(),
                target: Some(original.target().clone()),
                source: original.source().clone(),
            },
            private_history: original.private_chat_history(),
            original: Some(original),
            name,
            ai_description,
            path,
            path_field,
            options: None,
            source: None,
            server,
        }
    }
    pub(super) fn new_container(&self, cx: &App) -> bool {
        self.options
            .as_ref()
            .is_some_and(|options| options.read(cx).new_container())
    }
    pub(super) fn show_step(&self, step: WizardStep, cx: &mut App) {
        if let Some(options) = &self.options {
            options.update(cx, |options, cx| options.show_step(step, cx));
        }
    }
    pub(super) fn step_focus(&self, step: WizardStep, cx: &App) -> FocusHandle {
        if step == WizardStep::Project {
            self.name.focus_handle(cx)
        } else {
            self.options
                .as_ref()
                .map(|options| options.read(cx).focus(step, cx))
                .unwrap_or_else(|| self.focus(cx))
        }
    }
    pub(super) fn validate(
        &self,
        step: WizardStep,
        cx: &App,
    ) -> Result<(), (ProjectOpenError, FocusHandle)> {
        if step == WizardStep::Project {
            let target = ProjectTarget::HostFolder {
                host: self
                    .source
                    .as_ref()
                    .map(|source| source.parent().host().clone())
                    .unwrap_or(nocterm_project_model::HostLocator::Local),
                root: RootPath::parse("/").map_err(|error| (error.into(), self.focus(cx)))?,
            };
            self.candidate(0, Some(target), cx)
                .map_err(|error| (error, self.focus(cx)))?;
        }
        if let Some(options) = &self.options {
            options
                .read(cx)
                .validate(step, cx)
                .map_err(|(error, focus)| (error.into(), focus))?;
        }
        Ok(())
    }
    pub(super) fn server_header(&self, cx: &App) -> impl IntoElement + use<> {
        div()
            .id("project-form-server")
            .test_support()
            .w_full()
            .min_w_0()
            .truncate()
            .aria_label(self.server.clone())
            .text_sm()
            .text_color(cx.theme().muted_foreground)
            .child(self.server.clone())
    }
    pub(super) fn original(&self) -> Option<&ProjectDefinition> {
        self.original.as_ref()
    }
    pub(super) fn lock(&self, locked: bool, cx: &mut App) {
        if let Some(options) = &self.options {
            options.update(cx, |options, cx| options.lock(locked, cx));
        }
    }
    pub(super) fn cancel_inventory(&self, cx: &mut App) {
        if let Some(options) = &self.options {
            options.update(cx, WorkspaceOptions::cancel_inventory);
        }
    }
    pub(super) fn directory_check(
        &self,
        cx: &App,
    ) -> Option<(
        std::sync::Arc<dyn nocterm_explorer::directory::DirectoryRead>,
        nocterm_explorer::directory::Directory,
    )> {
        self.options.as_ref()?.read(cx).directory_check(cx)
    }
    pub(super) fn source(&self) -> Option<&ProjectCreationSource> {
        self.source.as_ref()
    }
    pub(super) fn focus(&self, cx: &App) -> FocusHandle {
        self.name.focus_handle(cx)
    }
    pub(super) fn observe(
        &self,
        cx: &mut App,
        changed: impl Fn(&mut App) + 'static,
    ) -> Vec<Subscription> {
        let changed = Rc::new(changed);
        let mut subscriptions: Vec<_> = [&self.name, &self.path]
            .into_iter()
            .map(|input| {
                let changed = changed.clone();
                cx.subscribe(input, move |_, event: &InputEvent, cx| {
                    if matches!(event, InputEvent::Change) {
                        changed(cx);
                    }
                })
            })
            .collect();
        let description_changed = changed.clone();
        subscriptions.push(
            cx.subscribe(&self.ai_description, move |_, event: &InputEvent, cx| {
                if matches!(event, InputEvent::Change) {
                    description_changed(cx);
                }
            }),
        );
        if let Some(options) = &self.options {
            subscriptions
                .push(cx.subscribe(options, move |_, _: &WorkspaceDraftChanged, cx| changed(cx)));
        }
        subscriptions
    }
    pub(super) fn setup_request(
        &self,
        cx: &App,
    ) -> Result<Option<ProjectSetupRequest>, ProjectOpenError> {
        self.options
            .as_ref()
            .map(|options| {
                options
                    .read(cx)
                    .request(self.metadata.id, cx)
                    .map_err(Into::into)
            })
            .transpose()
    }
    pub(super) fn candidate(
        &self,
        timestamp: u64,
        target: Option<ProjectTarget>,
        cx: &App,
    ) -> Result<ProjectDefinition, ProjectOpenError> {
        let target = match target {
            Some(target) => target,
            None => match self.metadata.target.as_ref() {
                Some(target) => {
                    crate::location::edit_root(target, self.path.read(cx).value().to_string())?
                }
                None => {
                    return Err(nocterm_project_providers::ProjectSetupError::InvalidInput(
                        "choose a workspace location",
                    )
                    .into());
                }
            },
        };
        Ok(ProjectDraft {
            id: self.metadata.id,
            name: self.name.read(cx).value().trim().to_owned(),
            ai_description: self.ai_description.read(cx).value().trim().to_owned(),
            private_chat_history: self.private_history,
            target,
            source: self.metadata.source.clone(),
            updated: timestamp,
        }
        .try_into()?)
    }
    pub(super) fn private_history(&self) -> Option<bool> {
        self.private_history
    }
    pub(super) fn set_private_history(&mut self, value: Option<bool>) {
        self.private_history = value
    }
    fn path_control(&self, pending: bool) -> gpui_kit::AnyElement {
        if !pending && let Some(field) = &self.path_field {
            return field.clone().into_any_element();
        }
        let unavailable = self
            .metadata
            .target
            .as_ref()
            .is_none_or(|target| crate::location::root(target).is_none());
        Input::new(&self.path)
            .disabled(pending || unavailable)
            .into_any_element()
    }

    pub(super) fn render(
        &self,
        pending: bool,
        step: WizardStep,
        cx: &App,
    ) -> impl IntoElement + use<> {
        let muted = cx.theme().muted_foreground;
        v_flex()
            .gap_3()
            .when(
                self.original.is_some() || step == WizardStep::Project,
                |form| {
                    form.child(
                        v_flex()
                            .gap_1()
                            .child(div().text_sm().font_medium().child("Name"))
                            .child(
                                div().id("project-name").test_support().child(
                                    Input::new(&self.name)
                                        .id("input")
                                        .aria_label("Workspace name")
                                        .disabled(pending),
                                ),
                            ),
                    )
                },
            )
            .when_some(self.options.clone(), |form, options| form.child(options))
            .when(self.options.is_none(), |form| {
                form.child(
                    v_flex()
                        .gap_1()
                        .child(div().text_sm().font_medium().child("Project directory"))
                        .child(
                            div()
                                .id("project-path")
                                .test_support()
                                .child(self.path_control(pending)),
                        ),
                )
            })
            .when(
                self.original.is_some() || step == WizardStep::Project,
                |form| {
                    form.child(
                        v_flex()
                            .gap_1()
                            .child(div().text_sm().font_medium().child("AI description"))
                            .child(
                                div().text_xs().text_color(muted).child(
                                    "Shared with AI agents in this workspace. Avoid secrets.",
                                ),
                            )
                            .child(
                                div().id("project-ai-description").test_support().child(
                                    Textarea::new(&self.ai_description)
                                        .h(px(96.))
                                        .aria_label("Workspace AI description")
                                        .disabled(pending),
                                ),
                            ),
                    )
                },
            )
    }
}
