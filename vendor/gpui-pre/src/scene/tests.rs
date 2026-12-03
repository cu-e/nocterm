// SPDX-License-Identifier: Apache-2.0

use super::{MonochromeSprite, Path, PolychromeSprite, Quad, Scene};
use crate::{
    AtlasTextureId, AtlasTextureKind, AtlasTile, ContentMask, DevicePixels, ScaledPixels, TileId,
    black, bounds, point, px, size,
};
use std::ops::Range;

#[test]
fn only_finished_window_draw_lists_have_presentation_identity() {
    let mut standalone = Scene::default();
    standalone.finish();
    assert!(standalone.window_scene_id().is_none());

    let mut first = Scene::for_window();
    let mut second = Scene::for_window();
    assert!(first.window_scene_id().is_none());
    first.finish();
    second.finish();
    let presented = first.window_scene_id().unwrap();
    assert_eq!(first.window_scene_id(), Some(presented));
    assert_ne!(second.window_scene_id(), Some(presented));

    first.clear();
    assert!(first.window_scene_id().is_none());
    first.finish();
    assert_ne!(first.window_scene_id(), Some(presented));
    first.insert_primitive(glyph(9, 20));
    assert!(first.window_scene_id().is_none());
}

fn area() -> crate::Bounds<ScaledPixels> {
    bounds(point(px(0.), px(0.)), size(px(120.), px(80.))).scale(1.)
}

fn glyph(x: usize, tile: u32) -> MonochromeSprite {
    MonochromeSprite {
        order: 0,
        pad: 0,
        bounds: bounds(point(px(x as f32), px(3.)), size(px(8.), px(16.))).scale(1.),
        content_mask: ContentMask { bounds: area() },
        color: black(),
        tile: AtlasTile {
            texture_id: AtlasTextureId {
                index: tile % 3,
                kind: AtlasTextureKind::Monochrome,
            },
            tile_id: TileId(tile),
            padding: 0,
            bounds: bounds(
                point(DevicePixels(0), DevicePixels(0)),
                size(DevicePixels(8), DevicePixels(16)),
            ),
        },
        transformation: Default::default(),
    }
}

fn paint_cached_geometry(scene: &mut Scene) -> Range<usize> {
    let start = scene.len();
    scene.push_layer(area());
    // The first tile is displaced by sorting. Equal tiles must keep submission order.
    for (x, tile) in [7, 2, 7, 1, 2, 2].into_iter().enumerate() {
        let sprite = glyph(8 + x * 11, tile);
        scene.insert_primitive(sprite);
        scene.insert_primitive(PolychromeSprite {
            order: 0,
            pad: 0,
            grayscale: false.into(),
            opacity: 1.,
            bounds: sprite.bounds,
            content_mask: sprite.content_mask,
            corner_radii: Default::default(),
            tile: AtlasTile {
                texture_id: AtlasTextureId {
                    kind: AtlasTextureKind::Polychrome,
                    ..sprite.tile.texture_id
                },
                ..sprite.tile
            },
        });
    }
    scene.push_layer(area());
    paint_path(scene, 10.);
    scene.pop_layer();
    scene.pop_layer();
    start..scene.len()
}

fn paint_path(scene: &mut Scene, left: f32) {
    let mut path = Path::new(point(px(left), px(10.)));
    path.line_to(point(px(50.), px(15.)));
    path.curve_to(point(px(40.), px(60.)), point(px(30.), px(45.)));
    let mut path = path.scale(1.);
    path.content_mask = ContentMask { bounds: area() };
    scene.insert_primitive(path);
}

fn paint_cover(scene: &mut Scene, count: usize) {
    for x in 0..count {
        let sprite = glyph(8 + x * 2, x as u32);
        scene.insert_primitive(Quad {
            bounds: sprite.bounds,
            content_mask: sprite.content_mask,
            ..Quad::default()
        });
        scene.insert_primitive(sprite);
        paint_path(scene, 8. + x as f32);
    }
}

fn assert_same_gpu_input(actual: &mut Scene, reference: &mut Scene) {
    actual.finish();
    reference.finish();
    assert_eq!(actual.quads, reference.quads);
    assert_eq!(actual.monochrome_sprites, reference.monochrome_sprites);
    assert_eq!(actual.polychrome_sprites, reference.polychrome_sprites);
    assert_eq!(actual.paths, reference.paths);
    assert_eq!(
        format!("{:?}", actual.batches().collect::<Vec<_>>()),
        format!("{:?}", reference.batches().collect::<Vec<_>>()),
    );
}

#[test]
fn adjacent_frames_keep_original_sprite_order_and_path_ids_during_range_replay() {
    let mut previous = Scene::for_window();
    let mut next = Scene::for_window();
    paint_cover(&mut previous, 3);
    let mut range = paint_cached_geometry(&mut previous);
    previous.finish();

    for count in [8, 0, 3, 5, 1, 0, 4] {
        let mut reference = Scene::default();
        paint_cover(&mut reference, count);
        paint_cached_geometry(&mut reference);
        paint_cover(&mut reference, 2);

        next.clear();
        paint_cover(&mut next, count);
        let start = next.len();
        next.replay(range, &previous);
        range = start..next.len();
        paint_cover(&mut next, 2);
        assert_same_gpu_input(&mut next, &mut reference);
        std::mem::swap(&mut previous, &mut next);
    }
}

#[test]
fn an_already_sorted_frame_does_not_reuse_the_previous_frames_sprite_positions() {
    let mut scene = Scene::for_window();
    scene.push_layer(area());
    scene.insert_primitive(glyph(9, 20));
    scene.insert_primitive(glyph(22, 10));
    scene.pop_layer();
    scene.finish();
    assert_eq!(scene.monochrome_sprites[0].tile.tile_id, TileId(10));

    scene.clear();
    scene.push_layer(area());
    scene.insert_primitive(glyph(12, 1));
    scene.insert_primitive(glyph(25, 2));
    scene.pop_layer();
    scene.finish();

    let mut replayed = Scene::for_window();
    replayed.replay(1..2, &scene);
    replayed.finish();
    assert_eq!(replayed.monochrome_sprites.len(), 1);
    assert_eq!(replayed.monochrome_sprites[0].tile.tile_id, TileId(1));
    assert_eq!(replayed.monochrome_sprites[0].bounds, glyph(12, 1).bounds);
}
