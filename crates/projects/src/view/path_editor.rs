//! A literal workspace root draft lives only while the header is being edited.
//! Enter submits one checked edit. Focus loss discards only unsubmitted text.
use crate::{ProjectOpenError, location};
use gpui_kit::{
    App, Context, Entity, EventEmitter, Focusable as _, Subscription, Window,
    component::{
        ActiveTheme as _, Sizable as _,
        input::{self, Input, InputState, RopeExt as _},
    },
    div,
    prelude::*,
};
use nocterm_project_model::{ProjectDefinition, RootPath};
use nocterm_project_service::ProjectsHandle;

pub(super) struct PathEditor {
    expected: ProjectDefinition,
    projects: ProjectsHandle,
    input: Entity<InputState>,
    pending: bool,
    _blur: Subscription,
}

pub(super) struct Finished;
impl EventEmitter<Finished> for PathEditor {}

impl PathEditor {
    pub(super) fn new(
        expected: ProjectDefinition,
        root: RootPath,
        projects: ProjectsHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let input = cx.new(|cx| {
            let mut input = InputState::new(window, cx).default_value(String::from(root));
            let end = input.text().offset_to_position(input.text().len());
            input.set_cursor_position(end, window, cx);
            input
        });
        let blur = cx.on_blur(&input.focus_handle(cx), window, |this, _, cx| {
            if !this.pending {
                cx.emit(Finished);
            }
        });
        Self {
            expected,
            projects,
            input,
            pending: false,
            _blur: blur,
        }
    }

    pub(super) fn focused(&self, window: &Window, cx: &App) -> bool {
        self.input.focus_handle(cx).is_focused(window)
    }

    fn candidate(&self, cx: &App) -> Result<Option<ProjectDefinition>, ProjectOpenError> {
        let target = location::edit_root(
            self.expected.target(),
            self.input.read(cx).text().to_string(),
        )?;
        if &target == self.expected.target() {
            return Ok(None);
        }
        let mut draft = self.expected.to_draft();
        draft.target = target;
        draft.updated = self.projects.timestamp(cx)?;
        Ok(Some(draft.try_into()?))
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.pending {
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
        self.pending = true;
        cx.notify();
        cx.spawn_in(window, async move |this, cx| {
            let result = saved.await;
            let _ = this.update_in(cx, |this, window, cx| {
                if let Err(error) = result {
                    report(error.into(), window, cx);
                    if this.focused(window, cx) {
                        this.pending = false;
                        cx.notify();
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
                if !this.pending {
                    cx.emit(Finished);
                }
            }))
            .child(
                Input::new(&self.input)
                    .id("project-path-editor")
                    .aria_label("Workspace directory")
                    .xsmall()
                    .appearance(false)
                    .p_0()
                    .size_full()
                    .text_xs()
                    .text_color(cx.theme().primary)
                    .readonly(self.pending),
            )
    }
}
