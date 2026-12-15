//! Device-local workspace deletion uses the captured project IDs, including
//! records outside the visible catalog and accounts that are currently offline.
use crate::{
    input::Input,
    namespace::{Partition, Root, validate_id},
};
use nocterm_ai::{
    history::{self, ContextId, HistoryCodecError, TranscriptVersion},
    storage::{AgentStorageError, require_chat_scope, workspace_history_targets},
};
use nocterm_session::local_fs::{LocalDirectory, LocalFsError};
use std::{ffi::OsStr, sync::Arc};

pub(super) fn workspaces(root: &Root, scopes: Vec<ContextId>) -> Result<(), AgentStorageError> {
    let targets = workspace_history_targets(scopes)?;
    let Some(&first) = targets.first() else {
        return Ok(());
    };
    let Some(root) = root.open(false)? else {
        return Ok(());
    };
    if !root.identity().is_held() {
        return Err(AgentStorageError::ScopeUnsupported(ContextId::Project(
            first,
        )));
    }
    let projects = targets
        .into_iter()
        .map(|id| (id.to_string(), ContextId::Project(id)))
        .collect::<Vec<_>>();
    // Remove older device records first. A failed operation cannot reveal
    // stale history underneath a preferred v3 record.
    if let Some(old) = held_child(&root, "scoped-v2")? {
        erase_projects(&old, &projects, None)?;
    }
    let Some(current) = held_child(&root, "scoped-v3")? else {
        return Ok(());
    };
    let mut keys = current.entries()?;
    while let Some(name) = keys.next()? {
        let Some(key) = name.to_str() else { continue };
        if key.len() == 64
            && key
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
            && let Some(environment) = held_child(&current, key)?
        {
            erase_projects(&environment, &projects, Some(key))?;
        }
    }
    Ok(())
}

fn held_child(
    parent: &Arc<dyn LocalDirectory>,
    name: &str,
) -> Result<Option<Arc<dyn LocalDirectory>>, AgentStorageError> {
    match parent.child(OsStr::new(name)) {
        Ok(child) if child.identity().is_held() => Ok(Some(child)),
        Ok(_) => Err(LocalFsError::Unsupported("workspace history needs held directories").into()),
        Err(LocalFsError::NotFound(_)) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

fn erase_projects(
    parent: &Arc<dyn LocalDirectory>,
    projects: &[(String, ContextId)],
    key: Option<&str>,
) -> Result<(), AgentStorageError> {
    let Some(bucket) = held_child(parent, "projects")? else {
        return Ok(());
    };
    for (name, scope) in projects {
        if let Some(directory) = held_child(&bucket, name)? {
            erase_records(directory.as_ref(), *scope, key)?;
        }
    }
    Ok(())
}

fn erase_records(
    directory: &dyn LocalDirectory,
    scope: ContextId,
    key: Option<&str>,
) -> Result<(), AgentStorageError> {
    let mut entries = directory.entries()?;
    while let Some(name) = entries.next()? {
        if let Some(id) = Partition::id(&name) {
            let prefix = Input::open_named(directory, &name, id)?.prefix()?;
            let header = history::decode_catalog_header(&prefix, id)?;
            require_chat_scope(scope, header.scope())?;
            let matches_partition = match key {
                Some(key) => {
                    header.transcript_version() == TranscriptVersion::ENVIRONMENT
                        && header.environment().storage_key() == key
                }
                None => header.transcript_version() == TranscriptVersion::SCOPED,
            };
            if !matches_partition {
                return Err(HistoryCodecError::InvalidHeader.into());
            }
            directory.remove_file(&name)?;
        } else if let Some(id) = name.to_str().and_then(|name| name.strip_suffix(".meta"))
            && validate_id(id).is_ok()
        {
            // Obsolete metadata can outlive its transcript. It never selects
            // a transcript for removal or supplies any authority.
            directory.remove_file(&name)?;
        }
    }
    Ok(())
}
