//! Prepared presentation rows and the viewport that measures them.
use std::{collections::HashSet, rc::Rc};

use gpui_kit::{
    AnyElement, Context, DispatchPhase, HitboxBehavior, IsZero, ListAlignment, ListState,
    ScrollWheelEvent, base::TestSupportExt as _, canvas, div, list, prelude::*, px,
};
use nocterm_containers::{Container, Image, Snapshot};

use super::{ContainersPanel, Fold, Kind, Subject};
use crate::ops::{self, Op};

pub(super) enum Row {
    Section {
        fold: Fold,
        title: &'static str,
        count: usize,
    },
    Project {
        subject: Rc<Subject>,
        running: usize,
        ops: Vec<Op>,
    },
    Container(Container),
    Image(Image),
    Empty(&'static str),
}

impl Row {
    fn same_as(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Section { fold: a, .. }, Self::Section { fold: b, .. }) => a == b,
            (Self::Project { subject: a, .. }, Self::Project { subject: b, .. }) => {
                a.name == b.name
            }
            (Self::Container(a), Self::Container(b)) => a.id == b.id,
            (Self::Image(a), Self::Image(b)) => {
                a.id == b.id && a.repository == b.repository && a.tag == b.tag
            }
            (Self::Empty(a), Self::Empty(b)) => a == b,
            _ => false,
        }
    }
}

pub(super) struct ContainerList {
    rows: Rc<Vec<Row>>,
    scroll: ListState,
    dirty: bool,
}

impl Default for ContainerList {
    fn default() -> Self {
        Self {
            rows: Rc::default(),
            scroll: ListState::new(0, ListAlignment::Top, px(96.)),
            dirty: true,
        }
    }
}

impl ContainerList {
    pub(super) fn invalidate(&mut self) {
        self.dirty = true;
    }

    pub(super) fn prepare(&mut self, snapshot: &Snapshot, folded: &HashSet<Fold>) {
        if !self.dirty {
            return;
        }
        let rows = display_rows(snapshot, folded);
        let mut anchor = self.scroll.logical_scroll_top();
        if let Some(previous) = self.rows.get(anchor.item_ix) {
            if let Some(position) = rows.iter().position(|row| row.same_as(previous)) {
                anchor.item_ix = position;
            } else {
                anchor.item_ix = anchor.item_ix.min(rows.len().saturating_sub(1));
                anchor.offset_in_item = px(0.);
            }
        }
        self.scroll.reset_with_uniform_height(rows.len(), px(36.));
        self.scroll.scroll_to(anchor);
        self.rows = Rc::new(rows);
        self.dirty = false;
    }

    pub(super) fn render(&self, cx: &mut Context<ContainersPanel>) -> AnyElement {
        let rows = self.rows.clone();
        let panel = cx.entity().downgrade();
        div()
            .id("containers-list")
            .test_support()
            .relative()
            .flex_1()
            .min_h_0()
            .child(
                list(self.scroll.clone(), move |index, _, cx| {
                    panel.update(cx, |panel, cx| {
                        let row = &rows[index];
                        let indented = matches!(row, Row::Container(container) if container.project.is_some());
                        div()
                            .w_full()
                            .min_w_0()
                            .when(index + 1 < rows.len(), |row| row.pb_px())
                            .when(index + 1 == rows.len(), |row| row.pb_1())
                            .when(indented, |row| row.pl_3())
                            .child(panel.render_row(row, cx))
                            .into_any_element()
                    }).unwrap_or_else(|_| div().into_any_element())
                })
                .size_full(),
            )
            .child(self.wheel_scroll())
            .into_any_element()
    }

    fn wheel_scroll(&self) -> impl IntoElement + use<> {
        let scroll = self.scroll.clone();
        // Preserve the overflow container's line height and horizontal fallback.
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

fn display_rows(snapshot: &Snapshot, folded: &HashSet<Fold>) -> Vec<Row> {
    let mut rows = vec![Row::Section {
        fold: Fold::Containers,
        title: "Containers",
        count: snapshot.containers.len(),
    }];
    if !folded.contains(&Fold::Containers) {
        if snapshot.containers.is_empty() {
            rows.push(Row::Empty("No containers."));
        }
        for group in snapshot.groups() {
            if let Some(project) = group.project {
                let project = project.to_owned();
                let collapsed = folded.contains(&Fold::Project(project.clone()));
                rows.push(Row::Project {
                    subject: Rc::new(Subject {
                        kind: Kind::Project,
                        name: project,
                        ids: group.ids(),
                    }),
                    running: group.running(),
                    ops: ops::for_project(&group),
                });
                if collapsed {
                    continue;
                }
            }
            rows.extend(group.containers.into_iter().cloned().map(Row::Container));
        }
    }
    rows.push(Row::Section {
        fold: Fold::Images,
        title: "Images",
        count: snapshot.images.len(),
    });
    if !folded.contains(&Fold::Images) {
        if snapshot.images.is_empty() {
            rows.push(Row::Empty("No images."));
        }
        let mut images: Vec<_> = snapshot.images.iter().collect();
        images.sort_by_cached_key(|image| (image.repository.is_none(), image.name()));
        rows.extend(images.into_iter().cloned().map(Row::Image));
    }
    rows
}
