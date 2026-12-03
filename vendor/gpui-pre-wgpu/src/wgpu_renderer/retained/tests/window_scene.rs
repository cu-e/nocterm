// SPDX-License-Identifier: Apache-2.0
// Nocterm regression tests for repeated finalized window scenes.

use super::*;
use gpui::{
    AppContext as _, HeadlessAppContext, IntoElement, NoopTextSystem, PlatformHeadlessRenderer,
    Render, Styled as _, UnderlineStyle, canvas, fill, px,
};

struct SceneView {
    rows: usize,
    hue: f32,
}

impl Render for SceneView {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let rows = self.rows;
        let hue = self.hue;
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                for row in 0..rows {
                    for column in 0..100 {
                        let color =
                            hsla((hue + (column % 11) as f32 / 11.).fract(), 0.65, 0.45, 0.8);
                        let cell = gpui::bounds(
                            bounds.origin + point(px(column as f32 * 24.), px(row as f32 * 22.)),
                            size(px(22.), px(20.)),
                        );
                        window.paint_quad(fill(cell, color));
                    }
                }
            },
        )
        .size_full()
    }
}

struct RetainedWindowFixture {
    renderer: WgpuHeadlessRenderer,
    measure: bool,
    min_batches: usize,
}

impl PlatformHeadlessRenderer for RetainedWindowFixture {
    fn render_scene_to_image(
        &mut self,
        scene: &Scene,
        dimensions: Size<DevicePixels>,
    ) -> Result<image::RgbaImage> {
        assert!(scene.window_scene_id().is_some());
        if self.min_batches > 0 {
            assert!(scene.batches().count() >= self.min_batches);
        }
        let renderer = &mut self.renderer;
        if self.measure {
            assert_eq!(scene.quads.len(), 6_000);
            measure_repeated_presentations(renderer, scene, dimensions)?;
        }
        let clear = wgpu::Color::BLACK;
        let oracle = full(renderer, scene, dimensions, false, clear)?;
        let saved = renderer.render_target.take();
        for _ in 0..3 {
            renderer.render_target = None;
            let direct_repeat = full(renderer, scene, dimensions, false, clear)?;
            assert_eq!(direct_repeat.as_raw(), oracle.as_raw());
        }

        let mut replacement = Scene::default();
        replacement.insert_primitive(quad(0, rect(0., 0., 25., 25.), gpui::white()));
        replacement.finish();
        let replaced = full(renderer, &replacement, dimensions, false, clear)?;
        assert_ne!(replaced.as_raw(), oracle.as_raw());
        let restored = full(renderer, scene, dimensions, false, clear)?;
        assert_eq!(restored.as_raw(), oracle.as_raw());

        for _ in 0..2 {
            let target = copy_destination(renderer, dimensions);
            renderer.render_target = Some(HeadlessRenderTarget {
                view: target.create_view(&Default::default()),
                texture: target.clone(),
            });
            renderer
                .core
                .render_retained_surface(scene, &target, dimensions, false, clear)?;
            assert!(
                renderer.read_image()?.as_raw() == oracle.as_raw(),
                "a new swapchain image must receive the entire current frame"
            );
        }
        renderer.render_target = saved;
        renderer.check_gpu_errors()?;
        Ok(oracle)
    }

    fn render_scene(&mut self, scene: &Scene, dimensions: Size<DevicePixels>) -> Result<()> {
        self.renderer.render_scene(scene, dimensions)
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.renderer.sprite_atlas()
    }
}

fn app(measure: bool, min_batches: usize) -> HeadlessAppContext {
    HeadlessAppContext::with_platform(Arc::new(NoopTextSystem), Arc::new(()), move || {
        Ok(Some(Box::new(RetainedWindowFixture {
            renderer: WgpuHeadlessRenderer::new()?,
            measure,
            min_batches,
        })))
    })
}

#[test]
fn repeated_window_present_matches_new_draw_after_view_changes() -> Result<()> {
    let _gpu = gpu_test();
    let mut app = app(false, 0);
    let window = app.open_window(size(px(320.), px(240.)), |_, cx| {
        cx.new(|_| SceneView { rows: 11, hue: 0. })
    })?;
    app.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))?;
    let first = app.capture_screenshot(window.into())?;
    app.update(|cx| {
        window.update(cx, |view, _, cx| {
            view.hue = 0.6;
            cx.notify();
        })
    })?;
    app.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))?;
    let second = app.capture_screenshot(window.into())?;
    assert_ne!(first.as_raw(), second.as_raw());
    Ok(())
}

struct LayeredView(usize);

impl Render for LayeredView {
    fn render(&mut self, _: &mut gpui::Window, _: &mut gpui::Context<Self>) -> impl IntoElement {
        let layers = self.0;
        canvas(
            |_, _, _| (),
            move |bounds, (), window, _| {
                for layer in 0..layers {
                    let hue = layer as f32 / layers as f32;
                    window.paint_layer(bounds, |window| {
                        window.paint_quad(fill(bounds, hsla(hue, 0.8, 0.5, 0.5)));
                        window.paint_underline(
                            bounds.origin,
                            bounds.size.width,
                            &UnderlineStyle {
                                color: Some(hsla(hue, 0.5, 0.6, 0.6)),
                                thickness: px(10.),
                                wavy: false,
                            },
                        );
                    });
                }
            },
        )
        .size_full()
    }
}

#[test]
fn repeating_many_overlapping_batches_matches_new_draw_order() -> Result<()> {
    let _gpu = gpu_test();
    for layers in [12, 40] {
        let mut app = app(false, layers * 2);
        let window = app.open_window(size(px(160.), px(120.)), |_, cx| {
            cx.new(|_| LayeredView(layers))
        })?;
        app.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))?;
        app.capture_screenshot(window.into())?;
    }
    Ok(())
}

#[test]
#[ignore = "manual GPU benchmark of repeated finalized window presentations"]
fn measure_unchanged_window_presentations() -> Result<()> {
    let _gpu = gpu_test();
    let mut app = app(true, 0);
    let window = app.open_window(size(px(2560.), px(1440.)), |_, cx| {
        cx.new(|_| SceneView { rows: 60, hue: 0. })
    })?;
    app.update_window(window.into(), |_, window, cx| window.draw(cx).clear(cx))?;
    app.capture_screenshot(window.into())?;
    Ok(())
}
