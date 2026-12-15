//! The AI agents page: the master switch, permissions, isolation and the
//! agents themselves.
use super::{
    AgentSettingsPage, AiPage,
    field::{FieldError, environment, json, optional, string_list},
};
use gpui_kit::{
    AppContext as _, Context, Window,
    component::{Sizable as _, input::InputState},
};
use nocterm_ai::{
    AgentCatalog, AgentServerSettings, AiSettings, sandbox::SandboxProbe, validate_agent,
};
use nocterm_ui::directory::{CompletionKind, PathInput};
use std::collections::BTreeSet;
impl AiPage {
    pub(super) fn new(probe: std::sync::Arc<dyn SandboxProbe>, cx: &mut gpui_kit::App) -> Self {
        Self {
            probe,
            expanded: BTreeSet::new(),
            agents: Vec::new(),
            list: super::listing::AgentList::new(cx),
            new_id: None,
            new_command: None,
            new_command_path: None,
            add_error: None,
            error: None,
            sandbox: None,
        }
    }
}

fn agent_ids<'a>(
    catalog: &'a AgentCatalog,
    settings: &'a AiSettings,
) -> impl Iterator<Item = &'a str> {
    catalog
        .iter()
        .map(|profile| -> &'a str { profile.id() })
        .chain(
            settings
                .agents
                .keys()
                .map(String::as_str)
                .filter(move |id| !catalog.is_builtin(id)),
        )
}

pub(super) fn add_fields(
    view: &mut AgentSettingsPage,
    window: &mut Window,
    cx: &mut Context<AgentSettingsPage>,
) {
    view.add_field(
        "ai.working_directory",
        Some(CompletionKind::Directories),
        |s: &AiSettings| s.working_directory.clone().unwrap_or_default(),
        |s: &mut AiSettings, text| {
            let path = optional(text);
            if path.as_deref().is_some_and(|path| {
                !std::path::Path::new(path).is_absolute() || path.contains('\0')
            }) {
                return Err(FieldError::InvalidWorkingDirectory);
            }
            s.working_directory = path;
            Ok(())
        },
        window,
        cx,
    );
    view.ai.new_id = Some(cx.new(|cx| InputState::new(window, cx).placeholder("Id, e.g. gemini")));
    let command =
        cx.new(|cx| InputState::new(window, cx).placeholder("Executable, e.g. /usr/bin/gemini"));
    view.ai.new_command_path = view.reader.as_ref().map(|reader| {
        let settings = view.settings().clone();
        cx.new(|cx| {
            PathInput::field(command.clone(), None, reader.clone(), window, cx)
                .files()
                .configure_input(move |input, cx| {
                    input
                        .id("ai-new-command")
                        .small()
                        .disabled(!settings.setting::<AiSettings>(cx).enabled)
                })
        })
    });
    view.ai.new_command = Some(command);
    view.ai.sandbox = Some(view.ai.probe.availability());
    sync(view, window, cx);
}

/// Updates the ordered list and retires fields of removed agents. Only opened
/// details own input fields, including a newly added agent opened on admission.
pub(super) fn sync(
    view: &mut AgentSettingsPage,
    window: &mut Window,
    cx: &mut Context<AgentSettingsPage>,
) {
    let ids: Vec<_> = {
        let catalog = view.agents().catalog();
        let settings = view.settings().setting::<AiSettings>(cx);
        if agent_ids(catalog, settings).eq(view.ai.agents.iter().map(String::as_str)) {
            return;
        }
        agent_ids(catalog, settings).map(str::to_owned).collect()
    };
    let present: BTreeSet<_> = ids.iter().map(String::as_str).collect();
    let removed: Vec<_> = view
        .ai
        .agents
        .iter()
        .filter(|id| !present.contains(id.as_str()))
        .cloned()
        .collect();
    for id in removed {
        view.remove_fields(&format!("agent.{id}."));
        view.ai.expanded.remove(&id);
    }
    for id in &ids {
        if view.ai.expanded.contains(id) {
            ensure_agent_fields(view, id, window, cx);
        }
    }
    view.ai.list.replace(&view.ai.agents, &ids, &present, cx);
    view.ai.agents = ids;
}

/// First expansion creates the original receipt owners. Collapse retains
/// them so a pending save or invalid literal survives reopening.
pub(super) fn ensure_agent_fields(
    view: &mut AgentSettingsPage,
    id: &str,
    window: &mut Window,
    cx: &mut Context<AgentSettingsPage>,
) {
    if !view
        .fields
        .contains_key(format!("agent.{id}.name").as_str())
    {
        agent_fields(view, id.to_owned(), window, cx);
    }
}

fn agent_fields(
    view: &mut AgentSettingsPage,
    id: String,
    window: &mut Window,
    cx: &mut Context<AgentSettingsPage>,
) {
    type Get = fn(&AgentServerSettings) -> String;
    type Set = fn(&mut AgentServerSettings, &str) -> Result<(), FieldError>;
    let fields: [(&str, Get, Set); 5] = [
        (
            "name",
            |a| a.name.clone().unwrap_or_default(),
            |a, text| {
                a.name = optional(text);
                Ok(())
            },
        ),
        (
            "command",
            |a| a.command.clone().unwrap_or_default(),
            |a, text| {
                a.command = optional(text);
                Ok(())
            },
        ),
        (
            "args",
            |a| a.args.as_ref().map(json).unwrap_or_default(),
            |a, text| {
                a.args = if text.trim().is_empty() {
                    None
                } else {
                    Some(string_list(text, "Arguments")?)
                };
                Ok(())
            },
        ),
        (
            "env",
            |a| json(&a.env),
            |a, text| {
                a.env = environment(text, "Environment")?;
                Ok(())
            },
        ),
        (
            "inherit",
            |a| json(&a.inherit_env),
            |a, text| {
                a.inherit_env =
                    serde_json::from_str(text).map_err(|_| FieldError::InheritedNotNames)?;
                Ok(())
            },
        ),
    ];
    for (name, get, set) in fields {
        let read_id = id.clone();
        let write_id = id.clone();
        let catalog = view.agents().catalog().clone();
        view.add_field(
            format!("agent.{id}.{name}"),
            (name == "command").then_some(CompletionKind::Paths),
            move |s: &AiSettings| match s.agents.get(&read_id) {
                Some(agent) => get(agent),
                None => get(&AgentServerSettings::default()),
            },
            move |s, text| edit_agent(&catalog, s, &write_id, |agent| set(agent, text)),
            window,
            cx,
        );
    }
}

/// Changes agent `id`, keeping only what differs from the built-in defaults.
pub(super) fn edit_agent(
    catalog: &AgentCatalog,
    settings: &mut AiSettings,
    id: &str,
    edit: impl FnOnce(&mut AgentServerSettings) -> Result<(), FieldError>,
) -> Result<(), FieldError> {
    let mut agent = settings.agents.get(id).cloned().unwrap_or_default();
    edit(&mut agent)?;
    validate_agent(catalog, id, &agent)?;
    if catalog.is_builtin(id) && agent == AgentServerSettings::default() {
        settings.agents.remove(id);
    } else {
        settings.agents.insert(id.to_owned(), agent);
    }
    Ok(())
}

/// Saves `edit` unless it would make the AI settings invalid.
pub(super) fn save_checked(
    view: &mut AgentSettingsPage,
    edit: impl Fn(&mut AiSettings) -> Result<(), FieldError> + 'static,
    cx: &mut Context<AgentSettingsPage>,
) {
    let mut probe = view.settings().setting::<AiSettings>(cx).clone();
    match edit(&mut probe) {
        Ok(()) => {
            view.ai.error = None;
            view.save(
                move |settings: &mut AiSettings| {
                    let _ = edit(settings);
                },
                cx,
            );
        }
        Err(error) => {
            view.ai.error = Some(error.to_string().into());
            cx.notify();
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editing_a_builtin_back_to_its_defaults_removes_the_override() {
        let catalog = nocterm_agent_providers::catalog();
        let mut settings = AiSettings::default();
        edit_agent(&catalog, &mut settings, "claude", |a| {
            a.command = Some("/opt/claude".into());
            Ok(())
        })
        .unwrap();
        assert!(settings.agents.contains_key("claude"));
        edit_agent(&catalog, &mut settings, "claude", |a| {
            a.command = None;
            Ok(())
        })
        .unwrap();
        assert!(settings.agents.is_empty());
        assert!(
            edit_agent(&catalog, &mut settings, "mine", |_| Ok(())).is_err(),
            "a custom agent needs an executable"
        );
        assert!(settings.agents.is_empty());
    }
}
