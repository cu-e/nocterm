// Nocterm modifications, licensed under the upstream Apache-2.0 license.
use super::*;
use gpui::{
    AtlasKey, AtlasTile, FontId, GlyphId, ImageId, PlatformAtlas, RenderGlyphParams,
    RenderImageParams, point, px,
};
use std::{
    borrow::Cow,
    time::{Duration, Instant},
};

fn glyph_key(subpixel_rendering: bool) -> AtlasKey {
    AtlasKey::Glyph(RenderGlyphParams {
        font_id: FontId(1),
        glyph_id: GlyphId(1),
        font_size: px(12.),
        subpixel_variant: point(0, 0),
        scale_factor: 1.,
        is_emoji: false,
        subpixel_rendering,
        dilation: 0,
    })
}

fn image_key(id: usize) -> AtlasKey {
    AtlasKey::Image(RenderImageParams {
        image_id: ImageId(id),
        frame_index: 0,
    })
}

fn upload(atlas: &dyn PlatformAtlas, key: AtlasKey, pixels: &[u8]) -> Result<AtlasTile> {
    atlas
        .get_or_insert_with(key, &mut || {
            Ok(Some((device_size(2, 2), Cow::Borrowed(pixels))))
        })?
        .context("test sprite tile missing")
}

fn mixed_scene(columns: u32, rows: u32, tiles: [AtlasTile; 3]) -> Scene {
    let mut scene = Scene::default();
    for index in 0..columns * rows {
        let x = (index % columns) as f32 * 16.;
        let y = (index / columns) as f32 * 16.;
        let mut quad = solid_quad(x, y, 16., 16., gpui::blue());
        quad.order = index * 2;
        scene.quads.push(quad);
        let bounds = solid_quad(x + 4., y + 4., 8., 8., gpui::red()).bounds;
        let content_mask = ContentMask {
            bounds: quad.bounds,
        };
        let order = quad.order + 1;
        match index % 3 {
            0 => scene.monochrome_sprites.push(MonochromeSprite {
                order,
                pad: 0,
                bounds,
                content_mask,
                color: gpui::red(),
                tile: tiles[0],
                transformation: Default::default(),
            }),
            1 => scene.subpixel_sprites.push(SubpixelSprite {
                order,
                pad: 0,
                bounds,
                content_mask,
                color: gpui::red(),
                tile: tiles[1],
                transformation: Default::default(),
            }),
            _ => scene.polychrome_sprites.push(PolychromeSprite {
                order,
                pad: 0,
                grayscale: false.into(),
                opacity: 1.,
                bounds,
                content_mask,
                corner_radii: Corners::default(),
                tile: tiles[2],
            }),
        }
    }
    scene.finish();
    scene
}

fn tiles(atlas: &dyn PlatformAtlas) -> Result<[AtlasTile; 3]> {
    Ok([
        upload(atlas, glyph_key(false), &[255; 4])?,
        upload(atlas, glyph_key(true), &[255; 16])?,
        upload(atlas, image_key(1), &[255; 16])?,
    ])
}

#[test]
fn atlas_sprites_draw_after_quads_and_use_recycled_texture_slots() -> Result<()> {
    let _gpu = gpu_test();
    let mut renderer = WgpuHeadlessRenderer::new()?;
    let atlas = renderer.sprite_atlas();
    let mut tiles = tiles(atlas.as_ref())?;
    let viewport = device_size(48, 16);
    let scene = mixed_scene(3, 1, tiles);
    let pixels = renderer.render_scene_to_image(&scene, viewport)?;
    assert_pixel(&pixels, 1, 1, BLUE);
    assert_pixel(&pixels, 8, 8, RED);
    assert_pixel(&pixels, 24, 8, RED);
    assert_pixel(&pixels, 40, 8, [255; 4]);

    let first_texture = tiles[2].texture_id;
    atlas.remove(&image_key(1));
    tiles[2] = upload(
        atlas.as_ref(),
        image_key(2),
        &[0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255, 0, 0, 0, 255],
    )?;
    assert_eq!(tiles[2].texture_id, first_texture);
    let scene = mixed_scene(3, 1, tiles);
    let pixels = renderer.render_scene_to_image(&scene, viewport)?;
    assert_pixel(&pixels, 8, 8, RED);
    assert_pixel(&pixels, 24, 8, RED);
    assert_pixel(&pixels, 40, 8, BLACK);

    atlas.remove(&image_key(2));
    let pixels = renderer.render_scene_to_image(&scene, viewport)?;
    assert_pixel(&pixels, 40, 8, BLUE);
    Ok(())
}

#[test]
#[ignore = "manual native mixed sprite frame workload"]
fn measure_atlas_discovery_in_mixed_sprite_frames() -> Result<()> {
    let _gpu = gpu_test();
    let mut renderer = WgpuHeadlessRenderer::new()?;
    let atlas = renderer.sprite_atlas();
    let viewport = device_size(640, 480);
    let scene = mixed_scene(40, 30, tiles(atlas.as_ref())?);
    renderer.render_scene_to_image(&scene, viewport)?;
    let mut samples = [Duration::ZERO; 180];
    let start = Instant::now();
    for sample in &mut samples {
        let frame_start = Instant::now();
        renderer.render_scene(&scene, viewport)?;
        *sample = frame_start.elapsed();
    }
    let pixels = renderer.render_scene_to_image(&scene, viewport)?;
    let elapsed = start.elapsed();
    assert_pixel(&pixels, 8, 8, RED);
    assert_pixel(&pixels, 24, 8, RED);
    assert_pixel(&pixels, 40, 8, [255; 4]);
    samples.sort_unstable();
    println!(
        "{} mixed frames elapsed_us={} submit_p50_us={} submit_p95_us={}",
        samples.len(),
        elapsed.as_micros(),
        samples[89].as_micros(),
        samples[170].as_micros(),
    );
    Ok(())
}

#[test]
fn large_polychrome_atlas_pages_keep_preview_pixels_and_use_less_space() -> Result<()> {
    let _gpu = gpu_test();
    let mut renderer = WgpuHeadlessRenderer::new()?;
    let atlas = Arc::clone(&renderer.core.atlas);
    let size = device_size(640, 640);
    let viewport = device_size(1120, 770);
    let pixels = detailed_bgra_preview(size);
    let key = image_key(1);

    atlas.add_standard_color_page_for_test();
    let reference =
        render_preview_sizes(&mut renderer, key.clone(), size, &pixels, viewport, 1024)?;
    atlas.remove(&key);
    let compact = render_preview_sizes(&mut renderer, key, size, &pixels, viewport, 641)?;

    // Non-power-of-two UV normalization changes only bilinear rounding.
    let max_error = reference
        .as_raw()
        .iter()
        .zip(compact.as_raw())
        .map(|(expected, actual)| expected.abs_diff(*actual))
        .max()
        .unwrap();
    assert!(
        max_error <= 2,
        "large page changed a channel by {max_error}"
    );

    let small_pixels = vec![255; 64 * 64 * 4];
    let small = atlas
        .get_or_insert_with(image_key(2), &mut || {
            Ok(Some((device_size(64, 64), Cow::Borrowed(&small_pixels))))
        })?
        .context("small sprite tile missing")?;
    let texture = atlas
        .get_texture_info(small.texture_id)
        .context("small page missing")?;
    assert_eq!(
        (
            texture.view.texture().width(),
            texture.view.texture().height()
        ),
        (1024, 1024)
    );
    Ok(())
}

fn render_preview_sizes(
    renderer: &mut WgpuHeadlessRenderer,
    key: AtlasKey,
    image_size: Size<DevicePixels>,
    pixels: &[u8],
    viewport: Size<DevicePixels>,
    atlas_edge: u32,
) -> Result<image::RgbaImage> {
    let atlas = Arc::clone(&renderer.core.atlas);
    let tile = atlas
        .get_or_insert_with(key, &mut || Ok(Some((image_size, Cow::Borrowed(pixels)))))?
        .context("large sprite tile missing")?;
    let texture = atlas
        .get_texture_info(tile.texture_id)
        .context("large page missing")?;
    assert_eq!(
        (
            texture.view.texture().width(),
            texture.view.texture().height()
        ),
        (atlas_edge, atlas_edge)
    );

    let mut scene = Scene::default();
    scene
        .quads
        .push(solid_quad(0., 0., 1120., 770., gpui::blue()));
    for (index, (x, y, width, height)) in [
        (8., 7., 56., 56.),
        (77., 7., 112., 112.),
        (8., 130., 227., 156.),
        (307., 7., 800., 750.),
    ]
    .into_iter()
    .enumerate()
    {
        let bounds = solid_quad(x, y, width, height, gpui::red()).bounds;
        scene.polychrome_sprites.push(PolychromeSprite {
            order: index as u32 + 1,
            pad: 0,
            bounds,
            content_mask: ContentMask { bounds },
            grayscale: false.into(),
            opacity: 1.,
            corner_radii: Corners::default(),
            tile,
        });
    }
    scene.finish();
    renderer.render_scene_to_image(&scene, viewport)
}

fn detailed_bgra_preview(size: Size<DevicePixels>) -> Vec<u8> {
    let mut pixels = Vec::with_capacity(size.width.0 as usize * size.height.0 as usize * 4);
    for y in 0..size.height.0 {
        for x in 0..size.width.0 {
            let alpha = ((x * 3 + y * 5) % 256) as u16;
            for channel in [x * 7 + y * 11, x * 13 + y * 17, x * 19 + y * 23] {
                pixels.push((((channel % 256) as u16 * alpha) / 255) as u8);
            }
            pixels.push(alpha as u8);
        }
    }
    pixels
}
