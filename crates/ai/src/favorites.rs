use crate::model::controls::ConfigOption;
use crate::model::ids::{ConfigId, ModeId};
use crate::session_config::{self, Choices, ConfigValue, StoredOption};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

/// A user's selection, independent of the provider's potentially large menu.
pub enum ComposerPreference {
    Option(ConfigId, ConfigValue),
    Mode(ModeId),
}

#[derive(Clone, Default, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct AgentStateFile {
    pub favorites: BTreeMap<String, BTreeMap<String, BTreeSet<String>>>,
    /// The agent the last new chat was started with.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_agent: Option<String>,
    /// The configuration options each agent last reported.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub options: BTreeMap<String, Vec<StoredOption>>,
    /// The composer options last chosen for each agent.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub choices: BTreeMap<String, Choices>,
    /// Separate mode pickers have their own namespace, independent of option IDs.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub modes: BTreeMap<String, ModeId>,
}
impl AgentStateFile {
    /// Keeps the options `agent` reported. Returns whether they changed.
    pub fn remember_options(&mut self, agent: &str, options: &[ConfigOption]) -> bool {
        let stored = session_config::store(options);
        if stored.is_empty() {
            return self.options.remove(agent).is_some();
        }
        if self.options.get(agent) == Some(&stored) {
            return false;
        }
        self.options.insert(agent.into(), stored);
        true
    }
    pub fn prefers(&self, agent: &str, choice: &ComposerPreference) -> bool {
        match choice {
            ComposerPreference::Option(id, value) => {
                self.choices
                    .get(agent)
                    .and_then(|values| values.get(id.as_str()))
                    == Some(value)
            }
            ComposerPreference::Mode(id) => self.mode(agent) == Some(id),
        }
    }
    pub fn remember_choice(&mut self, agent: &str, choice: ComposerPreference) {
        match choice {
            ComposerPreference::Option(id, value) => {
                self.choices
                    .entry(agent.into())
                    .or_default()
                    .insert(id.to_string(), value);
            }
            ComposerPreference::Mode(id) => {
                self.modes.insert(agent.into(), id);
            }
        }
    }
    /// The choices `agent`'s new chats start with.
    pub fn choices(&self, agent: &str) -> Choices {
        self.choices.get(agent).cloned().unwrap_or_default()
    }
    pub fn mode(&self, agent: &str) -> Option<&ModeId> {
        self.modes.get(agent)
    }
    /// Only the current session can report attached servers. Older preferences
    /// may still contain those flags alongside the composer's menus.
    pub fn preview(&self, agent: &str, choices: &Choices) -> Vec<ConfigOption> {
        let mut options =
            session_config::restore(self.options.get(agent).map_or(&[], Vec::as_slice));
        options.retain(session_config::remembered);
        session_config::with_choices(options, choices)
    }
    pub fn contains(&self, agent: &str, option: &str, value: &str) -> bool {
        self.favorites
            .get(agent)
            .and_then(|v| v.get(option))
            .is_some_and(|v| v.contains(value))
    }
    pub fn toggle(&mut self, agent: &str, option: &str, value: &str) -> bool {
        let values = self
            .favorites
            .entry(agent.into())
            .or_default()
            .entry(option.into())
            .or_default();
        if values.remove(value) {
            false
        } else {
            values.insert(value.into());
            true
        }
    }
    pub fn sort<'a, T>(
        &self,
        agent: &str,
        option: &str,
        values: &mut [T],
        id: impl Fn(&T) -> &'a str,
    ) {
        values.sort_by_key(|v| !self.contains(agent, option, id(v)));
    }
}
