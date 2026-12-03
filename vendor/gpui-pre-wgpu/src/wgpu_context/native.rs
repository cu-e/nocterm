// Nocterm modifications, licensed under the upstream Apache-2.0 license.
use super::{CompositorGpuHint, WgpuContext};
use raw_window_handle::{HasDisplayHandle, RawWindowHandle};
use wgpu::{Adapter, AdapterInfo, Backend, Backends, DeviceType, Instance, Surface};

#[cfg(target_os = "linux")]
impl super::DeviceErrorState {
    fn can_retry_recovery(&self, now: std::time::Instant) -> bool {
        self.retry_at.lock().is_none_or(|retry_at| now >= retry_at)
    }

    fn defer_recovery(&self, now: std::time::Instant) {
        *self.retry_at.lock() = Some(now + std::time::Duration::from_millis(350));
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn recover_native_window<W>(
    errors: &super::DeviceErrorState,
    window: &W,
    raw_window: RawWindowHandle,
    compositor_gpu: Option<CompositorGpuHint>,
) -> anyhow::Result<Option<(WgpuContext, Surface<'static>)>>
where
    W: HasDisplayHandle + std::fmt::Debug + Send + Sync + Clone + 'static,
{
    if !errors.can_retry_recovery(std::time::Instant::now()) {
        return Ok(None);
    }

    log::warn!("GPU device lost, recreating context...");
    open_native_window(window, raw_window, compositor_gpu, true)
        .map(Some)
        .inspect_err(|_| errors.defer_recovery(std::time::Instant::now()))
}

pub(crate) fn open_native_window<W>(
    window: &W,
    raw_window: RawWindowHandle,
    compositor_gpu: Option<CompositorGpuHint>,
    reject_software: bool,
) -> anyhow::Result<(WgpuContext, Surface<'static>)>
where
    W: HasDisplayHandle + std::fmt::Debug + Send + Sync + Clone + 'static,
{
    let device_id_filter = WgpuContext::device_id_filter();
    let open = |backends| {
        let instance = new_instance(Some(Box::new(window.clone())), backends);
        let surface = native_surface(&instance, raw_window)?;
        let context = WgpuContext::new_with_options(
            instance,
            &surface,
            compositor_gpu,
            device_id_filter,
            reject_software,
            |info| {
                backends != Backends::VULKAN
                    || precedes_gl(info, device_id_filter, compositor_gpu.as_ref())
            },
        )?;
        Ok((context, surface))
    };

    if cfg!(target_os = "linux")
        && let Ok(prepared) = open(Backends::VULKAN)
    {
        return Ok(prepared);
    }
    open(Backends::VULKAN | Backends::GL)
}

pub(super) fn new_instance(
    display: Option<Box<dyn wgpu::wgt::WgpuHasDisplayHandle>>,
    backends: Backends,
) -> Instance {
    Instance::new(wgpu::InstanceDescriptor {
        backends,
        flags: wgpu::InstanceFlags::default(),
        backend_options: wgpu::BackendOptions::default(),
        memory_budget_thresholds: wgpu::MemoryBudgetThresholds::default(),
        display,
    })
}

pub(crate) fn native_surface(
    instance: &Instance,
    raw_window: RawWindowHandle,
) -> anyhow::Result<Surface<'static>> {
    // The renderer keeps the window alive and drops this surface before it.
    unsafe {
        instance
            .create_surface_unsafe(wgpu::SurfaceTargetUnsafe::RawHandle {
                raw_display_handle: None,
                raw_window_handle: raw_window,
            })
            .map_err(|error| anyhow::anyhow!("Failed to create surface: {error}"))
    }
}

pub(super) fn sort_adapters(
    adapters: &mut [Adapter],
    override_id: Option<u32>,
    compositor_gpu: Option<&CompositorGpuHint>,
) {
    adapters.sort_by_key(|adapter| priority(&adapter.get_info(), override_id, compositor_gpu));
}

// Rank explicit PCI match, compositor PCI match, device type, then backend.
fn priority(
    info: &AdapterInfo,
    override_id: Option<u32>,
    compositor_gpu: Option<&CompositorGpuHint>,
) -> (bool, bool, u8, bool) {
    let device_known = info.device != 0;
    let override_match = device_known && override_id == Some(info.device);
    let compositor_match = device_known
        && compositor_gpu
            .is_some_and(|hint| info.vendor == hint.vendor_id && info.device == hint.device_id);
    let device = match info.device_type {
        DeviceType::DiscreteGpu => 0,
        DeviceType::IntegratedGpu => 1,
        DeviceType::Other => 2,
        DeviceType::VirtualGpu => 3,
        DeviceType::Cpu => 4,
    };
    let preferred_backend = matches!(
        info.backend,
        Backend::Vulkan | Backend::Metal | Backend::Dx12
    );
    (
        !override_match,
        !compositor_match,
        device,
        !preferred_backend,
    )
}

fn precedes_gl(
    info: &AdapterInfo,
    override_id: Option<u32>,
    compositor_gpu: Option<&CompositorGpuHint>,
) -> bool {
    // In pinned wgpu-hal, GLES always reports device=0. IntegratedGpu is
    // the highest type inferred by gles::Adapter::make_info.
    const BEST_GL_PRIORITY: (bool, bool, u8, bool) = (true, true, 1, true);
    info.backend == Backend::Vulkan
        && priority(info, override_id, compositor_gpu) < BEST_GL_PRIORITY
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(target_os = "linux")]
    #[test]
    fn windows_on_the_same_device_observe_the_same_retry_deadline() {
        use std::{
            sync::Arc,
            time::{Duration, Instant},
        };

        let first = Arc::new(super::super::DeviceErrorState::default());
        let second = Arc::clone(&first);
        let now = Instant::now();
        assert!(first.can_retry_recovery(now));
        first.defer_recovery(now);
        assert!(!second.can_retry_recovery(now + Duration::from_millis(349)));
        assert!(second.can_retry_recovery(now + Duration::from_millis(350)));
        let replacement = super::super::DeviceErrorState::default();
        assert!(replacement.can_retry_recovery(now));
    }

    fn vulkan(device_type: DeviceType, device: u32) -> AdapterInfo {
        AdapterInfo {
            name: String::new(),
            vendor: 0x1002,
            device,
            device_type,
            driver: String::new(),
            driver_info: String::new(),
            backend: Backend::Vulkan,
            device_pci_bus_id: String::new(),
            subgroup_min_size: 0,
            subgroup_max_size: 0,
            transient_saves_memory: false,
        }
    }

    #[test]
    fn vulkan_ties_on_device_type_take_precedence_over_opengl() {
        assert!(precedes_gl(
            &vulkan(DeviceType::IntegratedGpu, 1),
            None,
            None
        ));
        assert!(precedes_gl(&vulkan(DeviceType::DiscreteGpu, 1), None, None));
    }

    #[test]
    fn vulkan_with_lower_priority_waits_for_opengl_unless_pci_match_wins() {
        let adapter = vulkan(DeviceType::Other, 1);
        let hint = CompositorGpuHint {
            vendor_id: 0x1002,
            device_id: 1,
        };
        assert!(!precedes_gl(&adapter, None, None));
        assert!(precedes_gl(&adapter, None, Some(&hint)));
        assert!(precedes_gl(&adapter, Some(1), None));
        assert!(!precedes_gl(&vulkan(DeviceType::Cpu, 0), Some(0), None));
        assert!(!precedes_gl(
            &vulkan(DeviceType::VirtualGpu, 2),
            None,
            Some(&hint)
        ));
    }
}
