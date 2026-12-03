//! Original-host container discovery, filtering and exact resource selection.
use super::{
    container_row,
    inventory::{Inventory, InventoryList, RowContent},
};
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, DispatchPhase, Entity, EventEmitter, FocusHandle,
    Focusable as _, HitboxBehavior, IntoElement, IsZero, ListSizingBehavior, ListState, Pixels,
    Render, ScrollWheelEvent, Subscription, Task, Window,
    base::TestSupportExt as _,
    canvas,
    component::{
        ActiveTheme as _, Disableable as _, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex,
        input::{Input, InputEvent, InputState},
        v_flex,
    },
    div, list,
    prelude::*,
    px,
};
use nocterm_containers::Engine;
use nocterm_project_model::HostLocator;
use nocterm_project_providers::{ProjectPreparation, ProjectSetupError};
use nocterm_workspace_ports::ProjectCreationSource;
use std::sync::Arc;
pub(super) enum ContainerPickerEvent {
    Changed,
    Inventory,
}
struct Selection {
    engine: Engine,
    id: String,
    name: Option<String>,
}

pub(super) struct ContainerPicker {
    source: ProjectCreationSource,
    preparation: Option<Arc<dyn ProjectPreparation>>,
    inventory: InventoryList,
    discovery: Option<Task<()>>,
    discovered: bool,
    error: Option<ProjectSetupError>,
    search: Entity<InputState>,
    selected: Option<Selection>,
    locked: bool,
    _subscriptions: Vec<Subscription>,
}
impl EventEmitter<ContainerPickerEvent> for ContainerPicker {}
impl ContainerPicker {
    pub(super) fn new(
        source: ProjectCreationSource,
        preparation: Option<Arc<dyn ProjectPreparation>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| {
            InputState::new(window, cx).placeholder("Name, image, container ID or engine")
        });
        let subscription = cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify();
            }
        });
        Self {
            source,
            preparation,
            inventory: InventoryList::default(),
            discovery: None,
            discovered: false,
            error: None,
            search,
            selected: None,
            locked: false,
            _subscriptions: vec![subscription],
        }
    }
    pub(super) fn inventory(&self) -> &Inventory {
        self.inventory.inventory()
    }
    pub(super) fn selected(&self) -> Option<(Engine, String)> {
        self.selected
            .as_ref()
            .map(|selection| (selection.engine, selection.id.clone()))
    }
    pub(super) fn focus(&self, cx: &App) -> FocusHandle {
        self.search.focus_handle(cx)
    }
    pub(super) fn lock(&mut self, locked: bool, cx: &mut Context<Self>) {
        self.locked = locked;
        cx.notify();
    }
    pub(super) fn set_demand(&mut self, needed: bool, cx: &mut Context<Self>) {
        if needed {
            if !self.discovered {
                self.discover(cx);
            }
        } else {
            self.cancel_discovery(cx);
        }
    }

    pub(super) fn loading(&self) -> bool {
        self.discovery.is_some()
    }

    pub(super) fn cancel_discovery(&mut self, cx: &mut Context<Self>) {
        if self.discovery.take().is_some() {
            cx.emit(ContainerPickerEvent::Inventory);
            cx.notify();
        }
    }

    fn discover(&mut self, cx: &mut Context<Self>) {
        let Some(preparation) = self.preparation.clone() else {
            return;
        };
        let Some(exec) = self.source.executor() else {
            return;
        };
        if self.loading() || self.locked {
            return;
        }
        self.error = None;
        self.discovery = Some(cx.spawn(async move |this, cx| {
            let result = cx
                .background_executor()
                .spawn(async move { preparation.discover(exec).await.map(Inventory::new) })
                .await;
            let _ = this.update(cx, |this, cx| {
                this.discovery.take();
                this.discovered = true;
                match result {
                    Ok(inventory) => {
                        if let Some(selection) = &mut this.selected {
                            selection.name = inventory
                                .container_name(selection.engine, &selection.id)
                                .map(str::to_owned);
                        }
                        this.inventory.replace(inventory);
                    }
                    Err(error) => this.error = Some(error),
                };
                cx.emit(ContainerPickerEvent::Inventory);
                cx.notify();
            });
        }));
        cx.emit(ContainerPickerEvent::Inventory);
        cx.notify();
    }
    fn render_inventory(&self, height: Pixels, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let (inventory, rows, scroll) = self.inventory.visible_source();
        let wheel = wheel_scroll(scroll.clone());
        div()
            .id("project-container-list")
            .test_support()
            .relative()
            .w_full()
            .min_w_0()
            .max_h(height)
            .child(
                list(
                    scroll,
                    cx.processor(move |this, index, _, cx| {
                        let item = match inventory.content(rows[index]) {
                            RowContent::Status(engine, error) => {
                                Self::status_row(engine, error, cx)
                            }
                            RowContent::Container(engine, container, image_label) => this
                                .container_row(engine, container, image_label, cx)
                                .into_any_element(),
                        };
                        div()
                            .w_full()
                            .min_w_0()
                            .when(index + 1 < rows.len(), |row| row.pb_1())
                            .child(item)
                            .into_any_element()
                    }),
                )
                .with_sizing_behavior(ListSizingBehavior::Infer)
                .w_full()
                .max_h(height),
            )
            .child(wheel)
    }

    fn status_row(
        engine: Engine,
        error: Option<&nocterm_containers::ContainersError>,
        cx: &App,
    ) -> AnyElement {
        let label = engine.name();
        let row = div().text_xs().text_color(cx.theme().muted_foreground);
        match error {
            Some(error) => row
                .id(gpui_kit::SharedString::from(format!(
                    "project-container-engine-error-{label}"
                )))
                .test_support()
                .child(format!("{label}: {error}"))
                .into_any_element(),
            None => row
                .child(format!("{label}: no containers"))
                .into_any_element(),
        }
    }

    fn selected_summary(selection: &Selection) -> impl IntoElement + use<> {
        let Selection { engine, id, name } = selection;
        let name = name.as_deref().unwrap_or("Unavailable container");
        let full = format!("Selected {name} · {engine:?}: {id}");
        let tooltip = full.clone();
        let compact = id.chars().take(12).collect::<String>();
        h_flex()
            .id("project-container-selected")
            .test_support()
            .w_full()
            .min_w_0()
            .gap_2()
            .aria_label(full)
            .tooltip(move |window, cx| {
                gpui_kit::component::tooltip::Tooltip::new(tooltip.clone()).build(window, cx)
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .text_xs()
                    .child(format!("Selected: {name}")),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .text_xs()
                    .child(format!("{engine:?} · {compact}")),
            )
    }
    fn container_row(
        &self,
        engine: Engine,
        container: &nocterm_containers::Container,
        image_label: String,
        cx: &mut Context<Self>,
    ) -> Button {
        let id = container.id.clone();
        let selected = self
            .selected
            .as_ref()
            .is_some_and(|selection| selection.engine == engine && selection.id == id);
        container_row::ContainerRow::new(container, image_label, engine.name(), selected)
            .render(cx)
            .disabled(self.locked)
            .on_click(cx.listener(move |this, _, _, cx| {
                if !this
                    .selected
                    .as_ref()
                    .is_some_and(|selection| selection.engine == engine && selection.id == id)
                {
                    let name = this
                        .inventory
                        .inventory()
                        .container_name(engine, &id)
                        .map(str::to_owned);
                    this.selected = Some(Selection {
                        engine,
                        id: id.clone(),
                        name,
                    });
                    cx.emit(ContainerPickerEvent::Changed);
                    cx.notify();
                }
            }))
    }
}
impl Render for ContainerPicker {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let height = (window.viewport_size().height - px(520.))
            .max(px(80.))
            .min(px(200.));
        let query = self.search.read(cx).value();
        let matches = self.inventory.prepare(&query);
        v_flex().gap_1().w_full().min_w_0()
            .child(h_flex().justify_between().child(div().text_sm().font_medium().child(if matches!(self.source.parent().host(), HostLocator::Local) { "Containers on this computer" } else { "Containers on this server" }))
                .child(Button::new("project-container-refresh").ghost().xsmall().label("Refresh").disabled(self.loading() || self.locked).on_click(cx.listener(|this, _, _, cx| this.discover(cx)))))
            .child(div().id("project-container-search").test_support().child(Input::new(&self.search).id("input").aria_label("Search containers").small().disabled(self.locked)))
            .when_some(self.selected.as_ref(), |view, selection| view.child(Self::selected_summary(selection)))
            .when(self.loading(), |view| view.child(div().text_xs().text_color(cx.theme().muted_foreground).child("Loading Docker and Podman containers…")))
            .when(self.source.executor().is_none(), |view| view.child(div().text_xs().text_color(cx.theme().muted_foreground).child("This session does not offer command execution. Reconnect to list containers.")))
            .when(!matches && !self.loading() && !query.is_empty(), |view| view.child(div().id("project-container-no-matches").test_support().text_xs().child("No containers match this search. Clear the search to see all containers.")))
            .child(self.render_inventory(height, cx))
            .when_some(self.error.as_ref(), |view, error| view.child(nocterm_ui::form::error_text(error.to_string(), cx)))
    }
}

fn wheel_scroll(scroll: ListState) -> impl IntoElement {
    canvas(
        |bounds, window, _| window.insert_hitbox(bounds, HitboxBehavior::Normal),
        move |_, hitbox, window, _| {
            let line_height = window.line_height();
            let view = window.current_view();
            window.on_mouse_event(move |event: &ScrollWheelEvent, phase, window, cx| {
                if phase != DispatchPhase::Bubble || !hitbox.should_handle_scroll(window) {
                    return;
                }
                let delta = event.delta.pixel_delta(line_height);
                if event.delta.precise() && !delta.y.is_zero() {
                    return;
                }
                let vertical = if delta.y.is_zero() { delta.x } else { delta.y };
                if scroll.scroll_wheel_pixels(vertical) {
                    cx.notify(view);
                    cx.stop_propagation();
                }
            });
        },
    )
    .absolute()
    .inset_0()
}
