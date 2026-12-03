// Nocterm modifications, licensed under the upstream Apache-2.0 license.
use super::*;
use gpui::{
    BorderStyle, ColorSpace, ContentMask, Corners, Edges, Hsla, MonochromeSprite, PolychromeSprite,
    Quad, Shadow, Size, SubpixelSprite, Underline, linear_color_stop, linear_gradient,
};
#[cfg(target_os = "linux")]
use gpui::{DevicePixels, PlatformHeadlessRenderer, Scene};
use wgpu::naga;

/// Native GPU fixtures own independent instances, devices and driver contexts.
/// Keep their creation, rendering and destruction exclusive: concurrent fixture
/// lifetimes can race Vulkan debug-object dispatch and GL adapter enumeration.
#[cfg(target_os = "linux")]
pub(super) fn gpu_test() -> std::sync::MutexGuard<'static, ()> {
    static GPU: std::sync::Mutex<()> = std::sync::Mutex::new(());
    GPU.lock().unwrap_or_else(|poison| poison.into_inner())
}

#[cfg(target_os = "linux")]
fn device_size(width: i32, height: i32) -> Size<DevicePixels> {
    Size {
        width: DevicePixels(width),
        height: DevicePixels(height),
    }
}

#[cfg(target_os = "linux")]
fn solid_quad(x: f32, y: f32, width: f32, height: f32, color: Hsla) -> Quad {
    let bounds = Bounds {
        origin: Point {
            x: x.into(),
            y: y.into(),
        },
        size: Size {
            width: width.into(),
            height: height.into(),
        },
    };
    Quad {
        order: 0,
        border_style: BorderStyle::Solid,
        bounds,
        content_mask: ContentMask { bounds },
        background: color.into(),
        border_color: color,
        corner_radii: Corners::default(),
        border_widths: Edges::default(),
    }
}

/// Channels are compared with a small tolerance so the assertions hold across
/// drivers without pinning exact rasterizer output.
#[cfg(target_os = "linux")]
fn assert_pixel(image: &image::RgbaImage, x: u32, y: u32, expected: [u8; 4]) {
    let actual = image.get_pixel(x, y).0;
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(actual, expected)| actual.abs_diff(expected) <= 3),
        "pixel ({x}, {y}) was {actual:?}, expected {expected:?}"
    );
}

#[cfg(target_os = "linux")]
const RED: [u8; 4] = [255, 0, 0, 255];
#[cfg(target_os = "linux")]
const BLUE: [u8; 4] = [0, 0, 255, 255];
#[cfg(target_os = "linux")]
const BLACK: [u8; 4] = [0, 0, 0, 255];

#[cfg(target_os = "linux")]
#[test]
fn headless_renderer_draws_quads_with_distinct_colors() -> anyhow::Result<()> {
    let _gpu = gpu_test();
    let mut renderer = WgpuHeadlessRenderer::new()?;
    let mut scene = Scene::default();
    scene.insert_primitive(solid_quad(0.0, 0.0, 32.0, 32.0, gpui::red()));
    scene.insert_primitive(solid_quad(32.0, 0.0, 32.0, 32.0, gpui::blue()));
    scene.finish();

    let image = renderer.render_scene_to_image(&scene, device_size(64, 32))?;
    assert_eq!(image.dimensions(), (64, 32));
    assert_pixel(&image, 8, 16, RED);
    assert_pixel(&image, 24, 16, RED);
    assert_pixel(&image, 40, 16, BLUE);
    assert_pixel(&image, 56, 16, BLUE);
    if let Some(report) = renderer.core.resources.device.generate_allocator_report() {
        assert!(
            !report.allocations.iter().any(|allocation| matches!(
                allocation.name.as_str(),
                "path_intermediate" | "path_msaa"
            )),
            "quad-only rendering allocated path textures",
        );
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn headless_renderer_captures_each_requested_size() -> anyhow::Result<()> {
    let _gpu = gpu_test();
    let mut renderer = WgpuHeadlessRenderer::new()?;
    let mut scene = Scene::default();
    scene.insert_primitive(solid_quad(2.0, 2.0, 4.0, 3.0, gpui::red()));
    scene.finish();

    // 13 px rows are 52 bytes, forcing readback to strip copy-row padding.
    let image = renderer.render_scene_to_image(&scene, device_size(13, 7))?;
    assert_eq!(image.dimensions(), (13, 7));
    assert_pixel(&image, 0, 0, BLACK);
    assert_pixel(&image, 3, 3, RED);
    assert_pixel(&image, 12, 6, BLACK);

    let image = renderer.render_scene_to_image(&scene, device_size(17, 9))?;
    assert_eq!(image.dimensions(), (17, 9));
    assert_pixel(&image, 3, 3, RED);
    assert_pixel(&image, 16, 8, BLACK);

    let image = renderer.render_scene_to_image(&Scene::default(), device_size(13, 7))?;
    assert_eq!(image.dimensions(), (13, 7));
    assert!(image.pixels().all(|pixel| pixel.0 == BLACK));
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn headless_renderer_reuses_target_for_same_size() -> anyhow::Result<()> {
    let _gpu = gpu_test();
    let mut renderer = WgpuHeadlessRenderer::new()?;
    let target_texture = |renderer: &WgpuHeadlessRenderer| {
        renderer
            .render_target
            .as_ref()
            .map(|target| target.texture.clone())
    };

    renderer.render_scene(&Scene::default(), device_size(16, 16))?;
    let first = target_texture(&renderer);
    assert!(first.is_some());

    renderer.render_scene(&Scene::default(), device_size(16, 16))?;
    assert_eq!(target_texture(&renderer), first);

    renderer.render_scene(&Scene::default(), device_size(16, 17))?;
    assert_ne!(target_texture(&renderer), first);
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn headless_renderer_rejects_invalid_sizes() -> anyhow::Result<()> {
    let _gpu = gpu_test();
    let mut renderer = WgpuHeadlessRenderer::new()?;
    let too_large = renderer.core.max_texture_size as i32 + 1;

    for size in [
        device_size(0, 8),
        device_size(8, 0),
        device_size(-1, 8),
        device_size(too_large, 8),
    ] {
        assert!(
            renderer.render_scene(&Scene::default(), size).is_err(),
            "{size:?} should be rejected"
        );
        assert!(
            renderer
                .render_scene_to_image(&Scene::default(), size)
                .is_err(),
            "{size:?} should be rejected"
        );
    }

    // Rejection must leave the renderer usable.
    let image = renderer.render_scene_to_image(&Scene::default(), device_size(4, 4))?;
    assert_eq!(image.dimensions(), (4, 4));
    Ok(())
}

#[test]
fn webgl_shader_is_valid_wgsl_without_storage_buffers() {
    assert!(!WEBGL_SHADERS.contains("var<storage"));
    validate_wgsl(WEBGL_SHADERS, naga::valid::Capabilities::empty());
}

#[test]
fn storage_buffer_shader_is_valid_wgsl() {
    validate_wgsl(STORAGE_BUFFER_SHADERS, naga::valid::Capabilities::empty());
}

#[test]
fn subpixel_shader_is_valid_wgsl() {
    validate_wgsl(
        SUBPIXEL_SHADERS,
        naga::valid::Capabilities::DUAL_SOURCE_BLENDING,
    );
}

fn validate_wgsl(source: &str, capabilities: naga::valid::Capabilities) {
    let module = naga::front::wgsl::parse_str(source).expect("shader should parse");
    naga::valid::Validator::new(naga::valid::ValidationFlags::all(), capabilities)
        .validate(&module)
        .expect("shader should validate");
}

#[test]
fn webgl_record_sizes_match_shader_word_strides() {
    assert_eq!(std::mem::size_of::<Quad>(), 40 * 4);
    assert_eq!(std::mem::size_of::<Shadow>(), 28 * 4);
    assert_eq!(std::mem::size_of::<PathRasterizationVertex>(), 26 * 4);
    assert_eq!(std::mem::size_of::<PathSprite>(), 4 * 4);
    assert_eq!(std::mem::size_of::<Underline>(), 16 * 4);
    assert_eq!(std::mem::size_of::<MonochromeSprite>(), 28 * 4);
    assert_eq!(std::mem::size_of::<SubpixelSprite>(), 28 * 4);
    assert_eq!(std::mem::size_of::<PolychromeSprite>(), 24 * 4);
}

#[test]
fn webgl_quad_layout_matches_fixed_decoder() {
    let quad = Quad {
        order: 41,
        border_style: BorderStyle::Dashed,
        bounds: Bounds {
            origin: Point {
                x: 1.0.into(),
                y: 2.0.into(),
            },
            size: Size {
                width: 3.0.into(),
                height: 4.0.into(),
            },
        },
        content_mask: ContentMask {
            bounds: Bounds {
                origin: Point {
                    x: 5.0.into(),
                    y: 6.0.into(),
                },
                size: Size {
                    width: 7.0.into(),
                    height: 8.0.into(),
                },
            },
        },
        background: linear_gradient(
            11.0,
            linear_color_stop(
                Hsla {
                    h: 12.0,
                    s: 13.0,
                    l: 14.0,
                    a: 15.0,
                },
                16.0,
            ),
            linear_color_stop(
                Hsla {
                    h: 17.0,
                    s: 18.0,
                    l: 19.0,
                    a: 20.0,
                },
                21.0,
            ),
        )
        .color_space(ColorSpace::Oklab),
        border_color: Hsla {
            h: 22.0,
            s: 23.0,
            l: 24.0,
            a: 25.0,
        },
        corner_radii: Corners {
            top_left: 26.0.into(),
            top_right: 27.0.into(),
            bottom_right: 28.0.into(),
            bottom_left: 29.0.into(),
        },
        border_widths: Edges {
            top: 30.0.into(),
            right: 31.0.into(),
            bottom: 32.0.into(),
            left: 33.0.into(),
        },
    };

    let bytes = unsafe { WgpuRendererCore::instance_bytes(std::slice::from_ref(&quad)) };
    let words: &[u32] = bytemuck::cast_slice(bytes);
    assert_eq!(
        words,
        &[
            41,
            1,
            1.0_f32.to_bits(),
            2.0_f32.to_bits(),
            3.0_f32.to_bits(),
            4.0_f32.to_bits(),
            5.0_f32.to_bits(),
            6.0_f32.to_bits(),
            7.0_f32.to_bits(),
            8.0_f32.to_bits(),
            1,
            1,
            0,
            0,
            0,
            0,
            11.0_f32.to_bits(),
            12.0_f32.to_bits(),
            13.0_f32.to_bits(),
            14.0_f32.to_bits(),
            15.0_f32.to_bits(),
            16.0_f32.to_bits(),
            17.0_f32.to_bits(),
            18.0_f32.to_bits(),
            19.0_f32.to_bits(),
            20.0_f32.to_bits(),
            21.0_f32.to_bits(),
            0,
            22.0_f32.to_bits(),
            23.0_f32.to_bits(),
            24.0_f32.to_bits(),
            25.0_f32.to_bits(),
            26.0_f32.to_bits(),
            27.0_f32.to_bits(),
            28.0_f32.to_bits(),
            29.0_f32.to_bits(),
            30.0_f32.to_bits(),
            31.0_f32.to_bits(),
            32.0_f32.to_bits(),
            33.0_f32.to_bits(),
        ]
    );
}

#[cfg(target_os = "linux")]
#[test]
fn paths_use_the_current_viewport_after_frames_without_paths() -> anyhow::Result<()> {
    use gpui::{Path, bounds, point, px, size};

    let _gpu = gpu_test();
    let mut renderer = WgpuHeadlessRenderer::new()?;
    let empty = Scene::default();
    let mut scene = Scene::default();
    let mut path = Path::new(point(px(4.), px(4.)));
    path.line_to(point(px(40.), px(4.)));
    path.line_to(point(px(4.), px(40.)));
    let mut path = path.scale(1.);
    path.color = gpui::red().into();
    path.content_mask = ContentMask {
        bounds: bounds(point(px(0.), px(0.)), size(px(128.), px(128.))).scale(1.),
    };
    scene.insert_primitive(path);
    scene.finish();

    for viewport in [
        device_size(64, 48),
        device_size(83, 67),
        device_size(64, 48),
    ] {
        let blank = renderer.render_scene_to_image(&empty, viewport)?;
        assert!(blank.pixels().all(|pixel| pixel.0 == BLACK));
        let rendered = renderer.render_scene_to_image(&scene, viewport)?;
        assert_pixel(&rendered, 12, 12, RED);
        assert_pixel(&rendered, 48, 40, BLACK);
        let redrawn = renderer.render_scene_to_image(&scene, viewport)?;
        assert_eq!(redrawn.as_raw(), rendered.as_raw());
    }
    Ok(())
}

#[cfg(target_os = "linux")]
fn dense_scene_with_path() -> Scene {
    use gpui::{Path, bounds, point, px, size};

    let mut scene = Scene::default();
    for y in 0..80 {
        for x in 0..120 {
            scene.insert_primitive(solid_quad(
                (x * 6 + 2) as f32,
                (y * 6 + 2) as f32,
                4.,
                4.,
                gpui::red(),
            ));
        }
    }

    let mut path = Path::new(point(px(728.), px(4.)));
    path.line_to(point(px(758.), px(4.)));
    path.line_to(point(px(728.), px(34.)));
    let mut path = path.scale(1.);
    path.color = gpui::blue().into();
    path.content_mask = ContentMask {
        bounds: bounds(point(px(0.), px(0.)), size(px(768.), px(512.))).scale(1.),
    };
    scene.insert_primitive(path);
    scene.finish();
    scene
}

#[cfg(target_os = "linux")]
#[test]
fn first_dense_frame_renders_quads_and_paths() -> anyhow::Result<()> {
    let _gpu = gpu_test();
    let mut renderer = WgpuHeadlessRenderer::new()?;
    let scene = dense_scene_with_path();
    let viewport = device_size(768, 512);
    let first = renderer.render_scene_to_image(&scene, viewport)?;
    assert_pixel(&first, 3, 3, RED);
    assert_pixel(&first, 717, 477, RED);
    assert_pixel(&first, 733, 9, BLUE);
    assert_pixel(&first, 727, 9, BLACK);
    let second = renderer.render_scene_to_image(&scene, viewport)?;
    assert_eq!(first.as_raw(), second.as_raw());
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "manual native GPU benchmark for the first dense frame"]
fn measure_first_dense_frame() -> anyhow::Result<()> {
    use std::time::{Duration, Instant};

    let _gpu = gpu_test();
    let viewport = device_size(768, 512);
    let scene = dense_scene_with_path();
    let mut first = [Duration::ZERO; 9];
    let mut repeated = [Duration::ZERO; 9];
    for (first, repeated) in first.iter_mut().zip(repeated.iter_mut()) {
        let mut renderer = WgpuHeadlessRenderer::new()?;
        let start = Instant::now();
        let initial = renderer.render_scene_to_image(&scene, viewport)?;
        *first = start.elapsed();
        let start = Instant::now();
        let subsequent = renderer.render_scene_to_image(&scene, viewport)?;
        *repeated = start.elapsed();
        assert_pixel(&initial, 717, 477, RED);
        assert_pixel(&initial, 733, 9, BLUE);
        assert_eq!(initial.as_raw(), subsequent.as_raw());
    }
    first.sort_unstable();
    repeated.sort_unstable();
    eprintln!("first={first:?}, repeated={repeated:?}");
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
#[ignore = "manual native GPU frame submission workload"]
fn measure_frames_with_mostly_empty_primitive_arrays() -> anyhow::Result<()> {
    use std::time::{Duration, Instant};

    let _gpu = gpu_test();
    let mut renderer = WgpuHeadlessRenderer::new()?;
    let mut scene = Scene::default();
    scene.insert_primitive(solid_quad(4., 4., 80., 40., gpui::red()));
    scene.insert_primitive(solid_quad(16., 12., 30., 20., gpui::blue()));
    scene.finish();
    let viewport = device_size(640, 480);
    renderer.render_scene_to_image(&scene, viewport)?;

    let mut submissions = [Duration::ZERO; 480];
    let start = Instant::now();
    for sample in &mut submissions {
        let setup = Instant::now();
        renderer.render_scene(&scene, viewport)?;
        *sample = setup.elapsed();
    }
    let image = renderer.render_scene_to_image(&scene, viewport)?;
    let elapsed = start.elapsed();
    assert_pixel(&image, 8, 8, RED);
    assert_pixel(&image, 24, 16, BLUE);
    submissions.sort_unstable();
    println!(
        "480 GPU frames elapsed_us={} submit_p50_us={} submit_p95_us={}",
        elapsed.as_micros(),
        submissions[239].as_micros(),
        submissions[455].as_micros(),
    );
    Ok(())
}

#[cfg(target_os = "linux")]
mod atlas_sprites;

#[cfg(target_os = "linux")]
fn bounded_path_scene(x: f32, y: f32) -> Scene {
    use gpui::{bounds, point, px, size};
    let mut scene = Scene::default();
    let triangle = |x: f32, y: f32, color: Background| {
        let mut path = Path::new(point(px(x), px(y)));
        path.line_to(point(px(x + 48.25), px(y + 3.5)));
        path.line_to(point(px(x + 4.5), px(y + 45.75)));
        let mut path = path.scale(1.25);
        path.color = color;
        path.content_mask = ContentMask {
            bounds: bounds(point(px(x + 1.75), px(y - 1.5)), size(px(39.5), px(49.75))).scale(1.25),
        };
        path
    };
    scene.insert_primitive(triangle(
        x,
        y,
        linear_gradient(
            37.,
            linear_color_stop(gpui::red().opacity(0.65), 0.),
            linear_color_stop(gpui::green().opacity(0.72), 1.),
        ),
    ));
    scene.insert_primitive(triangle(
        x + 11.5,
        y + 4.5,
        gpui::blue().opacity(0.47).into(),
    ));
    scene.insert_primitive(solid_quad(
        x * 1.25 + 14.,
        y * 1.25 + 14.,
        20.,
        9.,
        gpui::red().opacity(0.35),
    ));
    scene.insert_primitive(triangle(
        x + 3.5,
        y + 9.75,
        gpui::blue().opacity(0.25).into(),
    ));
    scene.finish();
    scene
}

#[cfg(target_os = "linux")]
#[test]
fn cropped_path_targets_preserve_translated_clipped_and_blended_pixels() -> anyhow::Result<()> {
    let _gpu = gpu_test();
    let mut renderer = WgpuHeadlessRenderer::new()?;
    let mut oracle = WgpuHeadlessRenderer::new()?;
    for (viewport, x, y) in [
        (device_size(960, 640), 433.25, 248.5),
        (device_size(960, 640), 630.75, 405.5),
        (device_size(640, 480), 485.25, 350.),
        (device_size(640, 480), -10.75, 14.),
    ] {
        let scene = bounded_path_scene(x, y);
        let compact = renderer.render_scene_to_image(&scene, viewport)?;
        oracle.core.ensure_intermediate_textures(viewport);
        let reference = oracle.render_scene_to_image(&scene, viewport)?;
        assert!(compact.pixels().any(|pixel| pixel.0 != BLACK));
        let largest_difference = compact
            .as_raw()
            .iter()
            .zip(reference.as_raw())
            .map(|(a, b)| a.abs_diff(*b))
            .max()
            .unwrap();
        assert!(
            largest_difference <= 1,
            "path pixel difference {largest_difference} at {x}, {y}"
        );
    }
    Ok(())
}

#[cfg(target_os = "linux")]
#[test]
fn a_small_path_does_not_allocate_frame_sized_attachments() -> anyhow::Result<()> {
    let _gpu = gpu_test();
    let mut renderer = WgpuHeadlessRenderer::new()?;
    let scene = bounded_path_scene(433.25, 248.5);
    renderer.render_scene(&scene, device_size(1920, 1080))?;
    let resources = &renderer.core.resources;
    let resolved = resources
        .path_intermediate_texture
        .as_ref()
        .expect("rendering a path creates a resolved attachment");
    // Use the actual textures' logical size so the budget also runs on
    // backends without an allocator report.
    let bytes: u64 = std::iter::once(resolved)
        .chain(resources.path_msaa_texture.as_ref())
        .map(|texture| {
            u64::from(texture.width())
                * u64::from(texture.height())
                * u64::from(texture.sample_count())
                * u64::from(texture.format().block_copy_size(None).unwrap())
        })
        .sum();
    assert!(bytes <= 1024 * 1024, "{bytes} path attachment bytes");
    Ok(())
}
