//! A literal workspace root draft lives only while the header is being edited.
//! Enter submits one checked edit. Focus loss discards only unsubmitted text.
use crate::{ProjectOpenError, location};
use gpui_kit::{
    App, Context, Entity, EventEmitter, Focusable as _, Subscription, Window, component::input,
    div, prelude::*,
};
use nocterm_project_model::{HostLocator, ProjectDefinition, RootPath};
use nocterm_project_service::ProjectsHandle;
use nocterm_ui::directory::{Directory, DirectoryRead, NavigationMode, PathInput};

pub(super) struct PathEditor {
    expected: ProjectDefinition,
    projects: ProjectsHandle,
    input: Entity<PathInput>,
    _blur: Subscription,
}

pub(super) struct Finished;
impl EventEmitter<Finished> for PathEditor {}

impl PathEditor {
    pub(super) fn new(
        expected: ProjectDefinition,
        root: RootPath,
        reader: Option<std::sync::Arc<dyn DirectoryRead>>,
        projects: ProjectsHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let directory = match expected.host_folder() {
            Some((HostLocator::Local, _)) => Directory::Local(root.as_str().into()),
            _ => Directory::Remote(root.into()),
        };
        let input = cx.new(|cx| {
            PathInput::inline(
                "project-path-editor",
                "Workspace directory",
                directory,
                reader,
                window,
                cx,
            )
        });
        let blur = cx.on_blur(&input.focus_handle(cx), window, |this, _, cx| {
            if !this.input.read(cx).navigating() {
                cx.emit(Finished);
            }
        });
        Self {
            expected,
            projects,
            input,
            _blur: blur,
        }
    }

    pub(super) fn focused(&self, window: &Window, cx: &App) -> bool {
        self.input.focus_handle(cx).is_focused(window)
    }

    fn candidate(&self, cx: &App) -> Result<Option<ProjectDefinition>, ProjectOpenError> {
        let mut path = self.input.read(cx).draft(cx);
        // Completion leaves a separator to continue typing into the folder.
        // RootPath requires the normalized spelling when committing it.
        if path.len() > 1 && path.ends_with('/') {
            path.pop();
        }
        let target = location::edit_root(self.expected.target(), path)?;
        if &target == self.expected.target() {
            return Ok(None);
        }
        let mut draft = self.expected.to_draft();
        draft.target = target;
        draft.updated = self.projects.timestamp(cx)?;
        Ok(Some(draft.try_into()?))
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.input.read(cx).navigating() {
            return;
        }
        let candidate = match self.candidate(cx) {
            Ok(Some(candidate)) => candidate,
            Ok(None) => return cx.emit(Finished),
            Err(error) => return report(error, window, cx),
        };
        let saved = self
            .projects
            .save(candidate, Some(self.expected.clone()), cx);
        self.input.update(cx, |input, cx| {
            input.begin_navigation_with_mode(NavigationMode::KeepEditing, cx);
        });
        cx.spawn_in(window, async move |this, cx| {
            let result = saved.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Err(error) = result {
                    let focused = this.focused(window, cx);
                    if focused {
                        this.input.update(cx, |input, cx| {
                            input.navigation_failed(error.to_string(), cx)
                        });
                    }
                    report(error.into(), window, cx);
                    if focused {
                        return;
                    }
                }
                cx.emit(Finished);
            });
        })
        .detach();
    }
}

fn report(error: ProjectOpenError, window: &mut Window, cx: &mut App) {
    nocterm_ui::notice::error(
        window,
        cx,
        "project-root",
        "Could not change workspace directory",
        error.to_string(),
    );
}

impl Render for PathEditor {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .capture_action(cx.listener(|this, _: &input::Enter, window, cx| {
                cx.stop_propagation();
                this.submit(window, cx);
            }))
            .capture_action(cx.listener(|this, _: &input::Escape, _, cx| {
                cx.stop_propagation();
                if !this.input.read(cx).navigating() {
                    cx.emit(Finished);
                }
            }))
            .child(self.input.clone())
    }
}
