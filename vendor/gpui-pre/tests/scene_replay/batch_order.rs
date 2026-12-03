// SPDX-License-Identifier: Apache-2.0

use gpui::{
    AtlasTextureId, AtlasTextureKind, AtlasTile, ContentMask, DevicePixels, MonochromeSprite,
    PrimitiveBatch, Quad, Scene, TileId, Underline, black, bounds, point, px, size,
};

fn quad(order: u32) -> Quad {
    let bounds = bounds(point(px(4.), px(4.)), size(px(12.), px(12.))).scale(1.);
    Quad {
        order,
        bounds,
        content_mask: ContentMask { bounds },
        ..Quad::default()
    }
}

fn underline(order: u32) -> Underline {
    let quad = quad(order);
    Underline {
        order,
        pad: 0,
        bounds: quad.bounds,
        content_mask: quad.content_mask,
        color: black(),
        thickness: px(2.).scale(1.),
        wavy: false.into(),
    }
}

fn sprite(order: u32, tile: u32, page: u32) -> MonochromeSprite {
    let quad = quad(order);
    MonochromeSprite {
        order,
        pad: 0,
        bounds: quad.bounds,
        content_mask: quad.content_mask,
        color: black(),
        tile: AtlasTile {
            texture_id: AtlasTextureId {
                index: page,
                kind: AtlasTextureKind::Monochrome,
            },
            tile_id: TileId(tile),
            padding: 0,
            bounds: bounds(
                point(DevicePixels(0), DevicePixels(0)),
                size(DevicePixels(8), DevicePixels(12)),
            ),
        },
        transformation: Default::default(),
    }
}

#[test]
fn batches_keep_layer_type_and_atlas_page_order() {
    use PrimitiveBatch::*;

    let mut scene = Scene::default();
    scene.quads.extend([0, 1, 2, 4].map(quad));
    scene.underlines.extend([2, 4].map(underline));
    scene.monochrome_sprites.extend([
        sprite(1, 11, 7),
        sprite(1, 10, 2),
        sprite(2, 12, 7),
        sprite(3, 13, 7),
    ]);
    scene.finish();

    let mut batches = scene.batches();
    assert!(matches!(batches.next(), Some(Quads(range)) if range == (0..2)));
    assert!(matches!(
        batches.next(),
        Some(MonochromeSprites { texture_id, range }) if texture_id.index == 2 && range == (0..1)
    ));
    assert!(matches!(
        batches.next(),
        Some(MonochromeSprites { texture_id, range }) if texture_id.index == 7 && range == (1..2)
    ));
    assert!(matches!(batches.next(), Some(Quads(range)) if range == (2..3)));
    assert!(matches!(batches.next(), Some(Underlines(range)) if range == (0..1)));
    assert!(matches!(
        batches.next(),
        Some(MonochromeSprites { texture_id, range }) if texture_id.index == 7 && range == (2..4)
    ));
    assert!(matches!(batches.next(), Some(Quads(range)) if range == (3..4)));
    assert!(matches!(batches.next(), Some(Underlines(range)) if range == (1..2)));
    assert!(batches.next().is_none());
}

#[test]
fn batches_return_the_full_range_when_only_one_stream_remains() {
    let mut scene = Scene::default();
    assert!(scene.batches().next().is_none());
    scene
        .quads
        .extend([0, u32::MAX - 2, u32::MAX - 1].map(quad));
    scene.finish();

    let mut batches = scene.batches();
    assert!(matches!(batches.next(), Some(PrimitiveBatch::Quads(range)) if range == (0..3)));
    assert!(batches.next().is_none());
}

#[test]
#[ignore = "manual scene batch traversal workload"]
fn measure_scene_batch_traversal() {
    use std::{hint::black_box, time::Instant};

    const LAYERS: u32 = 8_000;
    const FRAMES: usize = 120;
    for (name, mixed, per_frame) in [("mixed", true, LAYERS as usize * 2), ("glyphs", false, 1)] {
        let mut scene = Scene::default();
        for order in 0..LAYERS {
            if mixed {
                scene.quads.push(quad(order));
            }
            let page = if mixed { order % 6 } else { 0 };
            scene.monochrome_sprites.push(sprite(order, order, page));
        }
        scene.finish();

        let start = Instant::now();
        let mut visited = 0;
        for _ in 0..FRAMES {
            for batch in black_box(&scene).batches() {
                black_box(batch);
                visited += 1;
            }
        }
        assert_eq!(visited, FRAMES * per_frame);
        println!(
            "{name} frames={FRAMES} batches={visited} elapsed_us={}",
            start.elapsed().as_micros(),
        );
    }
}
