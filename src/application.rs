//! Process-wide actions share services, while each window owns its Workspace.

use std::path::PathBuf;

use gpui_kit::{
    AnyWindowHandle, App, Entity,
    base::Root,
    component::{WindowExt as _, button::Button, v_flex},
    prelude::*,
};
use nocterm_core::Paths;
use nocterm_store::SettingsHandle;
use nocterm_workspace::{
    About, CloseWindow, LogsDirectory, NewWindow, ProfilesDirectory, Quit, Workspace,
};

// release-please's authoritative version file, also used by packaging.
pub(crate) const VERSION: &str = include_str!("../version.txt");

pub(crate) fn register(
    paths: Paths,
    booted: crate::bootstrap::Booted,
    settings: SettingsHandle,
    cx: &mut App,
) {
    register_directory_actions(
        paths.config_dir().to_owned(),
        paths.state_dir().join("logs"),
        settings,
        open_directory,
        cx,
    );
    nocterm_workspace::command_palette::init(cx);
    cx.on_action(|_: &Quit, cx| cx.defer(request_quit));
    cx.on_action(move |_: &NewWindow, cx| {
        let booted = booted.clone();
        cx.defer(move |cx| {
            if let Err(error) = super::open_main_window(cx, &booted) {
                report_error(format!("Could not open a window: {error}"), cx);
            }
        });
    });
    cx.on_action(|_: &CloseWindow, cx| {
        if let Some(handle) = cx.active_window() {
            cx.defer(move |cx| {
                let workspace = window_workspace(handle, cx);
                let _ = handle.update(cx, |_, window, cx| {
                    let close = workspace.is_none_or(|workspace| {
                        workspace.update(cx, |workspace, cx| {
                            workspace.should_close_window(window, cx)
                        })
                    });
                    if close {
                        window.remove_window();
                    }
                });
            });
        }
    });
    cx.on_action(|_: &About, cx| {
        if let Some(handle) = cx.active_window() {
            cx.defer(move |cx| {
                let _ = handle.update(cx, |_, window, cx| {
                    window.open_dialog(cx, |dialog, _, _| {
                        dialog
                            .title("About Nocterm")
                            .child(
                                v_flex()
                                    .gap_2()
                                    .child(format!("Nocterm {}", VERSION.trim()))
                                    .child("An extensible SSH client.")
                                    .child("PolyForm Perimeter License 1.0.1"),
                            )
                            .footer(
                                Button::new("about-close")
                                    .label("Close")
                                    .on_click(|_, window, cx| window.close_dialog(cx)),
                            )
                    });
                });
            });
        }
    });
}

fn window_workspace(handle: AnyWindowHandle, cx: &App) -> Option<Entity<Workspace>> {
    handle
        .read::<Root, _, _>(cx, |root, cx| {
            root.read(cx).view().clone().downcast::<Workspace>().ok()
        })
        .ok()
        .flatten()
}

/// Read window roots only after action dispatch has released the active window.
fn request_quit(cx: &mut App) {
    let open = cx.windows().into_iter().find_map(|handle| {
        let workspace = window_workspace(handle, cx)?;
        workspace
            .read(cx)
            .needs_close_confirmation(cx)
            .then_some((handle, workspace))
    });
    let Some(open) = open else {
        cx.quit();
        return;
    };
    let (handle, workspace) = cx
        .active_window()
        .and_then(|handle| window_workspace(handle, cx).map(|workspace| (handle, workspace)))
        .unwrap_or(open);
    let _ = handle.update(cx, |_, window, cx| {
        window.activate_window();
        workspace.update(cx, |workspace, cx| {
            workspace.confirm_quit(window, cx, App::quit)
        });
    });
}

/// Composition seam shared by native actions and action-dispatch tests.
fn register_directory_actions(
    config: PathBuf,
    fallback_logs: PathBuf,
    settings: SettingsHandle,
    open: impl Fn(PathBuf, &mut App) + Clone + 'static,
    cx: &mut App,
) {
    let profiles = open.clone();
    cx.on_action(move |_: &ProfilesDirectory, cx| profiles(config.clone(), cx));
    cx.on_action(move |_: &LogsDirectory, cx| {
        let directory = settings
            .setting::<nocterm_session::LoggingOptions>(cx)
            .directory
            .clone()
            .unwrap_or_else(|| fallback_logs.clone());
        open(directory, cx);
    });
}

fn open_directory(directory: PathBuf, cx: &mut App) {
    let work = cx
        .background_executor()
        .spawn(async move { std::fs::create_dir_all(&directory).map(|()| directory) });
    cx.spawn(async move |cx| {
        let result = work.await;
        cx.update(|cx| match result {
            Ok(directory) => cx.open_with_system(&directory),
            Err(error) => report_error(format!("Could not open the directory: {error}"), cx),
        });
    })
    .detach();
}

pub(crate) fn report_error(message: String, cx: &mut App) {
    tracing::error!(%message);
    if let Some(handle) = cx.active_window() {
        cx.defer(move |cx| {
            let _ = handle.update(cx, |_, window, cx| {
                nocterm_ui::notice::error(window, cx, "application-error", "Application", message);
            });
        });
    }
}

#[cfg(test)]
mod tests;
