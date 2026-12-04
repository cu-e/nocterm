gpui_kit::actions!(
    workspace,
    [
        /// Open the menu of connections to start a new tab from.
        NewTab,
        /// Search and run any command.
        ToggleCommandPalette,
        /// Close the active tab.
        CloseTab,
        /// Close other tabs in the active pane.
        CloseOtherTabs,
        /// Close tabs to the left of the active tab in its pane.
        CloseTabsLeft,
        /// Close tabs to the right of the active tab in its pane.
        CloseTabsRight,
        /// Close all central tabs, retaining the local terminal.
        CloseAllTabs,
        /// Switch to the tab on the right, wrapping around.
        NextTab,
        /// Switch to the tab on the left, wrapping around.
        PreviousTab,
        /// Show or hide the sidebar.
        ToggleSidebar,
        /// Show or hide the AI panel.
        ToggleRightPanel,
        /// Expand or restore the AI panel in the workspace body.
        ToggleRightPanelMaximized,
        /// Open AI settings.
        OpenAiSettings,
        /// Switch to the next window layout, wrapping around.
        NextLayout,
        /// Switch to the previous window layout, wrapping around.
        PreviousLayout,
        /// Search and pick a window layout.
        PickLayout,
        /// Show the next sidebar panel, wrapping around.
        NextPanel,
        /// Open the settings.
        OpenSettings,
        /// Choose a color theme for the current light or dark appearance.
        ChangeTheme,
        /// Choose the system, light, or dark color scheme for the theme.
        ChangeColorScheme,
        /// Open the keymap: every command and its shortcuts.
        OpenKeymap,
        /// Move the active tab one position to the left in its pane.
        MoveTabLeft,
        /// Move the active tab one position to the right in its pane.
        MoveTabRight,
        /// Move the active tab into a new pane on the left.
        SplitLeft,
        /// Move the active tab into a new pane on the right.
        SplitRight,
        /// Move the active tab into a new pane above.
        SplitUp,
        /// Move the active tab into a new pane below.
        SplitDown,
        /// Focus the next pane in layout order.
        NextPane,
        /// Focus the preceding pane in layout order.
        PreviousPane,
        /// Edit the active tab's display alias.
        RenameTab,
        /// Show or hide the local terminal without ending its process.
        ToggleLocalTerminal,
        /// Close the bottom local terminal and end its process.
        CloseLocalTerminal,
        /// Open the encrypted credential vault.
        OpenVault,
        /// Unlock the credential vault with its master password.
        UnlockVault,
        /// Lock the credential vault.
        LockVault,
        /// Copy the current terminal selection.
        EditCopy,
        /// Paste the clipboard into the focused terminal.
        EditPaste,
        /// Select all terminal content.
        SelectAll,
        /// Clear the terminal selection.
        ClearSelection,
        /// Open terminal search.
        Find,
        /// Select the next search match.
        FindNext,
        /// Select the previous search match.
        FindPrevious,
        /// Search for the current terminal selection.
        FindNextSelection,
        /// Disconnect the focused session.
        DisconnectSession,
        /// Reconnect the focused session.
        ReconnectSession,
        /// Edit options of the focused session.
        SessionSettings,
        /// Start recording terminal output.
        StartRecording,
        /// Stop recording terminal output.
        StopRecording,
        /// Copy the displayed connection name or alias.
        CopyConnectionName,
        /// Open another application window.
        NewWindow,
        /// Close this window.
        CloseWindow,
        /// Show application information.
        About,
        /// Open the directory containing connection profiles.
        ProfilesDirectory,
        /// Open the terminal recordings directory.
        LogsDirectory,
        /// Edit default session options.
        DefaultSessionSettings,
        /// Open SSH settings.
        OpenSSHSettings,
        /// Quit the application.
        Quit,
    ]
);

/// Show or hide the panel of the contribution with this id. Only the window menu sends it.
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = workspace, no_json)]
pub struct TogglePanel {
    pub id: gpui_kit::SharedString,
}

/// Switch to the window layout with this id. Only the window menu sends it.
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = workspace, no_json)]
pub struct SwitchLayout {
    pub id: gpui_kit::SharedString,
}

/// Open Settings on the Plugins page, with this plugin selected when one is named. It has no
/// default binding.
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = workspace, no_json)]
pub struct OpenPlugins {
    pub plugin: Option<gpui_kit::SharedString>,
}

/// Open Settings on the "Status bar and panels" section of Appearance, with the contribution or
/// panel group with this id selected when one is named. It has no default binding.
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = workspace, no_json)]
pub struct OpenLayoutSettings {
    pub select: Option<gpui_kit::SharedString>,
}

/// Open the Settings page the named plugin keeps for itself (its `settings_page`), whether or
/// not the plugin is enabled. It has no default binding.
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = workspace, no_json)]
pub struct OpenPluginPage {
    pub plugin: gpui_kit::SharedString,
}

/// The name of the action that signs in to a server. Its crate (`hubs-ui`) depends on the
/// features that ask for it, so they dispatch it by name through [`request_sign_in`].
pub const SIGN_IN_TO_SERVER_ACTION: &str = "hubs::SignInToServer";

/// Asks the window to start signing in to a server; nothing happens where no sign-in is
/// registered.
pub fn request_sign_in(window: &mut gpui_kit::Window, cx: &mut gpui_kit::App) {
    if let Ok(action) = cx.build_action(SIGN_IN_TO_SERVER_ACTION, None) {
        window.dispatch_action(action, cx);
    }
}

/// Create a temporary workspace from the original terminal tab, not the focused tab.
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = workspace, no_json)]
pub struct CreateWorkspaceFromTab {
    pub item: gpui_kit::EntityId,
}

/// Edit the definition of the original outer workspace tab.
#[derive(Clone, Debug, PartialEq, gpui_kit::Action)]
#[action(namespace = workspace, no_json)]
pub struct EditWorkspaceFromTab {
    pub item: gpui_kit::EntityId,
}
