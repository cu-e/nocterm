//! An emulator owns one in-flight transfer and bounded, screen-scoped image IDs.
//! Grid cells hold only generation-stamped markers. Eviction makes old markers
//! inert without scanning scrollback or pinning encoded data in history.
use super::{
    Format, Placement, Source,
    layout::{self, Layout},
    protocol::{Action, Identity, Transfer},
};
use crate::{TermSize, osc_guard::Kind};
use alacritty_terminal::{Term, event::EventListener, term::TermMode, vte::ansi::Handler};
use std::{collections::VecDeque, num::NonZeroU64, sync::Arc};

const SOURCES: usize = 64;
const BYTES: usize = 32 * 1024 * 1024;
const SLOTS: usize = 128;

#[derive(Clone)]
struct Asset {
    alt: bool,
    image: u32,
    source: Arc<Source>,
    natural: Option<(u32, u32)>,
}
struct Anchor {
    id: u64,
    asset: Asset,
    placement: u32,
    rows: u16,
    cols: u16,
    stretch: bool,
}

#[derive(Default)]
pub(crate) struct Graphics {
    transfer: Option<Transfer>,
    sources: VecDeque<Asset>,
    bytes: usize,
    slots: Vec<Option<Anchor>>,
    next: u64,
    revision: u64,
}

impl Graphics {
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }
    pub(crate) fn abort(&mut self) {
        self.transfer = None;
    }
    pub(crate) fn apply<T: EventListener>(
        &mut self,
        kind: Kind,
        header: &[u8],
        data: Vec<u8>,
        term: &mut Term<T>,
        size: TermSize,
    ) -> Option<String> {
        let (request, action) = Transfer::receive(&mut self.transfer, kind, header, data)?;
        let alt = term.mode().contains(TermMode::ALT_SCREEN);
        let id = request.id;
        let status = match action {
            Action::Query => "OK",
            Action::Unsupported => "ENOTSUP:unsupported graphics command",
            Action::Delete { all, free } => {
                self.delete(alt, id, all, free);
                "OK"
            }
            Action::Send(source, layout) => {
                let natural = layout::dimensions(&source);
                if source.bytes.is_empty()
                    || source.bytes.capacity() > BYTES
                    || (matches!(source.format, Format::Rgb { .. }) && natural.is_none())
                {
                    return request.reply("EINVAL:invalid raster");
                }
                let asset = Asset {
                    alt,
                    image: id.image,
                    source: Arc::new(source),
                    natural,
                };
                self.insert(asset.clone());
                if let Some(layout) = layout {
                    self.place(asset, id.placement, layout, term, size);
                }
                "OK"
            }
            Action::Put(layout) => {
                let asset = self
                    .sources
                    .iter()
                    .find(|a| a.alt == alt && a.image == id.image);
                if let Some(asset) = asset.cloned() {
                    if id.placement != 0 {
                        self.delete(alt, id, false, false);
                    }
                    self.place(asset, id.placement, layout, term, size);
                    "OK"
                } else {
                    "ENOENT:unknown image"
                }
            }
        };
        request.reply(status)
    }

    fn remove(&mut self, predicate: impl Fn(&Anchor) -> bool) {
        for slot in &mut self.slots {
            if slot.as_ref().is_some_and(&predicate) {
                *slot = None;
                self.revision = self.revision.wrapping_add(1);
            }
        }
    }

    fn delete(&mut self, alt: bool, id: Identity, all: bool, free: bool) {
        let matches = |a: &Asset| a.alt == alt && (all || (id.image != 0 && a.image == id.image));
        self.remove(|slot| {
            matches(&slot.asset) && (all || id.placement == 0 || id.placement == slot.placement)
        });
        if free {
            self.sources.retain(|a| {
                if !matches(a)
                    || self
                        .slots
                        .iter()
                        .flatten()
                        .any(|s| Arc::ptr_eq(&s.asset.source, &a.source))
                {
                    return true;
                }
                self.bytes -= a.source.bytes.capacity();
                false
            });
        }
    }

    fn insert(&mut self, asset: Asset) {
        if asset.image != 0 {
            self.delete(
                asset.alt,
                Identity {
                    image: asset.image,
                    placement: 0,
                },
                false,
                true,
            );
        }
        let bytes = asset.source.bytes.capacity();
        while self.sources.len() >= SOURCES || self.bytes + bytes > BYTES {
            let Some(old) = self.sources.pop_front() else {
                break;
            };
            self.bytes -= old.source.bytes.capacity();
            self.remove(|slot| Arc::ptr_eq(&slot.asset.source, &old.source));
        }
        self.bytes += bytes;
        self.sources.push_back(asset);
    }

    fn place<T: EventListener>(
        &mut self,
        asset: Asset,
        placement: u32,
        layout: Layout,
        term: &mut Term<T>,
        size: TermSize,
    ) {
        let start = term.grid().cursor.point;
        let (cols, rows) = layout.cells(size, start.column.0 as u16, asset.natural);
        let id = self.next % (u64::MAX >> 16) + 1;
        self.next = id;
        if self.slots.is_empty() {
            self.slots.resize_with(SLOTS, || None);
        }
        self.slots[id as usize % SLOTS] = Some(Anchor {
            id,
            asset,
            placement,
            cols,
            rows,
            stretch: layout.stretch,
        });
        for offset in 0..rows {
            let mut point = start;
            if layout.stationary {
                point.line.0 += i32::from(offset);
                if point.line.0 >= i32::from(size.rows) {
                    break;
                }
            } else if offset > 0 {
                term.linefeed();
                point.line = term.grid().cursor.point.line;
            }
            if let Some(marker) = NonZeroU64::new(id << 16 | u64::from(offset)) {
                term.grid_mut()[point].set_graphic(marker);
            }
        }
        if !layout.stationary {
            term.move_forward(usize::from(cols));
        }
        self.revision = self.revision.wrapping_add(1);
    }

    pub(crate) fn projection<'a>(&'a self, runs: &'a mut Vec<Placement>) -> Option<Projection<'a>> {
        if self.slots.is_empty() {
            return None;
        }
        Some(Projection {
            graphics: self,
            runs,
            last: [0; SLOTS],
        })
    }
}

/// A snapshot can interleave the row anchors of several side-by-side
/// images. Merge adjacent spans per slot without rescanning earlier rows.
pub(crate) struct Projection<'a> {
    graphics: &'a Graphics,
    runs: &'a mut Vec<Placement>,
    last: [usize; SLOTS],
}
impl Projection<'_> {
    pub(crate) fn project(&mut self, marker: NonZeroU64, col: u16, y: u16) {
        let id = marker.get() >> 16;
        let key = id as usize % SLOTS;
        let Some(slot) = &self.graphics.slots[key] else {
            return;
        };
        if slot.id != id {
            return;
        }
        let row = i32::from(y) - i32::from(marker.get() as u16);
        if let Some(last) = self.runs.get_mut(self.last[key]).filter(|p| {
            p.id == id && p.row == row && p.col == col && p.first_row + p.visible_rows == y
        }) {
            last.visible_rows += 1;
        } else {
            self.last[key] = self.runs.len();
            self.runs.push(Placement {
                id,
                source: slot.asset.source.clone(),
                col,
                row,
                cols: slot.cols,
                rows: slot.rows,
                first_row: y,
                visible_rows: 1,
                stretch: slot.stretch,
            });
        }
    }
}
