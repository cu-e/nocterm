//! Lazy, source-specific settings page. The saved-profile list lives only
//! while the saved action is selected, and follows committed profile edits.
use super::{TabAction, TabBar, TabSettings};
use crate::choice::{ConnectionChoice, choices};
use gpui_kit::{
    App, Context, Entity, FocusHandle, Focusable, Subscription, Window,
    base::RadioGroup,
    component::{
        ActiveTheme as _, Sizable as _,
        radio::Radio,
        select::{SearchableVec, Select, SelectEvent, SelectState},
        v_flex,
    },
    div,
    prelude::*,
};
use nocterm_ui::{IconName, SettingsPage, SettingsPageContext, SettingsPageSpec, form};

pub(super) fn page(bar: TabBar) -> SettingsPageSpec {
    SettingsPageSpec::contextual("tabs", "Tabs", move |context, window, cx| {
        cx.new(|cx| Page::new(context, bar.clone(), window, cx))
    })
    .with_icon(IconName::PanelTop)
}

type Profiles = SearchableVec<ConnectionChoice>;

struct Picker {
    widget: Entity<SelectState<Profiles>>,
    account: Option<String>,
    empty: bool,
    _subscriptions: [Subscription; 2],
}

struct Page {
    context: SettingsPageContext,
    bar: TabBar,
    focus: FocusHandle,
    picker: Option<Picker>,
    _subscription: Subscription,
}

impl Page {
    fn new(
        context: SettingsPageContext,
        bar: TabBar,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        context.settings().register::<TabSettings>(cx);
        let weak = cx.weak_entity();
        let host = window.window_handle();
        let subscription = context
            .settings()
            .observe_section::<TabSettings>(cx, move |cx| {
                let _ = host.update(cx, |_, window, cx| {
                    let _ = weak.update(cx, |page, cx| page.sync(window, cx));
                });
            });
        let mut page = Self {
            context,
            bar,
            focus: cx.focus_handle(),
            picker: None,
            _subscription: subscription,
        };
        page.sync(window, cx);
        page
    }

    fn sync(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let settings = self.context.settings().setting::<TabSettings>(cx);
        if settings.double_click != TabAction::Saved {
            self.picker = None;
        } else if let Some(picker) = &self.picker {
            let id = self.bar.selected(settings, cx).map(|profile| profile.id);
            if picker.widget.read(cx).selected_value().copied() != id {
                picker.widget.update(cx, |widget, cx| match id {
                    Some(id) => widget.set_selected_value(&id, window, cx),
                    None => widget.set_selected_index(None, window, cx),
                });
            }
        } else {
            self.picker = self.build_picker(window, cx);
        }
        cx.notify();
    }

    fn build_picker(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Picker> {
        let installed = self.bar.installed.as_ref()?;
        let publications = installed
            .connections()
            .update(cx, |store, cx| store.publications(cx));
        let changed = cx.observe_in(&publications, window, |this, _, window, cx| {
            this.picker = this.build_picker(window, cx);
            cx.notify();
        });
        let account = self.bar.account.as_ref().and_then(|current| current());
        let options = choices(None, installed, cx);
        let empty = options.is_empty();
        let id = self
            .bar
            .selected(self.context.settings().setting::<TabSettings>(cx), cx)
            .map(|profile| profile.id);
        let widget = cx.new(|cx| {
            let mut select =
                SelectState::new(SearchableVec::new(options), None, window, cx).searchable(true);
            if let Some(id) = id {
                select.set_selected_value(&id, window, cx);
            }
            select
        });
        let confirmed = cx.subscribe(&widget, |this, _, event: &SelectEvent<Profiles>, cx| {
            let SelectEvent::Confirm(Some(id)) = event else {
                return;
            };
            let Some(picker) = &this.picker else { return };
            let account = picker.account.clone();
            let id = id.to_string();
            let selection = TabSettings {
                double_click: TabAction::Saved,
                profile: Some(id),
                account,
            };
            if this.bar.selected(&selection, cx).is_some() {
                this.save(move |settings| *settings = selection, cx);
            }
        });
        Some(Picker {
            widget,
            account,
            empty,
            _subscriptions: [changed, confirmed],
        })
    }

    fn save(&self, edit: impl FnOnce(&mut TabSettings) + 'static, cx: &mut App) {
        let task = self.context.settings().update(cx, edit);
        self.context.feedback().report(task, cx);
    }

    fn actions(&self, selected: TabAction, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let actions = [
            (
                TabAction::Active,
                "tabs.active",
                "Active connection",
                "Start another session on the server in the selected tab.",
            ),
            (
                TabAction::Last,
                "tabs.last",
                "Last connection",
                "Reopen the most recent saved or quick connection.",
            ),
            (
                TabAction::Local,
                "tabs.local",
                "Local terminal",
                "Open your local shell in the main pane.",
            ),
            (
                TabAction::Saved,
                "tabs.saved",
                "Saved connection",
                "Always open the server you choose below.",
            ),
        ];
        RadioGroup::new("tab-double-click")
            .flex()
            .flex_col()
            .w_full()
            .gap_3()
            .py_2()
            .children(actions.into_iter().map(|(action, id, label, description)| {
                Radio::new(id)
                    .small()
                    .w_full()
                    .label(label)
                    .checked(selected == action)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(description),
                    )
                    .on_change(cx.listener(move |this, _, _, cx| {
                        this.save(move |settings| settings.double_click = action, cx);
                    }))
            }))
    }
}

impl Focusable for Page {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl SettingsPage for Page {}
impl Render for Page {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let settings = self.context.settings().setting::<TabSettings>(cx);
        let selected = settings.double_click;
        let saved = settings.profile.is_some();
        let actions = self.actions(selected, cx);
        let mut rows = vec![actions.into_any_element()];
        if let Some(picker) = &self.picker {
            let missing = saved && picker.widget.read(cx).selected_value().is_none();
            let placeholder = if picker.empty {
                "No saved connections"
            } else {
                "Choose a connection"
            };
            rows.push(form::stacked_row(
                "Server",
                "Search this window’s connections by name or address.",
                Select::new(&picker.widget)
                    .id("tabs.profile")
                    .accessibility_label("Saved connection")
                    .placeholder(placeholder)
                    .disabled(picker.empty)
                    .w_full(),
                missing.then(|| "The selected connection is unavailable in this window.".into()),
                cx,
            ));
        } else if selected == TabAction::Saved {
            rows.push(form::error_text(
                "Saved connections are unavailable in this window.",
                cx,
            ));
        }
        v_flex()
            .w_full()
            .child(form::page_header(
                "Tabs",
                Some("Double-click empty space in the main tab bar to start a new session.".into()),
                cx,
            ))
            .child(form::section("Open a new tab with", rows, cx))
    }
}
