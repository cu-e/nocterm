//! Per-chat choices and reconciliation with the agent's current session.
use nocterm_ai::model::commands::AvailableCommand;
use nocterm_ai::model::controls::{
    ConfigCategory, ConfigChoices, ConfigKind, ConfigOption, ConfigSetting, Modes,
};
use nocterm_ai::model::ids::{ConfigId, ModeId, SessionId};
use nocterm_ai::model::session::{SessionNotice, SessionUpdate};
pub(in crate::thread) mod operation;
use nocterm_ai::{
    AgentError,
    favorites::{AgentStateFile, ComposerPreference},
    session::{SessionPhase, Ticket},
    session_config::{self, Choices, ConfigValue},
};

#[derive(Default)]
pub struct ChatConfig {
    choices: Choices,
    mode_choice: Option<ModeId>,
    options: Vec<ConfigOption>,
    modes: Option<Modes>,
    current_mode: Option<ModeId>,
    commands: Vec<AvailableCommand>,
    commands_revision: u64,
    last_prompt_model: Option<String>,
    last_saved_model: Option<String>,
    pending_controls: Vec<(SessionId, SessionUpdate)>,
    reconciliation: Option<Reconciliation>,
}
struct Reconciliation {
    ticket: Ticket,
    attempted: Vec<Attempt>,
}
enum Attempt {
    Option(ConfigId, ConfigValue),
    Mode(ModeId),
}
pub(super) enum ConfigStep {
    SetOption(ConfigId, ConfigValue),
    SetMode(ModeId),
    Ready,
    Stale,
}
pub(super) struct ChoiceOutcome {
    durable_changed: bool,
    remember: Option<ComposerPreference>,
}
impl ChoiceOutcome {
    pub(super) fn durable_changed(&self) -> bool {
        self.durable_changed
    }
    pub(super) fn remember(self) -> Option<ComposerPreference> {
        self.remember
    }
}
#[derive(Clone)]
pub(super) struct RestartConfig {
    choices: Choices,
    mode_choice: Option<ModeId>,
    options: Vec<ConfigOption>,
    modes: Option<Modes>,
    current_mode: Option<ModeId>,
    commands: Vec<AvailableCommand>,
    commands_revision: u64,
    last_prompt_model: Option<String>,
    last_saved_model: Option<String>,
}
impl ChatConfig {
    /// Only a new chat adopts the agent's preferences. An older chat with
    /// missing settings keeps the defaults its own session reports.
    pub(super) fn for_new_chat(state: &AgentStateFile, agent: &str) -> Self {
        Self {
            choices: state.choices(agent),
            mode_choice: state.mode(agent).cloned(),
            ..Self::default()
        }
    }
    pub fn options(&self) -> &[ConfigOption] {
        &self.options
    }
    pub fn preview_options(&self, opening: bool) -> Vec<ConfigOption> {
        if opening {
            session_config::with_choices(self.options.clone(), &self.choices)
        } else {
            self.options.clone()
        }
    }
    pub fn modes(&self) -> Option<&Modes> {
        self.modes.as_ref()
    }
    pub fn current_mode(&self) -> Option<&ModeId> {
        self.current_mode.as_ref()
    }
    pub fn commands(&self) -> &[AvailableCommand] {
        &self.commands
    }
    pub fn commands_revision(&self) -> u64 {
        self.commands_revision
    }
    pub(super) fn choices(&self) -> &Choices {
        &self.choices
    }
    pub(super) fn mode_choice(&self) -> Option<&ModeId> {
        self.mode_choice.as_ref()
    }
    pub(super) fn model_ref(&self) -> Option<&String> {
        self.last_prompt_model
            .as_ref()
            .or(self.last_saved_model.as_ref())
    }
    pub fn model(&self) -> Option<String> {
        self.model_ref().cloned()
    }
    pub fn config_overrides_modes(&self) -> bool {
        self.options
            .iter()
            .any(|option| option.category == Some(ConfigCategory::Mode))
    }
    pub(super) fn restore(
        &mut self,
        choices: Choices,
        mode: Option<ModeId>,
        model: Option<String>,
    ) {
        self.choices = choices;
        self.mode_choice = mode;
        self.last_saved_model = model;
    }
    pub(super) fn saved_model(&mut self, model: Option<String>) {
        self.last_saved_model = model;
    }
    pub(super) fn preview(&mut self, state: &AgentStateFile, agent: &str) {
        self.options = state.preview(agent, &self.choices);
    }
    pub(super) fn choose_option(
        &mut self,
        id: &ConfigId,
        value: &ConfigSetting,
    ) -> Option<ChoiceOutcome> {
        let option = self.options.iter_mut().find(|option| option.id == *id)?;
        let choice = ConfigValue::from_setting(value);
        if !session_config::choose_value(option, &choice) {
            return None;
        }
        let previous = self.choices.insert(id.to_string(), choice.clone());
        Some(ChoiceOutcome {
            durable_changed: previous.as_ref() != Some(&choice),
            remember: session_config::remembered(option)
                .then(|| ComposerPreference::Option(id.clone(), choice)),
        })
    }
    fn offers_mode(&self, id: &ModeId) -> bool {
        !self.config_overrides_modes()
            && self
                .modes
                .as_ref()
                .is_some_and(|modes| modes.choices.iter().any(|mode| &mode.id == id))
    }
    pub(super) fn choose_mode(&mut self, mode: &ModeId) -> Option<ChoiceOutcome> {
        if !self.offers_mode(mode) {
            return None;
        }
        let previous = self.mode_choice.replace(mode.clone());
        self.current_mode = Some(mode.clone());
        Some(ChoiceOutcome {
            durable_changed: previous.as_ref() != Some(mode),
            remember: Some(ComposerPreference::Mode(mode.clone())),
        })
    }
    pub(super) fn opening_started(&mut self, ticket: Ticket) {
        self.pending_controls.clear();
        self.reconciliation = Some(Reconciliation {
            ticket,
            attempted: Vec::new(),
        });
    }
    pub(super) fn bind_request(&mut self, ticket: Ticket) {
        if !self.current(ticket) {
            self.reconciliation = Some(Reconciliation {
                ticket,
                attempted: Vec::new(),
            });
        }
    }
    fn current(&self, ticket: Ticket) -> bool {
        self.reconciliation
            .as_ref()
            .is_some_and(|state| state.ticket == ticket)
    }
    pub(super) fn start_open(
        &mut self,
        ticket: Ticket,
        modes: Option<Modes>,
        options: Vec<ConfigOption>,
    ) {
        if !self.current(ticket) {
            return;
        }
        self.modes = modes;
        self.current_mode = None;
        self.options = options;
    }
    pub(super) fn begin_reconciliation(&mut self, session: &SessionId, ticket: Ticket) {
        if !self.current(ticket) {
            return;
        }
        for (id, update) in std::mem::take(&mut self.pending_controls) {
            if &id == session {
                self.report_control(&update);
            }
        }
    }
    pub(super) fn keep_control(&mut self, ticket: Ticket, notification: &SessionNotice) {
        if !self.current(ticket) || !Self::is_control(&notification.update) {
            return;
        }
        let kind = std::mem::discriminant(&notification.update);
        self.pending_controls.retain(|(id, update)| {
            id != &notification.session || std::mem::discriminant(update) != kind
        });
        if self.pending_controls.len() == 64 {
            self.pending_controls.remove(0);
        }
        self.pending_controls
            .push((notification.session.clone(), notification.update.clone()));
    }
    fn is_control(update: &SessionUpdate) -> bool {
        matches!(
            update,
            SessionUpdate::AvailableCommandsUpdate(_)
                | SessionUpdate::CurrentModeUpdate(_)
                | SessionUpdate::ConfigOptionUpdate(_)
        )
    }
    pub(super) fn report_control(&mut self, update: &SessionUpdate) -> bool {
        match update {
            SessionUpdate::AvailableCommandsUpdate(update) => {
                self.commands = update.clone();
                self.commands_revision = self.commands_revision.wrapping_add(1);
            }
            SessionUpdate::CurrentModeUpdate(update) => self.current_mode = Some(update.clone()),
            SessionUpdate::ConfigOptionUpdate(update) => self.options = update.clone(),
            _ => return false,
        }
        true
    }
    pub(super) fn next_request(&mut self, ticket: Ticket) -> ConfigStep {
        if !self.current(ticket) {
            return ConfigStep::Stale;
        }
        let Some(state) = self.reconciliation.as_mut() else {
            return ConfigStep::Stale;
        };
        for (id, value) in session_config::requests(&self.options, &self.choices) {
            if state.attempted.iter().any(
                |old| matches!(old, Attempt::Option(was, choice) if was == id && choice == value),
            ) {
                continue;
            }
            state
                .attempted
                .push(Attempt::Option(id.clone(), value.clone()));
            return ConfigStep::SetOption(id.clone(), value.clone());
        }
        if let Some(wanted) = self.pending_mode() {
            let Some(state) = self.reconciliation.as_mut() else {
                return ConfigStep::Stale;
            };
            if !state
                .attempted
                .iter()
                .any(|old| matches!(old, Attempt::Mode(mode) if mode == &wanted))
            {
                state.attempted.push(Attempt::Mode(wanted.clone()));
                return ConfigStep::SetMode(wanted);
            }
        }
        ConfigStep::Ready
    }
    fn pending_mode(&self) -> Option<ModeId> {
        let wanted = self.mode_choice.as_ref()?;
        let modes = self.modes.as_ref()?;
        let current = self.current_mode.as_ref().unwrap_or(&modes.current);
        (current != wanted && self.offers_mode(wanted)).then(|| wanted.clone())
    }
    pub(super) fn accept_option_result(
        &mut self,
        ticket: Ticket,
        result: Result<Vec<ConfigOption>, AgentError>,
    ) -> Option<Result<(), AgentError>> {
        if !self.current(ticket) {
            return None;
        }
        Some(result.map(|options| self.options = options))
    }
    pub(super) fn accept_mode_result(
        &mut self,
        ticket: Ticket,
        mode: ModeId,
        result: Result<(), AgentError>,
        opening: bool,
    ) -> Option<Result<(), AgentError>> {
        if !self.current(ticket) {
            return None;
        }
        Some(
            result
                .map(|()| self.current_mode = Some(mode))
                .inspect_err(|_| {
                    if !opening {
                        self.current_mode = None;
                    }
                }),
        )
    }
    pub(super) fn sync_ready(&mut self, phase: SessionPhase) -> bool {
        if !matches!(
            phase,
            SessionPhase::Ready | SessionPhase::Prompting | SessionPhase::Cancelling
        ) {
            return false;
        }
        let mut changed = false;
        for (id, value) in session_config::current(&self.options) {
            if self.choices.get(&id) != Some(&value) {
                self.choices.insert(id, value);
                changed = true;
            }
        }
        let mode = self
            .current_mode
            .clone()
            .or_else(|| self.modes.as_ref().map(|modes| modes.current.clone()));
        if mode.is_some() && mode != self.mode_choice {
            self.mode_choice = mode;
            changed = true;
        }
        changed
    }
    pub(super) fn prompt_started(&mut self) {
        self.last_prompt_model = self
            .options
            .iter()
            .find(|option| option.category == Some(ConfigCategory::Model))
            .map(config_label)
            .filter(|model| !model.is_empty());
    }
    pub(super) fn detached(&mut self) {
        self.pending_controls.clear();
        self.reconciliation = None;
    }
    pub(super) fn disabled(&mut self) {
        self.detached();
        self.options.clear();
        self.modes = None;
        self.current_mode = None;
        self.commands.clear();
        self.commands_revision = 0;
    }
    pub(super) fn restart_snapshot(&self) -> RestartConfig {
        RestartConfig {
            choices: self.choices.clone(),
            mode_choice: self.mode_choice.clone(),
            options: self.options.clone(),
            modes: self.modes.clone(),
            current_mode: self.current_mode.clone(),
            commands: self.commands.clone(),
            commands_revision: self.commands_revision,
            last_prompt_model: self.last_prompt_model.clone(),
            last_saved_model: self.last_saved_model.clone(),
        }
    }
    pub(super) fn hydrate_restart(&mut self, saved: RestartConfig) {
        *self = Self {
            choices: saved.choices,
            mode_choice: saved.mode_choice,
            options: saved.options,
            modes: saved.modes,
            current_mode: saved.current_mode,
            commands: saved.commands,
            commands_revision: saved.commands_revision,
            last_prompt_model: saved.last_prompt_model,
            last_saved_model: saved.last_saved_model,
            ..Self::default()
        };
    }
}

pub fn config_label(option: &ConfigOption) -> String {
    match &option.kind {
        ConfigKind::Select(select) => {
            let current = match &select.choices {
                ConfigChoices::Flat(values) => {
                    values.iter().find(|value| value.id == select.current)
                }
                ConfigChoices::Grouped(groups) => groups
                    .iter()
                    .flat_map(|group| &group.choices)
                    .find(|value| value.id == select.current),
            };
            current
                .map(|value| value.name.clone())
                .unwrap_or_else(|| select.current.to_string())
        }
        ConfigKind::Boolean(true) => "On".into(),
        ConfigKind::Boolean(false) => "Off".into(),
    }
}

#[cfg(test)]
mod tests;
