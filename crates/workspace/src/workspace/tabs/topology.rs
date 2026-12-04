//! The single native placement tree and its two subscription lifetimes.
use super::super::docking::{DockPane, TAB_PLACEMENTS};
use super::super::*;
use gpui_kit::component::dock::{DockAreaState, InsertTarget, NodeId};
use std::collections::{HashMap, HashSet};

pub(in crate::workspace) struct DockTopology {
    dock: Entity<DockArea>,
    _events: Subscription,
    _observer: Subscription,
}
impl DockTopology {
    pub(in crate::workspace) fn new(
        dock: Entity<DockArea>,
        events: Subscription,
        observer: Subscription,
    ) -> Self {
        Self {
            dock,
            _events: events,
            _observer: observer,
        }
    }
    pub(super) fn view(&self) -> AnyView {
        self.dock.clone().into()
    }
    pub(super) fn locked(&self, cx: &App) -> bool {
        self.dock.read(cx).is_locked()
    }
    pub(super) fn region_present(&self, placement: DockPlacement, cx: &App) -> bool {
        self.dock.read(cx).has_dock(placement)
    }
    pub(super) fn region_open(&self, placement: DockPlacement, cx: &App) -> bool {
        self.dock.read(cx).is_dock_open(placement)
    }
    pub(super) fn region_size(&self, placement: DockPlacement, cx: &App) -> Option<Pixels> {
        self.dock.read(cx).dock_size(placement)
    }
    pub(super) fn zoomed(&self, cx: &App) -> Option<NodeId> {
        self.dock.read(cx).zoomed_group()
    }
    /// Central navigation must reveal the main pane without hiding the bottom dock.
    pub(super) fn reveal_center(&self, window: &mut Window, cx: &mut App) {
        let dock = self.dock.read(cx);
        let Some(node) = dock.zoomed_group() else {
            return;
        };
        if dock
            .layout(DockPlacement::Bottom)
            .is_some_and(|tree| tree.find_node(node).is_some())
        {
            self.dock
                .update(cx, |dock, cx| dock.set_zoomed_out(window, cx));
        }
    }
    pub(super) fn dump(&self, cx: &App) -> DockAreaState {
        self.dock.read(cx).dump(cx)
    }
    pub(super) fn location(&self, panel: PanelId, cx: &App) -> Option<(DockPlacement, NodeId)> {
        let dock = self.dock.read(cx);
        TAB_PLACEMENTS.into_iter().find_map(|placement| {
            Some((placement, dock.layout(placement)?.find_panel_node(panel)?))
        })
    }
    /// One transient native placement projection; never retained or used as an
    /// authority after this synchronous observation.
    pub(super) fn locations(
        &self,
        capacity: usize,
        cx: &App,
    ) -> HashMap<PanelId, (DockPlacement, NodeId)> {
        let mut locations = HashMap::with_capacity(capacity);
        let dock = self.dock.read(cx);
        for placement in TAB_PLACEMENTS.into_iter().rev() {
            if let Some(tree) = dock.layout(placement) {
                tree.root().walk(&mut |node| {
                    if let PaneRef::Tabs { panels, .. } = node.kind() {
                        locations
                            .extend(panels.iter().map(|panel| (*panel, (placement, node.id()))));
                    }
                });
            }
        }
        locations
    }

    pub(super) fn bottom_panels(&self, cx: &App) -> HashSet<PanelId> {
        let mut bottom = HashSet::new();
        if let Some(tree) = self.dock.read(cx).layout(DockPlacement::Bottom) {
            tree.root().walk(&mut |node| {
                if let PaneRef::Tabs { panels, .. } = node.kind() {
                    bottom.extend(panels.iter().copied());
                }
            });
        }
        bottom
    }

    pub(super) fn only_group(&self, placement: DockPlacement, cx: &App) -> Option<NodeId> {
        let tree = self.dock.read(cx).layout(placement)?;
        let mut only = None;
        let mut multiple = false;
        tree.root().walk(&mut |node| {
            if matches!(node.kind(), PaneRef::Tabs { .. }) {
                multiple |= only.replace(node.id()).is_some();
            }
        });
        if multiple { None } else { only }
    }

    pub(super) fn pane(
        &self,
        placement: DockPlacement,
        node: NodeId,
        cx: &App,
    ) -> Option<DockPane> {
        let dock = self.dock.read(cx);
        let PaneRef::Tabs { panels, active_ix } = dock.layout(placement)?.find_node(node)?.kind()
        else {
            return None;
        };
        Some(DockPane::new(placement, node, panels.to_vec(), active_ix))
    }
    pub(super) fn panes(&self, placement: DockPlacement, cx: &App) -> Vec<DockPane> {
        let dock = self.dock.read(cx);
        let Some(tree) = dock.layout(placement) else {
            return vec![];
        };
        let mut panes = Vec::new();
        tree.root().walk(&mut |node| {
            if let PaneRef::Tabs { panels, active_ix } = node.kind() {
                panes.push(DockPane::new(
                    placement,
                    node.id(),
                    panels.to_vec(),
                    active_ix,
                ));
            }
        });
        panes
    }
    pub(super) fn add(
        &self,
        item: Entity<crate::dock_item::DockItem>,
        placement: DockPlacement,
        target: Option<NodeId>,
        height: Option<Pixels>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.dock.update(cx, |dock, cx| {
            let panel = panel_handle(item);
            if let Some(node) = target {
                dock.add_panel_view_to_group(panel, node, window, cx);
            } else {
                dock.add_panel_view(panel, placement, height, window, cx);
            }
        });
    }
    pub(super) fn remove(
        &self,
        item: Entity<crate::dock_item::DockItem>,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.dock
            .update(cx, |dock, cx| dock.remove_panel(item, window, cx));
    }
    pub(super) fn select(&self, panel: PanelId, window: &mut Window, cx: &mut App) {
        self.dock
            .update(cx, |dock, cx| dock.select_panel(panel, window, cx));
    }
    pub(super) fn move_panel(
        &self,
        panel: PanelId,
        target: InsertTarget,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.dock
            .update(cx, |dock, cx| dock.move_panel(panel, target, window, cx));
    }
    pub(super) fn toggle(&self, placement: DockPlacement, window: &mut Window, cx: &mut App) {
        self.dock
            .update(cx, |dock, cx| dock.toggle_dock(placement, window, cx));
    }
    pub(super) fn remove_region(
        &self,
        placement: DockPlacement,
        window: &mut Window,
        cx: &mut App,
    ) {
        self.dock
            .update(cx, |dock, cx| dock.remove_dock(placement, window, cx));
    }
}
