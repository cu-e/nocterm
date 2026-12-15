//! Terminal images belong to the visible grid. GPUI releases keyed state when
//! the grid disappears, cancelling the decode, animation wake and atlas lease.
use super::{Geometry, TerminalElement};
use crate::TerminalView;
use gpui_kit::{App, Bounds, Context, Pixels, RenderImage, Task, WeakEntity, Window, point, size};
use nocterm_vt::graphics::{DecodedGraphic, GraphicDecoder, Placement, Source};
use std::{
    collections::HashMap,
    sync::{Arc, Weak},
    time::{Duration, Instant},
};

const VIEW_BYTES: usize = 64 * 1024 * 1024;
const WORKERS: usize = 2;

/// Shared by all windows using this installation. A cancelled decode keeps
/// its permit until the worker actually exits, even inside a synchronous codec.
#[derive(Clone)]
pub(crate) struct GraphicWork {
    decoder: Arc<dyn GraphicDecoder>,
    free: async_channel::Receiver<()>,
    returned: async_channel::Sender<()>,
}

impl GraphicWork {
    pub(crate) fn new(decoder: Arc<dyn GraphicDecoder>) -> Self {
        let (returned, free) = async_channel::bounded(WORKERS);
        for _ in 0..WORKERS {
            returned.try_send(()).expect("one token per slot");
        }
        Self {
            decoder,
            free,
            returned,
        }
    }
}

struct Permit(async_channel::Sender<()>);

impl Drop for Permit {
    fn drop(&mut self) {
        let _ = self.0.try_send(());
    }
}

#[cfg(test)]
pub(crate) struct PaintedGraphic {
    pub(crate) image: Arc<RenderImage>,
    pub(crate) index: usize,
    pub(crate) bounds: Bounds<Pixels>,
    pub(crate) clip: Bounds<Pixels>,
}

pub(super) fn paint(
    element: &TerminalElement,
    placements: &[Placement],
    grid: &Geometry,
    bounds: Bounds<Pixels>,
    window: &mut Window,
    cx: &mut App,
) {
    #[cfg(test)]
    element.cache.graphic_draws().clear();
    if placements.is_empty() {
        return;
    }
    let viewport = Bounds::new(
        grid.origin,
        size(
            grid.cell_width * f32::from(grid.cols),
            grid.line_height * f32::from(grid.rows),
        ),
    )
    .intersect(&bounds)
    .intersect(&window.content_mask().bounds);
    if viewport.is_empty() {
        return;
    }
    let Some(work) = element.terminal.read(cx).installed().graphic_decoder() else {
        return;
    };
    let gallery = window.use_keyed_state(
        ("terminal-graphics", element.view.entity_id()),
        cx,
        |_, cx| Gallery::new(work, element.view.downgrade(), cx),
    );
    gallery.update(cx, |gallery, cx| {
        let now = cx.background_executor().now();
        let animate = window.is_window_active() && !cx.reduce_motion();
        let mut next = None;
        for placement in placements {
            let clip = clip_rows(grid, viewport, placement);
            if clip.is_empty() {
                continue;
            }
            let Some(graphic) = gallery.visit(&placement.source) else {
                continue;
            };
            let bounds = graphic.bounds(grid, placement);
            if !bounds.intersects(&clip) {
                continue;
            }
            let (index, deadline) = graphic.frame(now, animate);
            if window
                .paint_image(
                    clip,
                    bounds,
                    Default::default(),
                    graphic.image.clone(),
                    index,
                    false,
                )
                .is_err()
            {
                continue;
            }
            if let Some(deadline) = deadline {
                next = Some(next.map_or(deadline, |old: Instant| old.min(deadline)));
            }
            #[cfg(test)]
            element.cache.graphic_draws().push(PaintedGraphic {
                image: graphic.image.clone(),
                index,
                bounds,
                clip,
            });
        }
        gallery.trim(window);
        gallery.start_next(cx);
        gallery.schedule(next, window, cx);
    });
}

/// Clip each surviving span in screen coordinates. The original origin and
/// extent stay intact so scrolling or erasing rows never rescales the pixels.
fn clip_rows(grid: &Geometry, viewport: Bounds<Pixels>, p: &Placement) -> Bounds<Pixels> {
    let origin = point(
        grid.origin.x + grid.cell_width * f32::from(p.col),
        grid.origin.y + grid.line_height * f32::from(p.first_row),
    );
    let span = size(
        grid.cell_width * f32::from(p.cols),
        grid.line_height * f32::from(p.visible_rows),
    );
    viewport.intersect(&Bounds::new(origin, span))
}

/// One source can have many placements and visible spans. Each entry holds
/// the weak allocation identity, preventing pointer reuse even on a VT reset.
struct Entry {
    source: Weak<Source>,
    seen: bool,
    state: State,
}

enum State {
    /// Initial charge is zero. If a graphic did not fit, retry only after
    /// enough other placements have actually left the viewport.
    Waiting(usize),
    Invalid,
    Ready(Graphic),
}

struct Gallery {
    work: GraphicWork,
    view: WeakEntity<TerminalView>,
    entries: HashMap<*const Source, Entry>,
    bytes: usize,
    pending: Option<(Weak<Source>, Task<()>)>,
    wake: Option<(Instant, Task<()>)>,
}

impl Gallery {
    fn new(work: GraphicWork, view: WeakEntity<TerminalView>, cx: &mut Context<Self>) -> Self {
        cx.on_release(Self::release).detach();
        Self {
            work,
            view,
            entries: HashMap::new(),
            bytes: 0,
            pending: None,
            wake: None,
        }
    }

    fn visit(&mut self, source: &Arc<Source>) -> Option<&mut Graphic> {
        let entry = self
            .entries
            .entry(Arc::as_ptr(source))
            .or_insert_with(|| Entry {
                source: Arc::downgrade(source),
                seen: false,
                state: State::Waiting(0),
            });
        entry.seen = true;
        match &mut entry.state {
            State::Ready(graphic) => Some(graphic),
            _ => None,
        }
    }

    fn trim(&mut self, window: &mut Window) {
        self.entries.retain(|_, entry| {
            if std::mem::take(&mut entry.seen) {
                return true;
            }
            if let State::Ready(graphic) = &entry.state {
                self.bytes -= graphic.bytes;
                let _ = window.drop_image(graphic.image.clone());
            }
            false
        });
        if let Some((source, _)) = &self.pending
            && !self.entries.contains_key(&source.as_ptr())
        {
            self.pending = None;
        }
    }

    fn release(&mut self, cx: &mut App) {
        let entries = std::mem::take(&mut self.entries);
        // Wait for the drawing window to be back in App's window list.
        cx.defer(move |cx| {
            for entry in entries.into_values() {
                if let State::Ready(graphic) = entry.state {
                    cx.drop_image(graphic.image, None);
                }
            }
        });
    }

    fn start_next(&mut self, cx: &mut Context<Self>) {
        if self.pending.is_some() || self.bytes >= VIEW_BYTES {
            return;
        }
        let Some(entry) = self.entries.values().find(|entry| {
            matches!(entry.state, State::Waiting(bytes) if bytes <= VIEW_BYTES - self.bytes)
        }) else { return };
        let work = self.work.clone();
        let source = entry.source.clone();
        let task = cx.spawn(async move |gallery, cx| {
            if work.free.recv().await.is_err() {
                return;
            }
            let permit = Permit(work.returned);
            let input = source.clone();
            let (graphic, _permit) = cx
                .background_executor()
                .spawn(async move {
                    let graphic = input
                        .upgrade()
                        .and_then(|input| work.decoder.decode(&input).ok())
                        .and_then(Graphic::new);
                    (graphic, permit)
                })
                .await;
            let _ = gallery.update(cx, |gallery, cx| {
                gallery.complete(&source, graphic, cx);
            });
        });
        self.pending = Some((entry.source.clone(), task));
    }

    fn complete(
        &mut self,
        source: &Weak<Source>,
        graphic: Option<Graphic>,
        cx: &mut Context<Self>,
    ) {
        let Some(entry) = self.entries.get_mut(&source.as_ptr()) else {
            return;
        };
        self.pending = None;
        entry.state = match graphic {
            None => State::Invalid,
            Some(graphic) if graphic.bytes > VIEW_BYTES - self.bytes => {
                State::Waiting(graphic.bytes)
            }
            Some(graphic) => {
                self.bytes += graphic.bytes;
                let _ = self.view.update(cx, |_, cx| cx.notify_paint());
                State::Ready(graphic)
            }
        };
        self.start_next(cx);
    }

    fn schedule(&mut self, next: Option<Instant>, window: &Window, cx: &mut Context<Self>) {
        if self.wake.as_ref().map(|(at, _)| *at) == next {
            return;
        }
        self.wake = next.map(|at| {
            let executor = cx.background_executor();
            let timer = executor.timer(at.saturating_duration_since(executor.now()));
            let view = self.view.clone();
            let task = cx.spawn_in(window, async move |_, cx| {
                timer.await;
                let _ = view.update_in(cx, |_, window, cx| {
                    if window.is_window_active()
                        && gpui_kit::is_view_rendered(window, cx.entity_id())
                    {
                        cx.notify_paint();
                    }
                });
            });
            (at, task)
        });
    }
}

/// Pixels are moved straight into GPUI's BGRA buffers on the worker. End times
/// allow seeking after a slow paint without queuing a tick per missed frame.
struct Graphic {
    image: Arc<RenderImage>,
    bytes: usize,
    ends_ms: Vec<u64>,
    plays: Option<u32>,
    start: Option<Instant>,
}

impl Graphic {
    fn new(decoded: DecodedGraphic) -> Option<Self> {
        let bytes = decoded.byte_len();
        let DecodedGraphic {
            width,
            height,
            frames,
            plays,
        } = decoded;
        if width == 0 || height == 0 || frames.is_empty() {
            return None;
        }
        let mut elapsed = 0;
        let mut ends_ms = Vec::with_capacity(frames.len());
        let mut images = Vec::with_capacity(frames.len());
        for frame in frames {
            let buffer = image::RgbaImage::from_raw(width, height, frame.bgra)?;
            images.push(image::Frame::new(buffer));
            elapsed += frame.delay.as_millis().clamp(10, u32::MAX as u128) as u64;
            ends_ms.push(elapsed);
        }
        Some(Self {
            image: Arc::new(RenderImage::new(images)),
            bytes,
            ends_ms,
            plays,
            start: None,
        })
    }

    fn frame(&mut self, now: Instant, animate: bool) -> (usize, Option<Instant>) {
        if !animate || self.ends_ms.len() == 1 {
            return (0, None);
        }
        let start = *self.start.get_or_insert(now);
        let elapsed = now.saturating_duration_since(start).as_millis() as u64;
        let last = self.ends_ms.len() - 1;
        let cycle = self.ends_ms[last];
        let play = elapsed / cycle;
        let index = self.ends_ms.partition_point(|end| *end <= elapsed % cycle);
        if self.plays.is_some_and(|count| {
            play >= u64::from(count) || (play + 1 == u64::from(count) && index == last)
        }) {
            return (last, None);
        }
        (
            index,
            Some(start + Duration::from_millis(play * cycle + self.ends_ms[index])),
        )
    }

    fn bounds(&self, grid: &Geometry, p: &Placement) -> Bounds<Pixels> {
        let origin = point(
            grid.origin.x + grid.cell_width * f32::from(p.col),
            grid.origin.y + grid.line_height * p.row as f32,
        );
        let mut extent = size(
            grid.cell_width * f32::from(p.cols),
            grid.line_height * f32::from(p.rows),
        );
        if !p.stretch {
            let image = self.image.size(0);
            let scale =
                (extent.width / image.width.0 as f32).min(extent.height / image.height.0 as f32);
            extent = size(scale * image.width.0 as f32, scale * image.height.0 as f32);
        }
        Bounds::new(origin, extent)
    }
}
