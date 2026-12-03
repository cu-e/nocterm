// Nocterm changes (Apache-2.0): replay window frames from their typed primitive arrays.

use super::{Bounds, Primitive, PrimitiveKind, ScaledPixels, Scene};
use std::{
    num::NonZeroU64,
    ops::Range,
    sync::atomic::{AtomicU64, Ordering},
};

/// Identity of a finished draw list owned by a GPUI window.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct WindowSceneId(NonZeroU64);

#[derive(Clone, Copy)]
enum Operation<T> {
    Primitive(T),
    StartLayer(Bounds<ScaledPixels>),
    EndLayer,
}

#[derive(Clone, Copy)]
struct Slot {
    kind: PrimitiveKind,
    insertion_index: usize,
}

#[derive(Default)]
struct FrameReplay {
    operations: Vec<Operation<Slot>>,
    draw_positions: [Vec<usize>; 8],
    sort_order: Vec<usize>,
    identity: Option<WindowSceneId>,
}

enum Storage {
    Standalone(Vec<Operation<Primitive>>),
    Frame(Box<FrameReplay>),
}

pub(super) struct PaintReplay(Storage);

impl Default for PaintReplay {
    fn default() -> Self {
        Self(Storage::Standalone(Vec::new()))
    }
}

impl PaintReplay {
    // The window writes typed arrays through Scene::insert_primitive, finishes
    // once, then reuses this frame's recorded ranges until the next clear.
    pub(super) fn for_window() -> Self {
        Self(Storage::Frame(Box::default()))
    }

    pub(super) fn finish(&mut self) {
        if let Storage::Frame(frame) = &mut self.0 {
            // Exhaustion disables reuse rather than issuing a previously used identity.
            static NEXT: AtomicU64 = AtomicU64::new(1);
            frame.identity = NEXT
                .fetch_update(Ordering::Relaxed, Ordering::Relaxed, |id| id.checked_add(1))
                .ok()
                .and_then(NonZeroU64::new)
                .map(WindowSceneId);
        }
    }

    pub(super) fn window_scene_id(&self) -> Option<WindowSceneId> {
        match &self.0 {
            Storage::Frame(frame) => frame.identity,
            Storage::Standalone(_) => None,
        }
    }

    pub(super) fn clear(&mut self) {
        match &mut self.0 {
            Storage::Standalone(operations) => operations.clear(),
            Storage::Frame(frame) => {
                frame.identity = None;
                frame.operations.clear();
                for positions in &mut frame.draw_positions {
                    positions.clear();
                }
            }
        }
    }

    pub(super) fn len(&self) -> usize {
        match &self.0 {
            Storage::Standalone(operations) => operations.len(),
            Storage::Frame(frame) => frame.operations.len(),
        }
    }

    pub(super) fn push_layer(&mut self, bounds: Bounds<ScaledPixels>) {
        match &mut self.0 {
            Storage::Standalone(operations) => operations.push(Operation::StartLayer(bounds)),
            Storage::Frame(frame) => {
                frame.identity = None;
                frame.operations.push(Operation::StartLayer(bounds));
            }
        }
    }

    pub(super) fn pop_layer(&mut self) {
        match &mut self.0 {
            Storage::Standalone(operations) => operations.push(Operation::EndLayer),
            Storage::Frame(frame) => {
                frame.identity = None;
                frame.operations.push(Operation::EndLayer);
            }
        }
    }

    pub(super) fn insert<T: Clone + Into<Primitive>>(
        &mut self,
        kind: PrimitiveKind,
        values: &mut Vec<T>,
        value: T,
    ) {
        match &mut self.0 {
            // Standalone Scene exposes mutable arrays. Replay must still reflect
            // the original insertions when a caller edits those arrays.
            Storage::Standalone(operations) => {
                operations.push(Operation::Primitive(value.clone().into()));
            }
            Storage::Frame(frame) => {
                frame.identity = None;
                frame.operations.push(Operation::Primitive(Slot {
                    kind,
                    insertion_index: values.len(),
                }));
            }
        }
        values.push(value);
    }

    pub(super) fn sort<T, Key: Ord>(
        &mut self,
        kind: PrimitiveKind,
        values: &mut [T],
        key: impl Fn(&T) -> Key,
    ) {
        match &mut self.0 {
            Storage::Standalone(_) => values.sort_by_key(key),
            Storage::Frame(frame) => sort_with_draw_positions(
                values,
                &mut frame.sort_order,
                &mut frame.draw_positions[kind as usize],
                key,
            ),
        }
    }

    pub(super) fn replay(&self, range: Range<usize>, source: &Scene, target: &mut Scene) {
        fn apply<T>(
            operations: &[Operation<T>],
            target: &mut Scene,
            primitive: impl Fn(&T) -> Primitive,
        ) {
            for operation in operations {
                match operation {
                    Operation::Primitive(value) => target.insert_primitive(primitive(value)),
                    Operation::StartLayer(bounds) => target.push_layer(*bounds),
                    Operation::EndLayer => target.pop_layer(),
                }
            }
        }

        match &self.0 {
            Storage::Standalone(operations) => apply(&operations[range], target, Primitive::clone),
            Storage::Frame(frame) => apply(&frame.operations[range], target, |slot| {
                frame.primitive(source, *slot)
            }),
        }
    }
}

impl FrameReplay {
    fn primitive(&self, source: &Scene, slot: Slot) -> Primitive {
        let positions = &self.draw_positions[slot.kind as usize];
        let index = if positions.is_empty() {
            slot.insertion_index
        } else {
            positions[slot.insertion_index]
        };
        match slot.kind {
            PrimitiveKind::Shadow => source.shadows[index].into(),
            PrimitiveKind::Quad => source.quads[index].into(),
            PrimitiveKind::Path => source.paths[index].clone().into(),
            PrimitiveKind::Underline => source.underlines[index].into(),
            PrimitiveKind::MonochromeSprite => source.monochrome_sprites[index].into(),
            PrimitiveKind::SubpixelSprite => source.subpixel_sprites[index].into(),
            PrimitiveKind::PolychromeSprite => source.polychrome_sprites[index].into(),
            PrimitiveKind::Surface => source.surfaces[index].clone().into(),
        }
    }
}

fn sort_with_draw_positions<T, Key: Ord>(
    values: &mut [T],
    sort_order: &mut Vec<usize>,
    draw_positions: &mut Vec<usize>,
    key: impl Fn(&T) -> Key,
) {
    if values.is_sorted_by_key(&key) {
        return;
    }

    // Sort indices stably so equal keys retain insertion order. Move the
    // primitives in permutation cycles and keep the inverse for replay.
    sort_order.clear();
    sort_order.extend(0..values.len());
    sort_order.sort_by_key(|&index| key(&values[index]));
    draw_positions.resize(values.len(), 0);
    for (position, &insertion_index) in sort_order.iter().enumerate() {
        draw_positions[insertion_index] = position;
    }

    for start in 0..sort_order.len() {
        let mut position = start;
        loop {
            let from = sort_order[position];
            sort_order[position] = position;
            if from == start {
                break;
            }
            values.swap(position, from);
            position = from;
        }
    }
}
