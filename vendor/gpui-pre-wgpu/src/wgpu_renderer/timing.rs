// Nocterm benchmark instrumentation. GPU times exclude compositor scanout.
use std::sync::{
    Arc,
    atomic::{AtomicU8, Ordering},
};

const POINTS: u32 = 3;
const READ_BYTES: u64 = POINTS as u64 * size_of::<u64>() as u64;
const SAMPLE_EVERY: u32 = 8;
const MAP_PENDING: u8 = 0;
const MAP_READY: u8 = 1;
const MAP_FAILED: u8 = 2;

pub(crate) const FEATURES: wgpu::Features =
    wgpu::Features::TIMESTAMP_QUERY.union(wgpu::Features::TIMESTAMP_QUERY_INSIDE_ENCODERS);

pub(super) struct FrameTiming {
    query: wgpu::QuerySet,
    resolve: wgpu::Buffer,
    readback: wgpu::Buffer,
    map_state: Arc<AtomicU8>,
    next_sample: u32,
    pending: Option<(&'static str, bool, std::time::Instant)>,
}

impl FrameTiming {
    pub(super) fn new(device: &wgpu::Device) -> Option<Self> {
        if !device.features().contains(FEATURES) {
            return None;
        }
        let buffer = |label, usage| {
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some(label),
                size: READ_BYTES,
                usage,
                mapped_at_creation: false,
            })
        };
        Some(Self {
            query: device.create_query_set(&wgpu::QuerySetDescriptor {
                label: Some("nocterm_gpu_timestamps"),
                ty: wgpu::QueryType::Timestamp,
                count: POINTS,
            }),
            resolve: buffer(
                "timestamp_resolve",
                wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC,
            ),
            readback: buffer(
                "timestamp_readback",
                wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST,
            ),
            map_state: Arc::new(AtomicU8::new(MAP_PENDING)),
            next_sample: 0,
            pending: None,
        })
    }

    pub(super) fn begin(&mut self, device: &wgpu::Device, period: f32) -> bool {
        if let Some((mode, copy, submitted)) = self.pending {
            let _ = device.poll(wgpu::PollType::Poll);
            match self.map_state.load(Ordering::Acquire) {
                MAP_READY => {
                    {
                        let bytes = self.readback.slice(..).get_mapped_range();
                        let times: &[u64] = bytemuck::cast_slice(&bytes);
                        let ns = |start: usize, end: usize| {
                            times[end]
                                .checked_sub(times[start])
                                .map(|ticks| ticks as f64 * f64::from(period))
                        };
                        if let (Some(scene), Some(copy_ns)) = (ns(0, 1), ns(1, 2)) {
                            log::info!(target: "nocterm_gpu_timing",
                                "mode={mode} scene_ns={scene:.0} present_copy={copy} copy_ns={copy_ns:.0} readback_age_us={}",
                                submitted.elapsed().as_micros());
                        }
                    }
                    self.readback.unmap();
                    self.pending = None;
                }
                MAP_FAILED => {
                    self.pending = None;
                    log::warn!("Could not read back GPU timestamps");
                }
                _ => {}
            }
        }
        self.next_sample = (self.next_sample + 1) % SAMPLE_EVERY;
        self.next_sample == 0 && self.pending.is_none()
    }

    pub(super) fn mark(&self, encoder: &mut wgpu::CommandEncoder, index: u32) {
        encoder.write_timestamp(&self.query, index);
    }

    pub(super) fn resolve(&self, encoder: &mut wgpu::CommandEncoder) {
        encoder.resolve_query_set(&self.query, 0..POINTS, &self.resolve, 0);
        encoder.copy_buffer_to_buffer(&self.resolve, 0, &self.readback, 0, READ_BYTES);
    }

    pub(super) fn submitted(&mut self, mode: &'static str, present_copy: bool) {
        self.pending = Some((mode, present_copy, std::time::Instant::now()));
        self.map_state.store(MAP_PENDING, Ordering::Release);
        let state = self.map_state.clone();
        self.readback
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                state.store(
                    if result.is_ok() {
                        MAP_READY
                    } else {
                        MAP_FAILED
                    },
                    Ordering::Release,
                );
            });
    }
}
