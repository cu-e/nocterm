//! What the editor shows of one layout, derived from the settings, and kept until they change.

use std::{collections::BTreeSet, rc::Rc, sync::Arc};

use nocterm_plugin_enablement::PluginEnablement;
use nocterm_plugin_model::{
    ContributionId, ContributionKind, GroupId, GroupSpec, PluginId, PluginSet, Zone,
};
use nocterm_window_layout::{
    BuiltIn, LayoutSettings, PresetId, ResolvedGroup, ResolvedItem, ResolvedLayout, ResolvedMember,
    Slot, Subject, select,
};

/// A layout the picker offers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Choice {
    id: PresetId,
    name: String,
    built_in: bool,
    /// The layout the windows show.
    in_use: bool,
}

impl Choice {
    pub(crate) fn id(&self) -> &PresetId {
        &self.id
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn in_use(&self) -> bool {
        self.in_use
    }
}

/// The layout the editor shows, resolved with every plugin enabled so that nothing the user
/// can edit is hidden, and the plugins that are in fact disabled.
#[derive(Clone, Debug)]
pub(crate) struct Snapshot {
    shown: PresetId,
    name: String,
    built_in: bool,
    in_use: bool,
    choices: Vec<Choice>,
    layout: ResolvedLayout,
    /// Contributions the layout leaves out of the bar, in catalog order.
    tray: Vec<ContributionId>,
    /// Ids in the tray that this application does not know.
    unknown: Vec<ContributionId>,
    disabled: BTreeSet<PluginId>,
    groups: Vec<GroupSpec>,
}

impl Snapshot {
    /// `shown` is the layout to show; `None` follows the one in use.
    pub(crate) fn new(
        settings: &LayoutSettings,
        enablement: &PluginEnablement,
        legacy_swapped: bool,
        shown: Option<&PresetId>,
        catalog: &PluginSet,
    ) -> Self {
        let in_use_id = select(settings, legacy_swapped);
        let shown = shown
            .filter(|id| BuiltIn::of(id).is_some() || settings.exists(id))
            .cloned()
            .unwrap_or_else(|| in_use_id.clone());
        let built_in = BuiltIn::of(&shown);
        let name = match built_in {
            Some(built_in) => built_in.name().to_owned(),
            None => settings
                .preset(&shown)
                .map(|preset| preset.name.clone())
                .unwrap_or_default(),
        };
        let layout = settings.resolve(&shown, catalog, &BTreeSet::new());
        // Toolbars are shown and hidden from the status bar's menu, not arranged here.
        let tray = catalog
            .entries()
            .filter(|contribution| contribution.kind() != ContributionKind::Toolbar)
            .filter(|contribution| !layout.is_placed(contribution.id()))
            .map(|contribution| contribution.id().clone())
            .collect();
        let unknown = settings
            .preset(&shown)
            .map(|preset| {
                preset
                    .tray
                    .iter()
                    .filter(|id| catalog.contribution(id).is_none())
                    .cloned()
                    .collect()
            })
            .unwrap_or_default();
        let choices = BuiltIn::ALL
            .into_iter()
            .map(|built_in| (built_in.id(), built_in.name().to_owned(), true))
            .chain(
                settings
                    .presets
                    .iter()
                    .map(|preset| (preset.id.clone(), preset.name.clone(), false)),
            )
            .map(|(id, name, built_in)| Choice {
                in_use: id == in_use_id,
                id,
                name,
                built_in,
            })
            .collect();
        Self {
            in_use: shown == in_use_id,
            shown,
            name,
            built_in: built_in.is_some(),
            choices,
            layout,
            tray,
            unknown,
            disabled: enablement.effective_disabled(catalog.catalog()),
            groups: catalog.groups().to_vec(),
        }
    }

    pub(crate) fn shown(&self) -> &PresetId {
        &self.shown
    }

    pub(crate) fn name(&self) -> &str {
        &self.name
    }

    pub(crate) fn built_in(&self) -> bool {
        self.built_in
    }

    pub(crate) fn choices(&self) -> &[Choice] {
        &self.choices
    }

    pub(crate) fn layout(&self) -> &ResolvedLayout {
        &self.layout
    }

    pub(crate) fn tray(&self) -> &[ContributionId] {
        &self.tray
    }

    pub(crate) fn unknown(&self) -> &[ContributionId] {
        &self.unknown
    }

    /// The groups a panel can be put in: the groups of the bar in bar order, then the
    /// catalog's groups the bar leaves out. A panel on its own is not a group to join.
    pub(crate) fn group_choices(&self) -> Vec<(GroupId, String)> {
        let placed = self
            .layout
            .groups()
            .filter(|group| !group.is_solo())
            .map(|group| (group.id().clone(), self.group_title(group)));
        let unplaced = self
            .groups
            .iter()
            .filter(|spec| self.zone_of_group(&spec.id).is_none())
            .map(|spec| (spec.id.clone(), spec.title.to_owned()));
        placed.chain(unplaced).collect()
    }

    /// The name the user sees for a group: the one they gave it, else the catalog's title.
    pub(crate) fn group_title(&self, group: &ResolvedGroup) -> String {
        group
            .name()
            .map(str::to_owned)
            .or_else(|| {
                self.groups
                    .iter()
                    .find(|spec| spec.id == *group.id())
                    .map(|spec| spec.title.to_owned())
            })
            .unwrap_or_else(|| "Group".to_owned())
    }

    /// Whether the controls act on this layout. A built-in can be edited only while it is the
    /// layout in use, because the first edit copies it and the copy takes its place.
    pub(crate) fn editable(&self) -> bool {
        !self.built_in || self.in_use
    }

    pub(crate) fn is_disabled(&self, id: &ContributionId, catalog: &PluginSet) -> bool {
        catalog
            .plugin_of(id)
            .is_some_and(|plugin| self.disabled.contains(plugin.id()))
    }

    /// The zone a placed widget, group or panel is in.
    pub(crate) fn zone_of(&self, subject: &Subject) -> Option<Zone> {
        self.find(subject).map(|found| found.zone)
    }

    /// Where a separator goes to follow `subject`: the zone for a widget or a group, the group
    /// for a panel.
    pub(crate) fn after(&self, subject: &Subject) -> Option<(Slot, usize)> {
        let found = self.find(subject)?;
        Some(match found.member {
            Some((group, member)) => (Slot::Group(group), member + 1),
            None => (Slot::Zone(found.zone), found.index + 1),
        })
    }

    /// Where a separator goes to precede `subject`: its own place in the list.
    pub(crate) fn before(&self, subject: &Subject) -> Option<(Slot, usize)> {
        let found = self.find(subject)?;
        Some(match found.member {
            Some((group, member)) => (Slot::Group(group), member),
            None => (Slot::Zone(found.zone), found.index),
        })
    }

    /// Whether `subject` has an entry before it (`by` is -1) or after it (+1) in its list, so
    /// that moving it by one changes something.
    pub(crate) fn can_shift(&self, subject: &Subject, by: i32) -> bool {
        let Some(found) = self.find(subject) else {
            return false;
        };
        let (index, len) = match &found.member {
            Some((_, member)) => (*member, found.members),
            None => (found.index, found.len),
        };
        if by < 0 { index > 0 } else { index + 1 < len }
    }

    fn find(&self, subject: &Subject) -> Option<Found> {
        for zone in [Zone::Left, Zone::Center, Zone::Right] {
            let len = self.layout.zone(zone).len();
            for (index, item) in self.layout.zone(zone).iter().enumerate() {
                match (item, subject) {
                    (ResolvedItem::Widget(id), Subject::Contribution(wanted)) if id == wanted => {
                        return Some(Found {
                            zone,
                            index,
                            len,
                            members: 0,
                            member: None,
                        });
                    }
                    (ResolvedItem::Group(group), Subject::Group(wanted))
                        if group.id() == wanted =>
                    {
                        return Some(Found {
                            zone,
                            index,
                            len,
                            members: 0,
                            member: None,
                        });
                    }
                    // A panel on its own is an entry of its zone.
                    (ResolvedItem::Group(group), Subject::Contribution(wanted))
                        if group.is_solo() && group.holds(wanted) =>
                    {
                        return Some(Found {
                            zone,
                            index,
                            len,
                            members: 0,
                            member: None,
                        });
                    }
                    (ResolvedItem::Group(group), Subject::Contribution(wanted)) => {
                        let member = group.members().iter().position(
                            |member| matches!(member, ResolvedMember::Panel(id) if id == wanted),
                        );
                        if let Some(member) = member {
                            return Some(Found {
                                zone,
                                index,
                                len,
                                members: group.members().len(),
                                member: Some((group.id().clone(), member)),
                            });
                        }
                    }
                    _ => {}
                }
            }
        }
        None
    }

    pub(crate) fn group_of(&self, panel: &ContributionId) -> Option<&ResolvedGroup> {
        self.layout.group_of(panel)
    }

    /// The group `id` of the bar.
    pub(crate) fn group(&self, id: &GroupId) -> Option<&ResolvedGroup> {
        self.layout.groups().find(|group| group.id() == id)
    }

    /// Whether the panel opens when the layout is chosen.
    pub(crate) fn opens_with_layout(&self, panel: &ContributionId) -> bool {
        self.layout.open().contains(panel)
    }

    pub(crate) fn zone_of_group(&self, group: &GroupId) -> Option<Zone> {
        [Zone::Left, Zone::Center, Zone::Right]
            .into_iter()
            .find(|zone| {
                self.layout
                    .zone(*zone)
                    .iter()
                    .any(|item| matches!(item, ResolvedItem::Group(placed) if placed.id() == group))
            })
    }
}

/// The snapshot of the layout shown, built again only when what it is drawn from changed: the
/// typed layout and enablement snapshots, the set of plugins, or the layout picked.
/// An editor never changes its `legacy_swapped`. It holds the one snapshot drawn last.
#[derive(Default)]
pub(crate) struct Snapshots {
    last: Option<(Drawn, Rc<Snapshot>)>,
}

/// What a snapshot was built from.
struct Drawn {
    layouts: Arc<LayoutSettings>,
    enablement: Arc<PluginEnablement>,
    catalog: Arc<PluginSet>,
    shown: Option<PresetId>,
}

impl Snapshots {
    /// The snapshot for these inputs: the last one when their identities match, else a
    /// fresh resolution. Each typed snapshot stays shared with the published document.
    pub(crate) fn get(
        &mut self,
        layouts: Arc<LayoutSettings>,
        enablement: Arc<PluginEnablement>,
        catalog: &Arc<PluginSet>,
        shown: Option<&PresetId>,
        legacy_swapped: bool,
    ) -> Rc<Snapshot> {
        if let Some((drawn, snapshot)) = &self.last
            && Arc::ptr_eq(&drawn.layouts, &layouts)
            && Arc::ptr_eq(&drawn.enablement, &enablement)
            && Arc::ptr_eq(&drawn.catalog, catalog)
            && drawn.shown.as_ref() == shown
        {
            return snapshot.clone();
        }
        let snapshot = Rc::new(Snapshot::new(
            &layouts,
            &enablement,
            legacy_swapped,
            shown,
            catalog,
        ));
        let drawn = Drawn {
            layouts,
            enablement,
            catalog: catalog.clone(),
            shown: shown.cloned(),
        };
        self.last = Some((drawn, snapshot.clone()));
        snapshot
    }
}

/// Where `find` met a subject.
struct Found {
    zone: Zone,
    index: usize,
    /// How many entries the zone holds.
    len: usize,
    /// For a panel, how many entries its group holds.
    members: usize,
    /// For a panel, its group and its place among the members.
    member: Option<(GroupId, usize)>,
}
