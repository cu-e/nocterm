//! Preferences for the main tab strip. A profile reference never contains
//! credentials, launch options, or an address to reconnect to directly.
use nocterm_settings::SettingsSection;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum TabAction {
    #[default]
    Active,
    Last,
    Local,
    Saved,
}

/// Choose what double-clicking empty space in the main tab bar opens.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(default)]
pub struct TabSettings {
    /// Start a fresh session on the active connection, reopen the last connection,
    /// start a local shell in the main pane, or open a saved connection.
    pub double_click: TabAction,
    /// Saved connection ID selected in Settings → Tabs.
    pub profile: Option<String>,
    /// Account partition of the saved connection. An empty value means this computer.
    pub account: Option<String>,
}

impl SettingsSection for TabSettings {
    const KEY: &'static str = "tabs";
}
