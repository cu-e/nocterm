use super::*;
use gpui_kit::{
    Context, Quad, ScrollDelta, TestAppContext, TestSupportExt as _, WindowOptions, px, rgb,
    test::TestWindowExt as _,
};
use nocterm_settings::SettingsDocument;
use nocterm_store::SettingsConfig;
use nocterm_ui::DesignTokens;

struct Grid {
    loads: Vec<f32>,
    virtualized: bool,
}

fn fill_color() -> Hsla {
    rgb(0x20dc30).into()
}

impl Render for Grid {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let grid = if self.virtualized {
            grid(&self.loads, fill_color(), cx)
        } else {
            cells(&self.loads, 0, DENSE_COLUMNS, fill_color(), cx).into_any_element()
        };
        div()
            .id("core-grid-viewport")
            .test_support()
            .w(rems(26.))
            .h(px(185.))
            .overflow_y_scroll()
            .child(grid)
    }
}

fn window(cx: &mut TestAppContext, virtualized: bool) -> gpui_kit::AnyWindowHandle {
    cx.update(|cx| {
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| {
            cx.new(|_| Grid {
                loads: (0..257).map(|index| 10. + (index % 57) as f32).collect(),
                virtualized,
            })
        })
        .unwrap()
        .0
    })
}

fn meter_quads(
    cx: &mut TestAppContext,
    handle: gpui_kit::AnyWindowHandle,
    scale: f32,
    rem: f32,
    scroll: f32,
) -> Vec<Quad> {
    cx.update_window(handle, |_, window, cx| {
        window.set_scale_factor(scale);
        window.set_rem_size(px(rem));
        window.render_frame(cx);
        if scroll != 0. {
            window.scroll(
                "core-grid-viewport",
                ScrollDelta::Pixels(point(px(0.), px(-scroll))),
                cx,
            );
            window.render_frame(cx);
        }
        let viewport = window
            .find("core-grid-viewport")
            .bounds()
            .scale(window.scale_factor());
        let mut meters = window
            .painted_quads()
            .into_iter()
            .filter(|quad| {
                quad.background.as_solid() == Some(fill_color())
                    && quad.bounds.intersects(&viewport)
            })
            .collect::<Vec<_>>();
        for quad in &mut meters {
            quad.order = 0;
            quad.content_mask.bounds = quad
                .content_mask
                .bounds
                .intersect(&quad.bounds)
                .intersect(&viewport);
        }
        meters.sort_by(|left, right| {
            left.bounds
                .top()
                .partial_cmp(&right.bounds.top())
                .unwrap()
                .then_with(|| {
                    left.bounds
                        .left()
                        .partial_cmp(&right.bounds.left())
                        .unwrap()
                })
        });
        meters
    })
    .unwrap()
}

#[gpui_kit::test]
fn the_visible_meter_geometry_matches_the_full_grid_when_scrolled_and_scaled(
    cx: &mut TestAppContext,
) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        nocterm_ui::init(
            DesignTokens::builtin(),
            SettingsConfig::in_memory(SettingsDocument::default()).install(cx),
            cx,
        );
    });
    for (scale, rem) in [(1., 16.), (1.25, 16.), (1.5, 17.), (2., 16.)] {
        let full = window(cx, false);
        let clipped = window(cx, true);
        for scroll in [0., 285., 2500., -33.] {
            let expected = meter_quads(cx, full, scale, rem, scroll);
            let actual = meter_quads(cx, clipped, scale, rem, scroll);
            assert!(!expected.is_empty());
            assert_eq!(
                actual, expected,
                "scale {scale}, rem {rem}, scroll {scroll}"
            );
        }
    }
}
