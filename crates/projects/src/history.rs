//! History policy changes use the same checked definition or settings writer
//! as other workspace edits. Only the agent runtime can retire and erase chats.
use crate::{Installed, ProjectOpenError};
use gpui_kit::{
    App, Task, Window,
    component::{
        WindowExt as _,
        button::{Button, ButtonVariants as _},
        dialog::DialogFooter,
    },
    prelude::*,
};
use nocterm_project_model::{ContextId, ProjectDefinition};
use nocterm_project_providers::WorkspacesSettings;
use nocterm_store::StoreError;
use std::rc::Rc;

type Completion = Task<Result<(), StoreError>>;
pub type HistoryPublication = Box<dyn FnOnce(&mut App) -> Completion>;
pub(crate) type ChangeHistory =
    Rc<dyn Fn(Vec<ContextId>, HistoryPublication, &mut App) -> Completion>;

type Checked = Task<Result<bool, StoreError>>;
pub(crate) type CheckHistory =
    Rc<dyn Fn(Vec<ContextId>, Option<HistoryPublication>, &mut App) -> Checked>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Consent {
    Unconfirmed,
    Checking,
    Confirmed,
}

pub(crate) fn default_enabled(installed: &Installed, cx: &App) -> bool {
    installed
        .settings()
        .setting::<WorkspacesSettings>(cx)
        .private_chat_history
}

pub(crate) fn confirm(
    description: String,
    action: &'static str,
    window: &mut Window,
    cx: &mut App,
    apply: impl Fn(&mut Window, &mut App) + 'static,
) {
    let apply = Rc::new(apply);
    window.open_alert_dialog(cx, move |alert, _, _| {
        let apply = apply.clone();
        alert
            .title("Turn off private AI history?")
            .description(description.clone())
            .on_ok(|_, _, _| false)
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("cancel-history-change")
                            .label("Cancel")
                            .on_click(|_, window, cx| window.close_dialog(cx)),
                    )
                    .child(
                        Button::new("confirm-history-change")
                            .danger()
                            .label(action)
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                apply(window, cx);
                            }),
                    ),
            )
    });
}

pub(crate) fn inherited(installed: &Installed, cx: &App) -> Vec<ContextId> {
    installed
        .catalog(cx)
        .iter()
        .filter(|project| project.private_chat_history().is_none())
        .map(|project| ContextId::Project(project.id()))
        .collect()
}

#[derive(Debug, thiserror::Error)]
enum HistoryError {
    #[error("Workspace settings changed. Review them and try again.")]
    Changed,
    #[error("The chat history service is unavailable.")]
    Unavailable,
}

fn change(
    installed: &Installed,
    targets: Vec<ContextId>,
    consent: Consent,
    publish: HistoryPublication,
    cx: &mut App,
) -> Checked {
    if !targets.is_empty() && consent != Consent::Confirmed {
        let Some(check) = installed.empty_history_check() else {
            return Task::ready(Ok(false));
        };
        return check(targets, Some(publish), cx);
    }
    let Some(change) = installed.history_change() else {
        return Task::ready(Err(StoreError::edit(HistoryError::Unavailable)));
    };
    let saved = change(targets, publish, cx);
    cx.spawn(async move |_| saved.await.map(|()| true))
}

pub(crate) fn change_default(
    installed: &Installed,
    enabled: bool,
    targets: Vec<ContextId>,
    consent: Consent,
    cx: &mut App,
) -> Checked {
    let source = installed.clone();
    let expected = targets.clone();
    let current = move |cx: &App| {
        default_enabled(&source, cx) != enabled && (enabled || expected == inherited(&source, cx))
    };
    if !current(cx) {
        return Task::ready(Err(StoreError::edit(HistoryError::Changed)));
    }
    let settings = installed.settings().clone();
    change(
        installed,
        targets,
        consent,
        Box::new(move |cx| {
            if !current(cx) {
                return Task::ready(Err(StoreError::edit(HistoryError::Changed)));
            }
            let saved = settings.update::<WorkspacesSettings>(cx, move |settings| {
                settings.private_chat_history = enabled;
            });
            cx.spawn(async move |_| saved.await.map(|_| ()))
        }),
        cx,
    )
}

pub(crate) fn save_definition(
    installed: &Installed,
    project: ProjectDefinition,
    expected: Option<ProjectDefinition>,
    default: bool,
    consent: Consent,
    cx: &mut App,
) -> Task<Result<(), ProjectOpenError>> {
    let model = installed.model().clone();
    let Some(original) = expected
        .as_ref()
        .filter(|old| old.private_chat_history() != project.private_chat_history())
    else {
        let task = model.save(project, expected, cx);
        return cx.spawn(async move |_| task.await.map(|_| ()).map_err(Into::into));
    };
    if model.catalog(cx).get(project.id()) != Some(original)
        || default != default_enabled(installed, cx)
    {
        return Task::ready(Err(StoreError::edit(HistoryError::Changed).into()));
    }
    let erase = original.private_chat_history().unwrap_or(default)
        && !project.private_chat_history().unwrap_or(default);
    let targets = erase
        .then_some(ContextId::Project(project.id()))
        .into_iter()
        .collect();
    let task = change(
        installed,
        targets,
        consent,
        Box::new(move |cx| {
            let saved = model.save(project, expected, cx);
            cx.spawn(async move |_| saved.await.map(|_| ()).map_err(StoreError::edit))
        }),
        cx,
    );
    cx.spawn(async move |_| {
        if task.await? {
            Ok(())
        } else {
            Err(ProjectOpenError::HistoryNeedsConfirmation)
        }
    })
}
