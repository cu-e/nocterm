//! Settings → Explorer: what folder statistics count, and which programs
//! open files on this computer and on servers, by file type.

mod listing;
mod render;
mod text;

use std::{collections::BTreeMap, sync::Arc, time::Duration};

use crate::{ExplorerSettings, INDEXING_ENTRIES_RANGE, OpenRule, Opener};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable, SharedString,
    Subscription, Task, Window,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        switch::Switch,
        v_flex,
    },
    div,
    prelude::*,
    rems,
};
use nocterm_ui::SettingsPage;
use nocterm_ui::{
    IconName,
    directory::{DirectoryRead, PathInput},
    form,
};

/// How long typing must pause before a field saves.
const DEBOUNCE: Duration = Duration::from_millis(600);
/// Editors offered with one click for files on servers.
const REMOTE_EDITORS: [&str; 5] = ["nano", "vim", "nvim", "micro", "mcedit"];

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Side {
    Local,
    Remote,
}

/// Which text a field edits.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Key {
    Excluded,
    MaxLocal,
    MaxRemote,
    Program(Side),
    Args(Side),
    Extensions(usize),
    RuleProgram(usize, Side),
    RuleArgs(usize, Side),
}

impl Key {
    fn style(self, input: Input) -> Input {
        let input = input.small();
        match self {
            Key::Program(Side::Local) => input
                .id("explorer-local-program")
                .aria_label("Local editor program"),
            Key::Program(Side::Remote) => input
                .id("explorer-remote-program")
                .aria_label("Remote editor program"),
            Key::RuleProgram(ix, Side::Local) => input
                .id(SharedString::from(format!(
                    "explorer-rule-local-program-{ix}"
                )))
                .aria_label("File type local program"),
            _ => input,
        }
    }

    fn is_rule(self) -> bool {
        matches!(
            self,
            Key::Extensions(_) | Key::RuleProgram(..) | Key::RuleArgs(..)
        )
    }

    fn placeholder(self) -> &'static str {
        match self {
            Key::Excluded => ".cache, node_modules, target",
            Key::MaxLocal | Key::MaxRemote => "",
            Key::Program(Side::Local) => "System default",
            Key::Program(Side::Remote) => "nano",
            Key::RuleProgram(..) => "Default",
            Key::Args(_) | Key::RuleArgs(..) => "Arguments; {file} is the file",
            Key::Extensions(_) => "md, txt, Dockerfile",
        }
    }

    fn opener<'a>(self, explorer: &'a ExplorerSettings) -> Option<&'a Opener> {
        let open = &explorer.open;
        let pick = |rule: &'a OpenRule, side| match side {
            Side::Local => &rule.local,
            Side::Remote => &rule.remote,
        };
        match self {
            Key::Program(Side::Local) | Key::Args(Side::Local) => Some(&open.local),
            Key::Program(Side::Remote) | Key::Args(Side::Remote) => Some(&open.remote),
            Key::RuleProgram(ix, side) | Key::RuleArgs(ix, side) => {
                open.rules.get(ix).map(|rule| pick(rule, side))
            }
            _ => None,
        }
    }

    fn opener_mut(self, explorer: &mut ExplorerSettings) -> Option<&mut Opener> {
        let open = &mut explorer.open;
        match self {
            Key::Program(Side::Local) | Key::Args(Side::Local) => Some(&mut open.local),
            Key::Program(Side::Remote) | Key::Args(Side::Remote) => Some(&mut open.remote),
            Key::RuleProgram(ix, side) | Key::RuleArgs(ix, side) => {
                open.rules.get_mut(ix).map(|rule| match side {
                    Side::Local => &mut rule.local,
                    Side::Remote => &mut rule.remote,
                })
            }
            _ => None,
        }
    }

    /// The text a field shows for the saved settings.
    fn read(self, explorer: &ExplorerSettings) -> String {
        let indexing = &explorer.indexing;
        match self {
            Key::Excluded => indexing.excluded.join(", "),
            Key::MaxLocal => indexing.max_local_entries.to_string(),
            Key::MaxRemote => indexing.max_remote_entries.to_string(),
            Key::Extensions(ix) => explorer
                .open
                .rules
                .get(ix)
                .map(|rule| rule.extensions.join(", "))
                .unwrap_or_default(),
            Key::Program(_) | Key::RuleProgram(..) => self
                .opener(explorer)
                .map(|opener| opener.program.clone())
                .unwrap_or_default(),
            Key::Args(_) | Key::RuleArgs(..) => self
                .opener(explorer)
                .map(|opener| text::join_args(&opener.args))
                .unwrap_or_default(),
        }
    }
}

#[derive(Debug, thiserror::Error)]
enum SettingWriteError {
    #[error("Enter a whole number from {start} to {end}.")]
    InvalidRange { start: u32, end: u32 },
    #[error("This file type was removed.")]
    RuleRemoved,
}

impl Key {
    /// Applies typed text, or explains why it cannot be saved.
    fn write(self, explorer: &mut ExplorerSettings, value: &str) -> Result<(), SettingWriteError> {
        let number = |value: &str| {
            let (start, end) = (
                *INDEXING_ENTRIES_RANGE.start(),
                *INDEXING_ENTRIES_RANGE.end(),
            );
            value
                .trim()
                .replace(['_', ' '], "")
                .parse::<u32>()
                .ok()
                .filter(|value| INDEXING_ENTRIES_RANGE.contains(value))
                .ok_or(SettingWriteError::InvalidRange { start, end })
        };
        match self {
            Key::Excluded => explorer.indexing.excluded = text::split_list(value),
            Key::MaxLocal => explorer.indexing.max_local_entries = number(value)?,
            Key::MaxRemote => explorer.indexing.max_remote_entries = number(value)?,
            Key::Extensions(ix) => {
                let rule = explorer
                    .open
                    .rules
                    .get_mut(ix)
                    .ok_or(SettingWriteError::RuleRemoved)?;
                rule.extensions = text::split_list(value)
                    .into_iter()
                    .map(|extension| extension.trim_start_matches('.').to_owned())
                    .collect();
            }
            Key::Program(_) | Key::RuleProgram(..) => {
                self.opener_mut(explorer)
                    .ok_or(SettingWriteError::RuleRemoved)?
                    .program = value.trim().to_owned();
            }
            Key::Args(_) | Key::RuleArgs(..) => {
                self.opener_mut(explorer)
                    .ok_or(SettingWriteError::RuleRemoved)?
                    .args = text::split_args(value);
            }
        }
        Ok(())
    }
}

/// One line of text that saves itself when typing pauses.
struct Field {
    input: Entity<InputState>,
    path: Option<Entity<PathInput>>,
    error: Option<SharedString>,
    debounce: Option<Task<()>>,
    _subscription: Subscription,
}

pub struct ExplorerPage {
    settings: nocterm_store::SettingsHandle,
    reader: Option<Arc<dyn DirectoryRead>>,
    focus: FocusHandle,
    fields: BTreeMap<Key, Field>,
    /// How many rules the rule fields were made for.
    rules: usize,
    list: listing::RuleList,
    _settings: Subscription,
}

fn explorer(settings: &nocterm_store::SettingsHandle, cx: &App) -> Arc<ExplorerSettings> {
    settings.document(cx).section_snapshot::<ExplorerSettings>()
}

impl ExplorerPage {
    pub fn new(
        settings: nocterm_store::SettingsHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let view = cx.weak_entity();
        let window_handle = window.window_handle();
        let observed = settings.observe_section::<ExplorerSettings>(cx, move |cx| {
            let _ = window_handle.update(cx, |_, window, cx| {
                let _ = view.update(cx, |page, cx| {
                    page.sync(window, cx);
                    cx.notify();
                });
            });
        });
        let mut page = Self {
            focus: cx.focus_handle(),
            reader: None,
            fields: BTreeMap::new(),
            rules: 0,
            list: listing::RuleList::new(cx),
            settings,
            _settings: observed,
        };
        for key in [
            Key::Excluded,
            Key::MaxLocal,
            Key::MaxRemote,
            Key::Program(Side::Local),
            Key::Args(Side::Local),
            Key::Program(Side::Remote),
            Key::Args(Side::Remote),
        ] {
            page.add_field(key, window, cx);
        }
        page.add_rule_fields(window, cx);
        page
    }

    pub(super) fn with_local_directories(mut self, reader: Arc<dyn DirectoryRead>) -> Self {
        self.reader = Some(reader);
        self
    }

    /// Create a completion owner only for visible local program fields. A
    /// remote editor default has no single server to browse.
    fn prepare_program(&mut self, index: usize, window: &Window, cx: &mut Context<Self>) {
        let Some(reader) = &self.reader else { return };
        let key = match index {
            0 => Key::Program(Side::Local),
            n if n <= self.rules => Key::RuleProgram(n - 1, Side::Local),
            _ => return,
        };
        if let Some(field) = self.fields.get_mut(&key)
            && field.path.is_none()
        {
            field.path = Some(cx.new(|cx| {
                PathInput::field(field.input.clone(), None, reader.clone(), window, cx)
                    .files()
                    .configure_input(move |input, _| key.style(input))
            }));
        }
    }

    fn add_field(&mut self, key: Key, window: &mut Window, cx: &mut Context<Self>) {
        let value = key.read(&explorer(&self.settings, cx));
        let input = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(value)
                .placeholder(key.placeholder())
        });
        let subscription =
            cx.subscribe_in(
                &input,
                window,
                move |page, _, event, window, cx| match event {
                    InputEvent::Change => {
                        let Some(field) = page.fields.get_mut(&key) else {
                            return;
                        };
                        field.debounce = Some(cx.spawn_in(window, async move |page, cx| {
                            cx.background_executor().timer(DEBOUNCE).await;
                            let _ = page.update(cx, |page, cx| page.commit(key, cx));
                        }));
                    }
                    InputEvent::Blur | InputEvent::PressEnter { .. } => page.commit(key, cx),
                    InputEvent::Focus => {}
                },
            );
        self.fields.insert(
            key,
            Field {
                input,
                path: None,
                error: None,
                debounce: None,
                _subscription: subscription,
            },
        );
    }

    fn add_rule_fields(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.fields.retain(|key, _| !key.is_rule());
        self.rules = explorer(&self.settings, cx).open.rules.len();
        self.list.replace(self.rules, cx);
        for ix in 0..self.rules {
            for key in [
                Key::Extensions(ix),
                Key::RuleProgram(ix, Side::Local),
                Key::RuleArgs(ix, Side::Local),
                Key::RuleProgram(ix, Side::Remote),
                Key::RuleArgs(ix, Side::Remote),
            ] {
                self.add_field(key, window, cx);
            }
        }
    }

    /// Shows values saved elsewhere, except in fields being edited.
    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let explorer = explorer(&self.settings, cx);
        if explorer.open.rules.len() != self.rules {
            self.add_rule_fields(window, cx);
        }
        for (key, field) in &mut self.fields {
            let input = field.input.read(cx);
            if input.focus_handle(cx).is_focused(window) || field.debounce.is_some() {
                continue;
            }
            let value = key.read(&explorer);
            if input.value() == value.as_str() {
                continue;
            }
            field.error = None;
            field
                .input
                .update(cx, |input, cx| input.set_value(value, window, cx));
        }
        self.list.remeasure();
    }

    /// Saves a field's text if it is valid.
    fn commit(&mut self, key: Key, cx: &mut Context<Self>) {
        let Some(field) = self.fields.get_mut(&key) else {
            return;
        };
        field.debounce = None;
        let value = field.input.read(cx).value().to_string();
        let current = explorer(&self.settings, cx);
        let mut candidate = (*current).clone();
        match key.write(&mut candidate, &value) {
            Ok(()) => {
                field.error = None;
                if candidate != *current {
                    self.settings
                        .update::<ExplorerSettings>(cx, move |settings| {
                            let _ = key.write(settings, &value);
                        })
                        .detach();
                }
            }
            Err(error) => field.error = Some(error.to_string().into()),
        }
        self.list.remeasure_key(key);
        cx.notify();
    }

    fn input(&self, key: Key) -> AnyElement {
        match self.fields.get(&key) {
            Some(field) => match &field.path {
                Some(path) => path.clone().into_any_element(),
                None => key.style(Input::new(&field.input)).into_any_element(),
            },
            None => div().into_any_element(),
        }
    }

    fn error(&self, key: Key) -> Option<SharedString> {
        self.fields.get(&key).and_then(|field| field.error.clone())
    }

    /// A program field beside its arguments.
    fn command(&self, program: Key, args: Key) -> impl IntoElement {
        h_flex()
            .w_full()
            .gap_2()
            .child(
                div()
                    .w(rems(10.))
                    .flex_shrink_0()
                    .child(self.input(program)),
            )
            .child(div().flex_1().min_w_0().child(self.input(args)))
    }

    fn rule(&self, ix: usize, cx: &mut Context<Self>) -> AnyElement {
        let side = |label: &'static str, side| {
            v_flex()
                .gap_1()
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(label),
                )
                .child(self.command(Key::RuleProgram(ix, side), Key::RuleArgs(ix, side)))
        };
        v_flex()
            .w_full()
            .py_3()
            .gap_2()
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .child(self.input(Key::Extensions(ix))),
                    )
                    .child(
                        Button::new(SharedString::from(format!("explorer-rule-remove-{ix}")))
                            .small()
                            .ghost()
                            .icon(IconName::Trash)
                            .tooltip("Remove this file type")
                            .on_click(cx.listener(move |page, _, _, cx| {
                                page.settings
                                    .update::<ExplorerSettings>(cx, move |settings| {
                                        if ix < settings.open.rules.len() {
                                            settings.open.rules.remove(ix);
                                        }
                                    })
                                    .detach();
                            })),
                    ),
            )
            .when_some(self.error(Key::Extensions(ix)), |rule, error| {
                rule.child(form::error_text(error, cx))
            })
            .child(side("On this computer", Side::Local))
            .child(side("On servers", Side::Remote))
            .into_any_element()
    }
}

fn switch(
    id: &'static str,
    checked: bool,
    edit: fn(&mut ExplorerSettings, bool),
    cx: &mut Context<ExplorerPage>,
) -> Switch {
    Switch::new(id)
        .checked(checked)
        .on_click(cx.listener(move |page, checked: &bool, _, cx| {
            let checked = *checked;
            page.settings
                .update::<ExplorerSettings>(cx, move |explorer| edit(explorer, checked))
                .detach();
            cx.notify();
        }))
}

/// One-click choices for a program field.
fn presets(
    id: &'static str,
    current: &str,
    choices: &[(&'static str, &'static str)],
    side: Side,
    cx: &mut Context<ExplorerPage>,
) -> AnyElement {
    h_flex()
        .gap_1()
        .flex_wrap()
        .children(choices.iter().map(|&(label, program)| {
            Button::new(SharedString::from(format!("{id}-{label}")))
                .xsmall()
                .ghost()
                .label(label)
                .selected(current == program)
                .on_click(cx.listener(move |page, _, _, cx| {
                    page.settings
                        .update::<ExplorerSettings>(cx, move |settings| {
                            let open = &mut settings.open;
                            let opener = match side {
                                Side::Local => &mut open.local,
                                Side::Remote => &mut open.remote,
                            };
                            if opener.program != program {
                                *opener = Opener::new(program, &[]);
                            }
                        })
                        .detach();
                }))
        }))
        .into_any_element()
}

impl Focusable for ExplorerPage {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl SettingsPage for ExplorerPage {}

#[cfg(test)]
mod tests;
