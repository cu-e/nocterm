//! Session configuration a chat can choose before its session opens.
//!
//! An agent reports configuration options (model, reasoning effort, …) only
//! for an open session. The options an agent last reported are kept in a
//! protocol-independent form, so a chat shows its pickers before it connects.
//! A new chat starts with the user's choices for that agent. The session
//! decides which choices are still available when it opens.
use crate::model::{
    controls::{
        ConfigCategory, ConfigChoice, ConfigChoices, ConfigGroup, ConfigKind, ConfigOption,
        ConfigSelect, ConfigSetting,
    },
    ids::{ConfigChoiceId, ConfigId},
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The value of one option, as stored and as chosen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ConfigValue {
    Flag(bool),
    Value(String),
}
impl ConfigValue {
    pub fn from_setting(setting: &ConfigSetting) -> Self {
        match setting {
            ConfigSetting::Boolean(value) => Self::Flag(*value),
            ConfigSetting::Choice(value) => Self::Value(value.to_string()),
        }
    }
    pub fn to_setting(&self) -> ConfigSetting {
        match self {
            Self::Flag(value) => ConfigSetting::Boolean(*value),
            Self::Value(value) => ConfigSetting::Choice(ConfigChoiceId::new(value.clone())),
        }
    }
    fn current(option: &ConfigOption) -> Self {
        match &option.kind {
            ConfigKind::Select(select) => Self::Value(select.current.to_string()),
            ConfigKind::Boolean(current) => Self::Flag(*current),
        }
    }
}

/// Values chosen for a chat or an agent, by option id.
pub type Choices = BTreeMap<String, ConfigValue>;

/// One option an agent reported, independent of the protocol schema.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredOption {
    pub id: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub category: Option<String>,
    pub current: ConfigValue,
    /// The choices of a select; empty for a flag.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<StoredValue>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StoredValue {
    pub value: String,
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// The id and name of the group the value is listed under.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub group: Option<(String, String)>,
}

fn category_name(category: &ConfigCategory) -> String {
    match category {
        ConfigCategory::Mode => "mode".into(),
        ConfigCategory::Model => "model".into(),
        ConfigCategory::ModelConfig => "model_config".into(),
        ConfigCategory::ThoughtLevel => "thought_level".into(),
        ConfigCategory::Server => "server".into(),
        ConfigCategory::Other(name) => name.clone(),
    }
}
fn category(name: &str) -> ConfigCategory {
    match name {
        "mode" => ConfigCategory::Mode,
        "model" => ConfigCategory::Model,
        "model_config" => ConfigCategory::ModelConfig,
        "thought_level" => ConfigCategory::ThoughtLevel,
        "server" => ConfigCategory::Server,
        other => ConfigCategory::Other(other.into()),
    }
}

fn stored_value(value: &ConfigChoice, group: Option<&ConfigGroup>) -> StoredValue {
    StoredValue {
        value: value.id.to_string(),
        name: value.name.clone(),
        description: value.description.clone(),
        group: group.map(|group| (group.id.to_string(), group.name.clone())),
    }
}

/// The options an agent reported, in storable form.
pub fn store(options: &[ConfigOption]) -> Vec<StoredOption> {
    options
        .iter()
        .map(|option| {
            let values = match &option.kind {
                ConfigKind::Select(select) => match &select.choices {
                    ConfigChoices::Flat(values) => values
                        .iter()
                        .map(|value| stored_value(value, None))
                        .collect(),
                    ConfigChoices::Grouped(groups) => groups
                        .iter()
                        .flat_map(|group| {
                            group
                                .choices
                                .iter()
                                .map(move |value| stored_value(value, Some(group)))
                        })
                        .collect(),
                },
                ConfigKind::Boolean(_) => Vec::new(),
            };
            StoredOption {
                id: option.id.to_string(),
                name: option.name.clone(),
                description: option.description.clone(),
                category: option.category.as_ref().map(category_name),
                current: ConfigValue::current(option),
                values,
            }
        })
        .collect()
}

/// Stored options as the agent would report them.
pub fn restore(stored: &[StoredOption]) -> Vec<ConfigOption> {
    stored
        .iter()
        .map(|option| {
            let kind = match &option.current {
                ConfigValue::Flag(value) => ConfigKind::Boolean(*value),
                ConfigValue::Value(current) => {
                    let value = |value: &StoredValue| ConfigChoice {
                        id: ConfigChoiceId::new(value.value.clone()),
                        name: value.name.clone(),
                        description: value.description.clone(),
                    };
                    let choices = if option.values.iter().any(|value| value.group.is_some()) {
                        let mut groups: Vec<ConfigGroup> = Vec::new();
                        for stored in &option.values {
                            let (id, name) = stored.group.clone().unwrap_or_default();
                            match groups.last_mut() {
                                Some(group) if group.id.as_str() == id => {
                                    group.choices.push(value(stored))
                                }
                                _ => groups.push(ConfigGroup::new(id, name, vec![value(stored)])),
                            }
                        }
                        ConfigChoices::Grouped(groups)
                    } else {
                        ConfigChoices::Flat(option.values.iter().map(value).collect())
                    };
                    ConfigKind::Select(ConfigSelect {
                        current: ConfigChoiceId::new(current.clone()),
                        choices,
                    })
                }
            };
            ConfigOption {
                id: ConfigId::new(option.id.clone()),
                name: option.name.clone(),
                description: option.description.clone(),
                category: option.category.as_deref().map(category),
                kind,
            }
        })
        .collect()
}

/// The values `options` currently have, by option id.
pub fn current(options: &[ConfigOption]) -> Choices {
    options
        .iter()
        .map(|option| (option.id.to_string(), ConfigValue::current(option)))
        .collect()
}

/// `options` showing the `choices` they offer as their current values.
pub fn with_choices(mut options: Vec<ConfigOption>, choices: &Choices) -> Vec<ConfigOption> {
    for option in &mut options {
        if let Some(value) = choices.get(option.id.as_str()) {
            choose_value(option, value);
        }
    }
    options
}

/// Whether `option` offers `value`.
fn offers(option: &ConfigOption, value: &ConfigValue) -> bool {
    match (&option.kind, value) {
        (ConfigKind::Boolean(_), ConfigValue::Flag(_)) => true,
        (ConfigKind::Select(select), ConfigValue::Value(value)) => match &select.choices {
            ConfigChoices::Flat(values) => {
                values.iter().any(|offered| offered.id.as_str() == value)
            }
            ConfigChoices::Grouped(groups) => groups
                .iter()
                .flat_map(|group| &group.choices)
                .any(|offered| offered.id.as_str() == value),
        },
        _ => false,
    }
}

/// Shows `value` as the current value of option `id` until the agent
/// reports otherwise. Returns whether the option offers it.
pub fn choose(options: &mut [ConfigOption], id: &str, value: &ConfigValue) -> bool {
    options
        .iter_mut()
        .any(|option| option.id.as_str() == id && choose_value(option, value))
}

/// Applies a value only if the current options still include it.
pub fn choose_value(option: &mut ConfigOption, value: &ConfigValue) -> bool {
    if !offers(option, value) {
        return false;
    }
    match (&mut option.kind, value) {
        (ConfigKind::Boolean(current), ConfigValue::Flag(value)) => *current = *value,
        (ConfigKind::Select(select), ConfigValue::Value(value)) => {
            select.current = ConfigChoiceId::new(value.clone())
        }
        _ => return false,
    }
    true
}

/// Yield pending requests in provider order. Each reply may change the next
/// menu, so a caller can stop at the first request without building the rest.
pub fn requests<'a>(
    options: &'a [ConfigOption],
    choices: &'a Choices,
) -> impl Iterator<Item = (&'a ConfigId, &'a ConfigValue)> {
    options.iter().filter_map(move |option| {
        let value = choices.get(option.id.as_str())?;
        let differs = match (&option.kind, value) {
            (ConfigKind::Boolean(current), ConfigValue::Flag(wanted)) => current != wanted,
            (ConfigKind::Select(select), ConfigValue::Value(wanted)) => {
                select.current.as_str() != wanted
            }
            _ => false,
        };
        (differs && offers(option, value)).then_some((&option.id, value))
    })
}

/// The composer's settings carry over. A server flag grants access to a
/// particular server and belongs exclusively to the chat that attached it.
pub fn remembered(option: &ConfigOption) -> bool {
    option.category != Some(ConfigCategory::Server)
}

#[cfg(test)]
mod tests;
