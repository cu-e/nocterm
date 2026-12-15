//! Configuration/search controls, usage-card lifetimes and one cancellable clipboard export.
use super::{AgentPanel, MenuKind};
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable, ScrollHandle, SharedString,
    Subscription, Window,
    component::{
        Sizable as _,
        input::{Input, InputEvent, InputState},
    },
};
use nocterm_ai::model::controls::ConfigSetting;

pub(super) struct MenuView {
    menu: Option<MenuKind>,
    usage_focus: FocusHandle,
    search: Entity<InputState>,
    model: Option<ConfigSetting>,
    model_scroll: ScrollHandle,
    reveal_model: bool,
    attachment_search: Entity<InputState>,
    _bindings: Vec<Subscription>,
    copy: Option<gpui_kit::Task<()>>,
}
impl MenuView {
    pub(super) fn new(
        composer_focus: FocusHandle,
        window: &mut Window,
        cx: &mut Context<AgentPanel>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(window, cx).placeholder("Search models…"));
        let attachment_search =
            cx.new(|cx| InputState::new(window, cx).placeholder("Search servers and terminals…"));
        let usage_focus = cx.focus_handle();
        let bindings = vec![
            cx.subscribe(&search, |panel, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    panel.menus.reset_model();
                    panel.on_config_query_changed(cx);
                }
            }),
            cx.subscribe(&attachment_search, |panel, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    panel.on_config_query_changed(cx);
                }
            }),
            cx.on_focus_out(&usage_focus, window, |panel, _, _, cx| {
                panel.on_usage_dismiss_requested(cx);
            }),
            cx.on_focus_out(&composer_focus, window, |panel, _, window, cx| {
                panel.on_usage_focus_changed(window, cx);
            }),
        ];
        Self {
            menu: None,
            usage_focus,
            search,
            model: None,
            model_scroll: ScrollHandle::new(),
            reveal_model: true,
            attachment_search,
            _bindings: bindings,
            copy: None,
        }
    }
    pub(super) fn current(&self) -> Option<&MenuKind> {
        self.menu.as_ref()
    }
    pub(super) fn copying(&self) -> bool {
        self.copy.is_some()
    }
    pub(super) fn retain_copy(&mut self, task: gpui_kit::Task<()>) {
        self.copy = Some(task);
    }
    pub(super) fn finish_copy(&mut self) {
        self.copy = None;
    }
    pub(super) fn is_open(&self, kind: &MenuKind) -> bool {
        self.menu.as_ref() == Some(kind)
    }
    pub(super) fn open(&mut self, kind: MenuKind) {
        if !self.is_open(&kind) {
            self.reset();
        }
        self.menu = Some(kind);
    }
    pub(super) fn reset(&mut self) {
        if matches!(self.menu, Some(MenuKind::Config(_))) {
            self.model_scroll = ScrollHandle::new();
        }
        self.reset_model();
        self.menu = None;
    }
    pub(super) fn close_if_same(&mut self, kind: &MenuKind) -> bool {
        if !self.is_open(kind) {
            return false;
        }
        self.reset();
        true
    }
    pub(super) fn toggle(&mut self, kind: MenuKind) {
        if !self.close_if_same(&kind) {
            self.open(kind);
        }
    }
    pub(super) fn dismiss_usage(&mut self) -> bool {
        self.close_if_same(&MenuKind::Usage)
    }
    pub(super) fn usage_focus(&self) -> &FocusHandle {
        &self.usage_focus
    }
    pub(super) fn usage_contains_focus(&self, window: &Window, cx: &App) -> bool {
        self.usage_focus.contains_focused(window, cx)
    }
    pub(super) fn open_with_window(&mut self, kind: MenuKind, window: &mut Window, cx: &mut App) {
        if kind == MenuKind::Context && !self.is_open(&kind) {
            self.clear_attachment_query(window, cx);
        }
        self.open(kind);
    }
    fn clear_attachment_query(&self, window: &mut Window, cx: &mut App) {
        if !self.attachment_search.read(cx).value().is_empty() {
            self.attachment_search
                .update(cx, |input, cx| input.set_value("", window, cx));
        }
    }
    pub(super) fn attachment_focus(&self, cx: &App) -> FocusHandle {
        self.attachment_search.read(cx).focus_handle(cx)
    }
    pub(super) fn model_focus(&self, cx: &App) -> FocusHandle {
        self.search.read(cx).focus_handle(cx)
    }
    fn reset_model(&mut self) {
        self.model = None;
        self.reveal_model = true;
    }
    pub(super) fn highlighted_model(&self) -> Option<&ConfigSetting> {
        self.model.as_ref()
    }
    pub(super) fn highlight_model(&mut self, value: ConfigSetting) {
        self.model = Some(value);
        self.reveal_model = true;
    }
    pub(super) fn model_list(&mut self) -> (ScrollHandle, bool) {
        (
            self.model_scroll.clone(),
            std::mem::take(&mut self.reveal_model),
        )
    }
    pub(super) fn query(&self, cx: &App) -> SharedString {
        if self.is_open(&MenuKind::Context) {
            return self.attachment_search.read(cx).value();
        }
        self.search.read(cx).value()
    }
    pub(super) fn query_input(&self) -> Input {
        if self.is_open(&MenuKind::Context) {
            Input::new(&self.attachment_search)
                .id("attachment-query")
                .small()
        } else {
            Input::new(&self.search).id("model-query").small()
        }
    }
}
