//! A remote completion exists only while that launch field is focused. Capture
//! one original, live session of this profile. A reconnect drops the popup and
//! the read task instead of silently pointing a draft at another filesystem.
use super::{ConnectionEditor, PROGRAM};
use crate::editor::EditorSection;
use gpui_kit::{
    App, Context, Entity, Subscription, Window,
    component::{
        Sizable as _,
        input::{InputEvent, InputState},
    },
    prelude::*,
};
use nocterm_connections_model::draft::ProfileDraft;
use nocterm_session::{HostAddress, RemoteFs};
use nocterm_ui::directory::PathInput;
use nocterm_workspace::{
    ExpectedSession, TerminalCapabilities, TerminalStatus, Workspace, WorkspaceEvent,
};
use std::sync::Arc;

pub(super) struct RemoteCompletion {
    index: usize,
    path: Entity<PathInput>,
    _workspace: Subscription,
    _profiles: Subscription,
}

pub(super) fn bind(
    index: usize,
    input: &Entity<InputState>,
    window: &Window,
    cx: &mut Context<ConnectionEditor>,
) -> Subscription {
    cx.subscribe_in(
        input,
        window,
        move |editor, input, event, window, cx| match event {
            InputEvent::Focus => {
                if let Some(path) = RemoteCompletion::capture(index, input, editor, window, cx) {
                    editor.launch.completion = Some(path);
                    cx.notify();
                }
            }
            InputEvent::Blur
                if editor
                    .launch
                    .completion
                    .as_ref()
                    .is_some_and(|p| p.index == index) =>
            {
                editor.launch.completion = None;
                cx.notify();
            }
            _ => {}
        },
    )
}

impl RemoteCompletion {
    pub(super) fn for_input(&self, index: usize) -> Option<Entity<PathInput>> {
        (self.index == index).then(|| self.path.clone())
    }

    fn capture(
        index: usize,
        input: &Entity<InputState>,
        editor: &ConnectionEditor,
        window: &Window,
        cx: &mut Context<ConnectionEditor>,
    ) -> Option<Self> {
        let directories = editor.deps.inputs().directories()?;
        let workspace = editor.workspace.upgrade()?;
        let address = destination(editor, cx)?;
        let profile = editor.edit.id().to_string();
        let caps = find_session(workspace.read(cx), &profile, &address, cx)?;
        let (expected, fs) = filesystem(&caps, &profile, &address, cx)?;
        let reader = directories.remote(fs.clone());
        let id = match (index, editor.section) {
            (PROGRAM, _) => "editor-field-Remote executable",
            (_, EditorSection::Connection) => "editor-field-Starting directory",
            _ => "editor-field-Initial directory",
        };
        let path = cx.new(|cx| {
            let path = PathInput::field(input.clone(), None, reader, window, cx)
                .configure_input(move |input, _| input.id(id).small());
            if index == PROGRAM { path.files() } else { path }
        });
        let captured = address.clone();
        let profiles = cx.observe(editor.deps.connections(), move |editor, _, cx| {
            if destination(editor, cx).as_ref() != Some(&captured)
                && editor.launch.completion.take().is_some()
            {
                cx.notify();
            }
        });
        let workspace_events = cx.subscribe(&workspace, move |editor, _, event, cx| {
            if matches!(
                event,
                WorkspaceEvent::ItemsChanged
                    | WorkspaceEvent::ActiveSessionChanged
                    | WorkspaceEvent::ContextChanged
                    | WorkspaceEvent::SurfaceItemsChanged(_)
            ) && !filesystem(&caps, &profile, &address, cx)
                .is_some_and(|(current, source)| current == expected && Arc::ptr_eq(&source, &fs))
            {
                editor.launch.completion = None;
                cx.notify();
            }
        });
        Some(Self {
            index,
            path,
            _workspace: workspace_events,
            _profiles: profiles,
        })
    }
}

/// Ignore unrelated settings errors. An address or route edit, however, must
/// never take the user back to directories on the old machine.
fn destination(editor: &ConnectionEditor, cx: &App) -> Option<HostAddress> {
    let saved = editor.edit.original()?;
    let profiles = editor.deps.connections().read(cx).profiles(cx);
    let current = profiles.get(saved.id)?;
    if current.target != saved.target
        || current.jump_hosts != saved.jump_hosts
        || editor.jump_hosts.snapshot() != saved.jump_hosts
    {
        return None;
    }
    let endpoint = ProfileDraft {
        endpoint: editor.connection.endpoint(cx),
        ..Default::default()
    };
    if endpoint
        .validate(editor.deps.inputs().defaults())
        .ok()?
        .target
        != saved.target
    {
        return None;
    }
    Some(crate::spec_for_profile(saved, profiles).ok()?.address())
}

fn find_session(
    workspace: &Workspace,
    profile: &str,
    address: &HostAddress,
    cx: &App,
) -> Option<TerminalCapabilities> {
    let matches = |caps: &TerminalCapabilities| filesystem(caps, profile, address, cx).is_some();
    workspace
        .items(cx)
        .filter_map(|item| item.terminal_capabilities(cx))
        .find(matches)
        .or_else(|| {
            if workspace.selected_context(cx) == nocterm_project_model::ContextId::General {
                return None;
            }
            workspace
                .terminals(cx)
                .into_iter()
                .filter(|entry| !entry.background)
                .map(|entry| entry.capabilities)
                .find(matches)
        })
}

fn filesystem(
    caps: &TerminalCapabilities,
    profile: &str,
    address: &HostAddress,
    cx: &App,
) -> Option<(ExpectedSession, Arc<dyn RemoteFs>)> {
    let snapshot = caps.fact_session()?.current(cx)?;
    if snapshot.profile.as_deref() != Some(profile)
        || !snapshot.session.connected
        || !snapshot.session.reaches(address)
        || snapshot.session.source().check_current().is_err()
    {
        return None;
    }
    let info = caps.state().info(cx)?;
    if !info.source_current
        || info.expected != snapshot.expected
        || info.local
        || info.status != TerminalStatus::Connected
    {
        return None;
    }
    Some((snapshot.expected, snapshot.session.fs?))
}
