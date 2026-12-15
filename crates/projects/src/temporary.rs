//! A temporary workspace derives its location and ordinary launch from the clicked tab.
use crate::{Installed, ProjectOpenError, ProjectView, context, opening};
use gpui_kit::{Context, EntityId, Window};
use nocterm_project_model::{
    ProjectDefinition, ProjectDraft, ProjectSource, ProjectTarget, RootPath,
};
use nocterm_workspace::Workspace;
use nocterm_workspace_ports::ProjectParentError;

pub(crate) fn create(
    installed: &Installed,
    item: EntityId,
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), ProjectOpenError> {
    let item = workspace
        .general_item(item, cx)
        .ok_or(ProjectParentError::UnavailableParent)?;
    let capabilities = item
        .terminal_capabilities(cx)
        .ok_or(ProjectParentError::UnavailableParent)?;
    let source = context::capture(&capabilities, cx)?;
    let expected = source.expected().ok_or(ProjectParentError::StaleSession)?;
    let cwd = source
        .cwd()
        .and_then(|path| path.to_str())
        .ok_or(nocterm_project_model::ProjectValidationError::InvalidRoot)?;
    let root = RootPath::parse(cwd)?;
    let name: String = root
        .as_str()
        .rsplit('/')
        .find(|part| !part.trim().is_empty())
        .unwrap_or("Workspace")
        .chars()
        .scan(0, |bytes, ch| {
            *bytes += ch.len_utf8();
            (*bytes <= 128).then_some(ch)
        })
        .collect();
    let identity = installed.model().new_identity(cx)?;
    let definition = ProjectDefinition::try_from(ProjectDraft {
        id: identity.id,
        name,
        target: ProjectTarget::HostFolder {
            host: source.parent().host().clone(),
            root,
        },
        source: ProjectSource::Manual,
        ai_description: String::new(),
        private_chat_history: None,
        updated: identity.created,
    })?;
    let session = installed.terminals().capture(
        item.view(),
        expected,
        capabilities,
        definition.target(),
        cx,
    )?;
    installed.model().save_temporary(definition.clone(), cx)?;
    let result = opening::open_captured(
        installed,
        definition.id(),
        opening::CapturedParent::new(source, session),
        workspace,
        window,
        cx,
    );
    if result.is_err() {
        // Failed surface admission must not leave an unused temporary definition.
        installed.model().remove(definition, cx).detach();
    }
    result
}

pub(crate) fn edit(
    installed: &Installed,
    item: EntityId,
    workspace: &mut Workspace,
    window: &mut Window,
    cx: &mut Context<Workspace>,
) -> Result<(), ProjectOpenError> {
    let view = workspace
        .general_item(item, cx)
        .and_then(|item| item.view().downcast::<ProjectView>().ok())
        .ok_or(ProjectOpenError::Removed)?;
    let definition = installed
        .catalog(cx)
        .get(view.read(cx).project())
        .cloned()
        .ok_or(ProjectOpenError::Removed)?;
    // The environment controls read the shell; open them after the action's
    // mutable workspace lease has ended, retaining the exact clicked item.
    let installed = installed.clone();
    let workspace = cx.weak_entity();
    window.defer(cx, move |window, cx| {
        let Some(shell) = workspace.upgrade() else {
            return;
        };
        if shell.read(cx).general_item(item, cx).is_some()
            && installed.catalog(cx).get(definition.id()) == Some(&definition)
        {
            crate::editor::edit(installed, definition, workspace, window, cx);
        }
    });
    Ok(())
}
