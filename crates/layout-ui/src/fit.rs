//! How much of each chip of the bar preview is drawn, so that the bar stays on one line.
//!
//! The box of the preview takes the width it is given. What the bar needs is estimated from
//! its entries. The bar is drawn the way the real one is, with the centre in the middle, while
//! that fits; then with its zones packed side by side; and compact chips scroll sideways when
//! even those do not fit.

use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};

use gpui_kit::{Pixels, px};
use nocterm_plugin_model::{PluginSet, Zone};
use nocterm_window_layout::{ResolvedGroup, ResolvedItem, ResolvedMember};

use crate::{
    face::{GAP_WIDTH, PILL_PADDING},
    snapshot::Snapshot,
};

/// What a chip shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Density {
    /// The icon and the sample text of a widget.
    Full,
    /// The icon only; the text is a tooltip.
    Compact,
}

/// How the zones share the line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Spread {
    /// The sides share what the centre leaves, as in the bar, so the centre is in the middle.
    Centred,
    /// Each zone takes what it needs, side by side.
    Packed,
}

/// How the bar is drawn in its box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Plan {
    density: Density,
    spread: Spread,
    /// The width the compact bar needs, when that is more than the box has and the bar scrolls.
    scroll: Option<Pixels>,
}

impl Plan {
    pub(crate) fn density(&self) -> Density {
        self.density
    }

    pub(crate) fn spread(&self) -> Spread {
        self.spread
    }

    pub(crate) fn scroll(&self) -> Option<Pixels> {
        self.scroll
    }
}

/// The last observed box width and the width requirements of its contents.
///
/// The estimate of a chip is generous, so that a bar that is said to fit does.
#[derive(Clone, Default)]
pub(crate) struct Fit {
    width: Rc<Cell<Option<Pixels>>>,
    measured: Rc<RefCell<Option<Measured>>>,
}

struct Measured {
    snapshot: Rc<Snapshot>,
    catalog: Arc<PluginSet>,
    widths: WidthRequirements,
}

/// An average advance of the small text of a chip.
const CHAR: f32 = 7.;
/// The icon of a chip.
const ICON: f32 = 16.;
/// A chip's border and the padding on both sides.
const CHIP_FRAME: f32 = 14.;
/// The gap between the icon and the text of a chip.
const INNER_GAP: f32 = 4.;
/// A separator and the room on both sides of it.
const SEPARATOR: f32 = 5.;
/// The gap between zones.
const ZONE_GAP: f32 = 12.;
/// The padding of the preview's box.
const BOX_PADDING: f32 = 16.;
/// The border of a zone, which shows while something is dragged over it.
const ZONE_BORDER: f32 = 2.;
/// The narrowest a zone is drawn, so that one with nothing in it still takes a drop.
pub(crate) const EMPTY: f32 = 48.;

impl Fit {
    /// Remembers the width of the box. Returns whether it changed, which asks for another draw.
    pub(crate) fn observe(&self, width: Pixels) -> bool {
        let changed = self
            .width
            .get()
            .is_none_or(|seen| (f32::from(seen) - f32::from(width)).abs() >= 1.);
        self.width.set(Some(width));
        changed
    }

    /// How to draw the bar in a box as wide as the last one seen. Before any is seen, in full.
    pub(crate) fn plan(&self, snapshot: &Rc<Snapshot>, catalog: &Arc<PluginSet>) -> Plan {
        let Some(width) = self.width.get() else {
            return Plan {
                density: Density::Full,
                spread: Spread::Centred,
                scroll: None,
            };
        };
        if let Some(measured) = self.measured.borrow().as_ref()
            && Rc::ptr_eq(&measured.snapshot, snapshot)
            && Arc::ptr_eq(&measured.catalog, catalog)
        {
            return measured.widths.plan(width);
        }
        let widths = WidthRequirements::measure(snapshot, catalog);
        self.measured.replace(Some(Measured {
            snapshot: snapshot.clone(),
            catalog: catalog.clone(),
            widths,
        }));
        widths.plan(width)
    }
}

#[derive(Clone, Copy)]
struct WidthRequirements {
    full_centred: f32,
    compact_centred: f32,
    compact_packed: f32,
}

impl WidthRequirements {
    fn measure(snapshot: &Snapshot, catalog: &PluginSet) -> Self {
        let [left, centre, right] =
            [Zone::Left, Zone::Center, Zone::Right].map(|zone| zone_width(snapshot, catalog, zone));
        // Centred, the wider of the two sides counts on both, as in the real bar.
        Self {
            full_centred: total_width(2. * left.full.max(right.full), centre.full),
            compact_centred: total_width(2. * left.compact.max(right.compact), centre.compact),
            compact_packed: total_width(left.compact + right.compact, centre.compact),
        }
    }

    fn plan(self, width: Pixels) -> Plan {
        let room = f32::from(width);
        let (density, spread, need) = if self.full_centred <= room {
            (Density::Full, Spread::Centred, self.full_centred)
        } else if self.compact_centred <= room {
            (Density::Compact, Spread::Centred, self.compact_centred)
        } else {
            (Density::Compact, Spread::Packed, self.compact_packed)
        };
        Plan {
            density,
            spread,
            scroll: (need > room).then(|| px(need)),
        }
    }
}

fn total_width(sides: f32, centre: f32) -> f32 {
    BOX_PADDING + sides + centre + 2. * ZONE_GAP
}

#[derive(Default)]
struct ZoneWidth {
    full: f32,
    compact: f32,
}

fn zone_width(snapshot: &Snapshot, catalog: &PluginSet, zone: Zone) -> ZoneWidth {
    let items = snapshot.layout().zone(zone);
    let mut entries = ZoneWidth::default();
    for item in items {
        let (base, label) = match item {
            ResolvedItem::Widget(id) => {
                let chars = catalog.contribution(id).map_or(0, |spec| {
                    spec.preview().unwrap_or(spec.title()).chars().count()
                });
                (CHIP_WIDTH, INNER_GAP + chars as f32 * CHAR)
            }
            ResolvedItem::Separator => (SEPARATOR, 0.),
            ResolvedItem::Group(group) => (group_width(snapshot, group), 0.),
        };
        entries.compact += base;
        entries.full += base + label;
    }
    let gaps = (items.len() + 1) as f32 * GAP_WIDTH;
    ZoneWidth {
        full: (ZONE_BORDER + entries.full + gaps).max(EMPTY),
        compact: (ZONE_BORDER + entries.compact + gaps).max(EMPTY),
    }
}

const CHIP_WIDTH: f32 = CHIP_FRAME + ICON;

fn group_width(snapshot: &Snapshot, group: &ResolvedGroup) -> f32 {
    if group.is_solo() {
        return CHIP_WIDTH;
    }
    let members = group.members();
    if members.is_empty() {
        let title = snapshot.group_title(group).chars().count() as f32 * CHAR;
        return 2. * PILL_PADDING + title + CHIP_FRAME;
    }
    let width: f32 = members
        .iter()
        .map(|member| match member {
            ResolvedMember::Panel(_) => CHIP_WIDTH,
            ResolvedMember::Separator => SEPARATOR,
        })
        .sum();
    // The border, and a gap around every member.
    2. + width + (members.len() + 1) as f32 * GAP_WIDTH
}
