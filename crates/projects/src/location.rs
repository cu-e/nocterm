//! Current builtin projections are optional; unknown providers remain saved.
use nocterm_project_model::{HostLocator, ProjectTarget, RootPath};
use nocterm_project_providers::ContainerLocation;
pub(crate) fn host(target: &ProjectTarget) -> Option<HostLocator> {
    match target {
        ProjectTarget::HostFolder { host, .. } => Some(host.clone()),
        ProjectTarget::Provider { .. } => ContainerLocation::from_target(target)
            .ok()
            .map(|location| location.host().clone()),
    }
}
pub(crate) fn root(target: &ProjectTarget) -> Option<RootPath> {
    match target {
        ProjectTarget::HostFolder { root, .. } => Some(root.clone()),
        ProjectTarget::Provider { .. } => ContainerLocation::from_target(target)
            .ok()
            .map(|location| location.root().clone()),
    }
}
pub(crate) fn label(target: &ProjectTarget) -> String {
    path_caption(target).0
}
pub(crate) fn path_caption(target: &ProjectTarget) -> (String, bool) {
    if let Some(root) = root(target) {
        return (root.into(), true);
    }
    let unavailable = match target {
        ProjectTarget::Provider { provider, .. } => provider.to_string(),
        ProjectTarget::HostFolder { .. } => "Workspace".to_owned(),
    };
    (unavailable, false)
}

/// Replace only the editable part of a captured location. Unknown provider
/// references survive metadata edits unchanged and have no inline editor.
pub(crate) fn edit_root(
    target: &ProjectTarget,
    mut value: String,
) -> Result<ProjectTarget, crate::ProjectOpenError> {
    // Completions leave one separator so the next Tab can descend.
    if value.len() > 1 && value.ends_with('/') {
        value.pop();
    }
    Ok(match target {
        ProjectTarget::HostFolder { host, .. } => ProjectTarget::HostFolder {
            host: host.clone(),
            root: RootPath::parse(value)?,
        },
        ProjectTarget::Provider { .. } => match ContainerLocation::from_target(target) {
            Ok(location) => location.with_root(RootPath::parse(value)?).to_target()?,
            Err(_) => target.clone(),
        },
    })
}
