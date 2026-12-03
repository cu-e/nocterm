//! The panel retains ordered IDs and lays out only the viewport and its overdraw.
mod row;
use crate::Installed;
use gpui_kit::{
    AnyElement, App, ClickEvent, DispatchPhase, HitboxBehavior, IsZero, ListAlignment, ListState,
    ScrollWheelEvent, WeakEntity, Window,
    base::TestSupportExt as _,
    canvas,
    component::{
        ActiveTheme as _, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        v_flex,
    },
    div, list,
    prelude::*,
    px,
};
use nocterm_project_model::{Catalog, ProjectId};
use nocterm_ui::IconName;
use nocterm_workspace::Workspace;
use nocterm_workspace_ports::ProjectParentDescriptor;
use row::ProjectRow;
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Row {
    Current,
    Project(ProjectId),
    Other { count: usize, folded: bool },
    Empty { searching: bool },
}

pub(super) struct ProjectLibrary {
    rows: Rc<Vec<Row>>,
    scroll: ListState,
    folded: bool,
    dirty: bool,
}
impl Default for ProjectLibrary {
    fn default() -> Self {
        Self {
            rows: Rc::default(),
            scroll: ListState::new(0, ListAlignment::Top, px(100.)),
            folded: false,
            dirty: true,
        }
    }
}
impl ProjectLibrary {
    pub(super) fn invalidate(&mut self) {
        self.dirty = true;
    }

    pub(super) fn catalog_changed(&mut self) {
        // The same ID can acquire or lose a server caption when its target changes.
        self.scroll.remeasure_items(0..self.rows.len());
        self.invalidate();
    }

    pub(super) fn needs_projection(&self) -> bool {
        self.dirty
    }

    pub(super) fn toggle_other(&mut self) {
        self.folded = !self.folded;
        self.invalidate();
    }

    pub(super) fn prepare(
        &mut self,
        catalog: &Catalog,
        parent: Option<&ProjectParentDescriptor>,
        query: &str,
    ) {
        let parent_key = parent.and_then(|parent| parent.host().parent_key().ok());
        let groups = catalog.partition_by(parent_key.as_ref(), query, |target| {
            crate::location::host(target).and_then(|host| host.parent_key().ok())
        });
        let mut rows = Vec::new();
        if !groups.current.is_empty() {
            rows.push(Row::Current);
            rows.extend(
                groups
                    .current
                    .into_iter()
                    .map(|project| Row::Project(project.id())),
            );
        }
        if !groups.other.is_empty() {
            rows.push(Row::Other {
                count: groups.other.len(),
                folded: self.folded,
            });
            if !self.folded {
                rows.extend(
                    groups
                        .other
                        .into_iter()
                        .map(|project| Row::Project(project.id())),
                );
            }
        }
        if rows.is_empty() {
            rows.push(Row::Empty {
                searching: !query.trim().is_empty(),
            });
        }

        self.dirty = false;
        if rows != *self.rows {
            let offset = self.scroll.logical_scroll_top();
            // Actual measured row heights replace the initial extent estimate.
            self.scroll.reset_with_uniform_height(rows.len(), px(52.));
            self.scroll.scroll_to(offset);
            self.rows = Rc::new(rows);
        }
    }

    pub(super) fn render(
        &self,
        installed: Installed,
        workspace: WeakEntity<Workspace>,
        on_toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> AnyElement {
        let rows = self.rows.clone();
        let on_toggle = Rc::new(on_toggle);
        div()
            .id("projects-list")
            .test_support()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                list(self.scroll.clone(), move |index, _, cx| match rows[index] {
                    Row::Current => div()
                        .px_3()
                        .pt_2()
                        .pb_1()
                        .text_xs()
                        .font_medium()
                        .text_color(cx.theme().muted_foreground)
                        .child("For this host")
                        .into_any_element(),
                    Row::Project(id) => installed.catalog(cx).get(id).map_or_else(
                        || div().into_any_element(),
                        |definition| {
                            v_flex()
                                .w_full()
                                .min_w_0()
                                .child(ProjectRow::new(
                                    definition.clone(),
                                    installed.clone(),
                                    workspace.clone(),
                                ))
                                .into_any_element()
                        },
                    ),
                    Row::Other { count, folded } => {
                        let on_toggle = on_toggle.clone();
                        Button::new("projects-other")
                            .ghost()
                            .small()
                            .w_full()
                            .justify_start()
                            .icon(if folded {
                                IconName::ChevronRight
                            } else {
                                IconName::ChevronDown
                            })
                            .label(format!("All other workspaces ({count})"))
                            .on_click(move |event, window, cx| on_toggle(event, window, cx))
                            .into_any_element()
                    }
                    Row::Empty { searching } => div()
                        .px_3()
                        .py_4()
                        .text_sm()
                        .text_color(cx.theme().muted_foreground)
                        .child(if searching {
                            "No matching workspaces."
                        } else {
                            "Use + to create a workspace on this host."
                        })
                        .into_any_element(),
                })
                .size_full(),
            )
            .child(self.wheel_scroll())
            .into_any_element()
    }

    fn wheel_scroll(&self) -> impl IntoElement + use<> {
        let scroll = self.scroll.clone();
        // Match the previous overflow scroll container's line height and axis fallback.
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
}
