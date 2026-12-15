//! The panel's popover menus: new chat, model and option pickers, modes.
use gpui_kit::{
    Anchor, Context, SharedString, TestSupportExt as _,
    component::{
        ActiveTheme as _, Selectable as _, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Enter, MoveDown, MoveUp},
        popover::Popover,
        v_flex,
    },
    div,
    prelude::*,
    rems,
};
use nocterm_ai::model::controls::{
    ConfigCategory, ConfigChoices, ConfigKind, ConfigOption, ConfigSetting,
};
use nocterm_ai::model::ids::{ConfigId, ModeId};
use nocterm_ui::IconName;
use std::collections::BTreeSet;
use std::rc::Rc;

use super::{
    AgentPanel, MenuKind,
    widgets::{menu_row, menu_row_with, menu_variant},
};

#[derive(Clone)]
pub(super) struct ConfigurationSelection {
    thread: gpui_kit::Entity<crate::thread::AgentThread>,
    config: ConfigId,
    value: ConfigSetting,
}
#[derive(Clone)]
pub(super) struct ModeSelection {
    thread: gpui_kit::Entity<crate::thread::AgentThread>,
    mode: ModeId,
}
#[derive(Clone)]
pub(super) struct FavoriteSelection {
    agent: String,
    config: String,
    value: String,
    selected: bool,
}
struct ConfigChoice {
    id: String,
    label: String,
    selected: bool,
    action: Rc<ConfigurationSelection>,
    favorite: Option<FavoriteSelection>,
}
impl ConfigChoice {
    fn boolean(
        thread: gpui_kit::Entity<crate::thread::AgentThread>,
        config: ConfigId,
        value: bool,
    ) -> Self {
        Self {
            id: "config-boolean".into(),
            label: if value { "Enable" } else { "Disable" }.into(),
            selected: false,
            action: Rc::new(ConfigurationSelection {
                thread,
                config,
                value: ConfigSetting::Boolean(value),
            }),
            favorite: None,
        }
    }
}
pub(super) struct ConfigMenuRenderer;
impl ConfigMenuRenderer {
    fn frame(heading: String, cx: &gpui_kit::App) -> gpui_kit::Stateful<gpui_kit::Div> {
        v_flex()
            .id("agent-picker")
            .gap_1()
            .max_h(rems(18.))
            .overflow_y_scroll()
            .w(rems(18.))
            .child(
                div()
                    .id("agent-menu-heading")
                    .test_support()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .font_semibold()
                    .text_color(cx.theme().muted_foreground)
                    .child(heading),
            )
    }
    fn choices(
        groups: Vec<(String, Vec<ConfigChoice>)>,
        highlight: Option<&ConfigSetting>,
        cx: &mut Context<AgentPanel>,
    ) -> Vec<gpui_kit::AnyElement> {
        let mut rows = Vec::new();
        for (group, choices) in groups {
            if !group.is_empty() {
                rows.push(
                    div()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(group)
                        .into_any_element(),
                );
            }
            for mut choice in choices {
                if let Some(value) = highlight {
                    choice.selected = choice.action.value == *value;
                }
                rows.push(Self::choice(rows.len(), choice, cx));
            }
        }
        rows
    }
    fn choice(
        row_index: usize,
        choice: ConfigChoice,
        cx: &mut Context<AgentPanel>,
    ) -> gpui_kit::AnyElement {
        let action = choice.action;
        let row = h_flex()
            .id(("config-row", row_index))
            .test_support()
            .aria_selected(choice.selected)
            .w_full()
            .child(
                menu_row(SharedString::from(choice.id), choice.label, cx)
                    .flex_1()
                    .min_w_0()
                    .selected(choice.selected)
                    .on_click(cx.listener(move |panel, _, _, cx| {
                        panel.on_configuration_selected((*action).clone(), cx)
                    })),
            );
        row.when_some(choice.favorite, |row, favorite| {
            row.child(
                Button::new(SharedString::from(format!(
                    "favorite-{}-{}",
                    favorite.config, favorite.value
                )))
                .custom(menu_variant(cx))
                .small()
                .icon(if favorite.selected {
                    IconName::StarFill
                } else {
                    IconName::Star
                })
                .tooltip("Favorite model")
                .on_click(cx.listener(move |panel, _, _, cx| {
                    panel.on_favorite_selected(favorite.clone(), cx)
                })),
            )
        })
        .into_any_element()
    }
}

impl ConfigMenuRenderer {
    pub(super) fn popover(
        menus: &super::menu_view::MenuView,
        id: impl Into<gpui_kit::ElementId>,
        kind: MenuKind,
        trigger: Button,
        anchor: Anchor,
        cx: &mut Context<AgentPanel>,
    ) -> Popover {
        let panel = cx.weak_entity();
        let content_panel = panel.clone();
        let open = menus.current() == Some(&kind);
        let attachment_focus = (kind == MenuKind::Context).then(|| menus.attachment_focus(cx));
        Popover::new(id)
            .anchor(anchor)
            .p_1()
            .bg(cx.theme().muted)
            .trigger(trigger)
            .trigger_style(gpui_kit::StyleRefinement::default().min_w_0().max_w_full())
            .open(open)
            .when_some(attachment_focus, |popover, focus| {
                popover.track_focus(&focus)
            })
            .on_open_change(move |open, window, cx| {
                let _ = panel.update(cx, |this, cx| {
                    this.on_menu_open_changed(kind.clone(), *open, window, cx);
                });
            })
            .content(move |_, window, cx| {
                content_panel
                    .update(cx, |this, cx| this.render_menu(window, cx))
                    .unwrap_or_else(|_| div().into_any_element())
            })
    }
}

impl ConfigMenuRenderer {
    pub(super) fn render_menu(
        frame: MenuFrame,
        window: &gpui_kit::Window,
        cx: &mut Context<AgentPanel>,
    ) -> gpui_kit::AnyElement {
        let kind = frame.kind.clone();
        let heading = Self::menu_heading(kind.as_ref(), frame.thread.as_ref(), cx);
        if kind == Some(MenuKind::Context) {
            return Self::search_frame(heading, frame.query_input, cx)
                .child(
                    Self::results()
                        .child(frame.attachment.unwrap_or_else(|| div().into_any_element())),
                )
                .into_any_element();
        }
        if let Some(MenuKind::Config(id)) = &kind
            && let Some(thread) = frame.thread.as_ref()
            && let Some(option) = thread
                .read(cx)
                .config_options()
                .into_iter()
                .find(|option| option.id.as_str() == id.as_str())
        {
            let model = option.category == Some(ConfigCategory::Model);
            let query = if model { &frame.query[..] } else { "" };
            let groups = Self::config_choices(thread, option, query, &frame.favorites, cx);
            if model {
                return Self::model_picker(heading, frame, groups, cx);
            }
            return Self::frame(heading, cx)
                .children(Self::choices(groups, None, cx))
                .test_support()
                .into_any_element();
        }
        let mut menu = ConfigMenuRenderer::frame(heading, cx);
        match kind {
            Some(MenuKind::Agents) => {
                menu = menu.children(Self::agent_choices(
                    &frame.agents,
                    frame.last.as_deref(),
                    &frame.focus,
                    window,
                    cx,
                ));
            }
            Some(MenuKind::Modes) => {
                menu = menu.children(Self::mode_choices(frame.thread.as_ref(), cx))
            }
            Some(MenuKind::Config(_) | MenuKind::Context | MenuKind::Usage) | None => {}
        }
        menu.test_support().into_any_element()
    }
}

impl ConfigMenuRenderer {
    fn search_frame(
        heading: String,
        query_input: gpui_kit::component::input::Input,
        cx: &Context<AgentPanel>,
    ) -> gpui_kit::Div {
        v_flex()
            .w(rems(18.))
            .max_h(rems(18.))
            .gap_1()
            .child(
                div()
                    .id("agent-menu-heading")
                    .test_support()
                    .flex_shrink_0()
                    .px_2()
                    .py_1()
                    .text_xs()
                    .font_semibold()
                    .text_color(cx.theme().muted_foreground)
                    .child(heading),
            )
            .child(div().flex_shrink_0().child(query_input))
    }

    fn results() -> gpui_kit::base::ObservedElement<gpui_kit::Stateful<gpui_kit::Div>> {
        v_flex()
            .id("agent-picker")
            .test_support()
            .min_h_0()
            .overflow_y_scroll()
    }

    fn model_picker(
        heading: String,
        frame: MenuFrame,
        groups: Vec<(String, Vec<ConfigChoice>)>,
        cx: &mut Context<AgentPanel>,
    ) -> gpui_kit::AnyElement {
        let results = Rc::new(ModelResults::new(frame.query, &groups));
        let current = results.index(frame.highlight.as_ref());
        let (scroll, reveal) = frame.model_list;
        let selected = results.actions.get(current).map(|(row, action)| {
            if reveal {
                scroll.scroll_to_item(*row);
            }
            &action.value
        });
        let rows = Self::choices(groups, selected, cx);
        let up = results.clone();
        let down = results.clone();
        Self::search_frame(heading, frame.query_input, cx)
            .capture_action(cx.listener(move |panel, _: &MoveUp, _, cx| {
                up.navigate(panel, ModelKey::Up, cx);
            }))
            .capture_action(cx.listener(move |panel, _: &MoveDown, _, cx| {
                down.navigate(panel, ModelKey::Down, cx);
            }))
            .capture_action(cx.listener(move |panel, enter: &Enter, _, cx| {
                if !enter.shift && !enter.secondary {
                    results.navigate(panel, ModelKey::Choose, cx);
                }
            }))
            .child(Self::results().gap_1().track_scroll(&scroll).children(rows))
            .into_any_element()
    }

    fn menu_heading(
        kind: Option<&MenuKind>,
        thread: Option<&gpui_kit::Entity<crate::thread::AgentThread>>,
        cx: &gpui_kit::App,
    ) -> String {
        match kind {
            Some(MenuKind::Agents) => "New agent".into(),
            Some(MenuKind::Context)
                if thread
                    .is_some_and(|thread| super::chat_servers::takes_servers(thread.read(cx))) =>
            {
                "Servers the agent may sign in to".into()
            }
            Some(MenuKind::Context) => "Servers and terminals".into(),
            Some(MenuKind::Modes) => "Agent mode".into(),
            Some(MenuKind::Usage) | None => String::new(),
            Some(MenuKind::Config(id)) => thread
                .and_then(|thread| {
                    thread
                        .read(cx)
                        .configuration()
                        .options()
                        .iter()
                        .find(|option| option.id.as_str() == id.as_str())
                        .map(|option| option.name.clone())
                })
                .unwrap_or_default(),
        }
    }
}

enum ModelKey {
    Up,
    Down,
    Choose,
}

/// Keyboard stops share the click actions and keep the scroll offsets of group headings.
struct ModelResults {
    query: String,
    actions: Vec<(usize, Rc<ConfigurationSelection>)>,
    configured: usize,
}
impl ModelResults {
    fn new(query: String, groups: &[(String, Vec<ConfigChoice>)]) -> Self {
        let mut actions = Vec::new();
        let mut configured = 0;
        let mut headings = 0;
        for (group, choices) in groups {
            headings += usize::from(!group.is_empty());
            for choice in choices {
                if choice.selected {
                    configured = actions.len();
                }
                actions.push((headings + actions.len(), choice.action.clone()));
            }
        }
        Self {
            query,
            actions,
            configured,
        }
    }

    fn index(&self, highlight: Option<&ConfigSetting>) -> usize {
        highlight
            .and_then(|value| {
                self.actions
                    .iter()
                    .position(|(_, action)| action.value == *value)
            })
            .unwrap_or(self.configured)
    }

    fn navigate(&self, panel: &mut AgentPanel, key: ModelKey, cx: &mut Context<AgentPanel>) {
        cx.stop_propagation();
        let count = self.actions.len();
        if count == 0 || self.query != panel.menus.query(cx).to_lowercase() {
            return;
        }
        let current = self.index(panel.menus.highlighted_model());
        let next = match key {
            ModelKey::Up => (current + count - 1) % count,
            ModelKey::Down => (current + 1) % count,
            ModelKey::Choose => current,
        };
        let action = &self.actions[next].1;
        if !matches!(panel.menus.current(), Some(MenuKind::Config(id)) if id == action.config.as_str())
            || panel.current().as_ref() != Some(&action.thread)
        {
            return;
        }
        if matches!(key, ModelKey::Choose) {
            panel.on_configuration_selected((**action).clone(), cx);
        } else if next != current {
            panel.menus.highlight_model(action.value.clone());
            cx.notify();
        }
    }
}

impl ConfigMenuRenderer {
    fn agent_choices(
        agents: &nocterm_ai::AvailableAgents,
        last: Option<&str>,
        focus: &gpui_kit::FocusHandle,
        window: &gpui_kit::Window,
        cx: &mut Context<AgentPanel>,
    ) -> Vec<gpui_kit::AnyElement> {
        agents
            .iter()
            .map(|agent| {
                let id = agent.id().to_owned();
                let shortcut = (last == Some(id.as_str()))
                    .then(|| {
                        gpui_kit::component::kbd::Kbd::binding_for_action_in(
                            &crate::NewThreadWithLastAgent,
                            focus,
                            window,
                        )
                    })
                    .flatten();
                menu_row_with(
                    SharedString::from(format!("new-agent-{id}")),
                    agent.name().to_owned(),
                    Some(
                        crate::agent_icon::agent_icon(agent.profile().copied())
                            .small()
                            .into_any_element(),
                    ),
                    cx,
                )
                .children(shortcut)
                .on_click(
                    cx.listener(move |panel, _, window, cx| {
                        panel.new_thread(id.clone(), window, cx)
                    }),
                )
                .into_any_element()
            })
            .collect()
    }
}

impl ConfigMenuRenderer {
    fn config_choices(
        thread: &gpui_kit::Entity<crate::thread::AgentThread>,
        option: ConfigOption,
        query: &str,
        favorites: &BTreeSet<String>,
        cx: &gpui_kit::App,
    ) -> Vec<(String, Vec<ConfigChoice>)> {
        let agent = thread.read(cx).document().agent_id().to_owned();
        let model = option.category == Some(ConfigCategory::Model);
        match option.kind {
            ConfigKind::Select(select) => {
                let groups = match select.choices {
                    ConfigChoices::Flat(options) => {
                        vec![(String::new(), options)]
                    }
                    ConfigChoices::Grouped(groups) => groups
                        .into_iter()
                        .map(|group| (group.name, group.choices))
                        .collect(),
                };
                groups
                    .into_iter()
                    .filter_map(|(name, mut values)| {
                        if !query.is_empty() {
                            values.retain(|value| value.name.to_lowercase().contains(query));
                        }
                        if values.is_empty() {
                            return None;
                        }
                        if !favorites.is_empty() {
                            values.sort_by_key(|value| !favorites.contains(value.id.as_str()));
                        }
                        let choices = values
                            .into_iter()
                            .map(|value| {
                                let favorite = favorites.contains(value.id.as_str());
                                ConfigChoice {
                                    id: format!("config-{}-{}", option.id, value.id),
                                    label: value.name,
                                    selected: value.id == select.current,
                                    action: Rc::new(ConfigurationSelection {
                                        thread: thread.clone(),
                                        config: option.id.clone(),
                                        value: ConfigSetting::Choice(value.id.clone()),
                                    }),
                                    favorite: model.then(|| FavoriteSelection {
                                        agent: agent.clone(),
                                        config: option.id.to_string(),
                                        value: value.id.to_string(),
                                        selected: favorite,
                                    }),
                                }
                            })
                            .collect();
                        Some((name, choices))
                    })
                    .collect()
            }
            ConfigKind::Boolean(boolean) => vec![(
                String::new(),
                vec![ConfigChoice::boolean(
                    thread.clone(),
                    option.id.clone(),
                    !boolean,
                )],
            )],
        }
    }
}

impl ConfigMenuRenderer {
    fn mode_choices(
        thread: Option<&gpui_kit::Entity<crate::thread::AgentThread>>,
        cx: &mut Context<AgentPanel>,
    ) -> Vec<gpui_kit::AnyElement> {
        let Some(thread) = thread else {
            return Vec::new();
        };
        let Some(modes) = thread.read(cx).configuration().modes().cloned() else {
            return Vec::new();
        };
        let current = thread
            .read(cx)
            .configuration()
            .current_mode()
            .cloned()
            .unwrap_or(modes.current);
        modes
            .choices
            .into_iter()
            .map(|mode| {
                let action = ModeSelection {
                    thread: thread.clone(),
                    mode: mode.id.clone(),
                };
                menu_row(
                    SharedString::from(format!("mode-{}", mode.id)),
                    mode.name,
                    cx,
                )
                .selected(current == mode.id)
                .on_click(
                    cx.listener(move |panel, _, _, cx| panel.on_mode_selected(action.clone(), cx)),
                )
                .into_any_element()
            })
            .collect()
    }
}

pub(super) struct MenuFrame {
    kind: Option<MenuKind>,
    thread: Option<gpui_kit::Entity<crate::thread::AgentThread>>,
    query_input: gpui_kit::component::input::Input,
    query: String,
    highlight: Option<ConfigSetting>,
    model_list: (gpui_kit::ScrollHandle, bool),
    agents: nocterm_ai::AvailableAgents,
    last: Option<String>,
    focus: gpui_kit::FocusHandle,
    favorites: BTreeSet<String>,
    attachment: Option<gpui_kit::AnyElement>,
}

impl ConfigurationSelection {
    pub(super) fn into_parts(
        self,
    ) -> (
        gpui_kit::Entity<crate::thread::AgentThread>,
        ConfigId,
        ConfigSetting,
    ) {
        (self.thread, self.config, self.value)
    }
}

impl ModeSelection {
    pub(super) fn into_parts(self) -> (gpui_kit::Entity<crate::thread::AgentThread>, ModeId) {
        (self.thread, self.mode)
    }
}

impl FavoriteSelection {
    pub(super) fn into_parts(self) -> (String, String, String, bool) {
        (self.agent, self.config, self.value, self.selected)
    }
}

impl MenuFrame {
    pub(super) fn new(
        thread: Option<gpui_kit::Entity<crate::thread::AgentThread>>,
        query: String,
        agents: nocterm_ai::AvailableAgents,
        last: Option<String>,
        focus: gpui_kit::FocusHandle,
        favorites: &nocterm_ai::favorites::AgentStateFile,
        attachment: Option<gpui_kit::AnyElement>,
        menus: &mut super::menu_view::MenuView,
        cx: &gpui_kit::App,
    ) -> Self {
        let favorites = match (thread.as_ref(), menus.current()) {
            (Some(thread), Some(MenuKind::Config(id))) => favorites
                .favorites
                .get(thread.read(cx).document().agent_id())
                .and_then(|options| options.get(id))
                .cloned()
                .unwrap_or_default(),
            _ => BTreeSet::new(),
        };
        Self {
            kind: menus.current().cloned(),
            thread,
            query_input: menus.query_input(),
            query,
            highlight: menus.highlighted_model().cloned(),
            model_list: menus.model_list(),
            agents,
            last,
            focus,
            favorites,
            attachment,
        }
    }
}
