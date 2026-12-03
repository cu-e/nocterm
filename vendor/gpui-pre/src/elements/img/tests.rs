// Nocterm modifications, licensed under the upstream Apache-2.0 license.
use super::*;
use crate::{
    Context, ParentElement as _, Render, TestAppContext, WindowHandle, div, point, px, size,
};
use image::{Frame, ImageBuffer, Rgba};

const TEST_IMG_ID: &str = "test-img";

fn test_image(frame_count: usize) -> Arc<RenderImage> {
    let frame = Frame::new(ImageBuffer::from_pixel(1, 1, Rgba([0, 0, 0, 0])));
    Arc::new(RenderImage::new(SmallVec::from_iter(
        (0..frame_count).map(|_| frame.clone()),
    )))
}

fn test_image_with_size(width: u32, height: u32) -> Arc<RenderImage> {
    let frame = Frame::new(ImageBuffer::from_pixel(width, height, Rgba([0, 0, 0, 0])));
    Arc::new(RenderImage::new(SmallVec::from_elem(frame, 1)))
}

#[gpui::test]
fn zero_frame_image_does_not_panic_on_paint(cx: &mut TestAppContext) {
    cx.add_empty_window()
        .draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, _| {
            img(ImageSource::Render(test_image(0))).into_any_element()
        });
}

#[gpui::test]
fn image_object_fit_cover_crops_to_element_bounds(cx: &mut TestAppContext) {
    let window = cx.add_empty_window();
    let image = test_image_with_size(200, 100);
    window.draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, _| {
        img(ImageSource::Render(image.clone()))
            .size_full()
            .object_fit(ObjectFit::Fill)
            .into_any_element()
    });
    let full_tile_bounds = window.update(|window, _| {
        window
            .rendered_frame
            .scene
            .polychrome_sprites
            .last()
            .expect("fill image should paint a sprite")
            .tile
            .bounds
    });

    window.draw(point(px(10.), px(20.)), size(px(100.), px(100.)), |_, _| {
        img(ImageSource::Render(image))
            .size_full()
            .object_fit(ObjectFit::Cover)
            .into_any_element()
    });

    let (rendered_bounds, rendered_tile_bounds, scale_factor) = window.update(|window, _| {
        let sprite = window
            .rendered_frame
            .scene
            .polychrome_sprites
            .last()
            .expect("cover image should paint a sprite");
        (sprite.bounds, sprite.tile.bounds, window.scale_factor())
    });
    assert_eq!(
        rendered_bounds,
        Bounds {
            origin: point(px(10.).scale(scale_factor), px(20.).scale(scale_factor)),
            size: size(px(100.).scale(scale_factor), px(100.).scale(scale_factor)),
        }
    );
    assert_eq!(
        (
            rendered_tile_bounds.origin.x.0 - full_tile_bounds.origin.x.0,
            rendered_tile_bounds.origin.y.0 - full_tile_bounds.origin.y.0,
            rendered_tile_bounds.size.width.0,
            rendered_tile_bounds.size.height.0,
        ),
        (50, 0, 100, 100),
    );
}

#[gpui::test]
fn explicit_aspect_ratio_is_not_overridden_by_intrinsic_ratio(cx: &mut TestAppContext) {
    let window = cx.add_empty_window();

    // A portrait image in a square container
    window.draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, _| {
        div()
            .size(px(100.))
            .overflow_hidden()
            .child(
                img(ImageSource::Render(test_image_with_size(100, 200)))
                    .size_full()
                    .aspect_square()
                    .object_fit(ObjectFit::Contain),
            )
            .into_any_element()
    });

    let (rendered_bounds, scale_factor) = window.update(|window, _| {
        let sprite = window
            .rendered_frame
            .scene
            .polychrome_sprites
            .last()
            .expect("contained image should paint a sprite");
        (sprite.bounds, window.scale_factor())
    });

    // The element stays 100x100, so the image is letterboxed horizontally
    assert_eq!(
        rendered_bounds,
        Bounds {
            origin: point(px(25.).scale(scale_factor), px(0.).scale(scale_factor)),
            size: size(px(50.).scale(scale_factor), px(100.).scale(scale_factor)),
        }
    );
}

#[gpui::test]
fn image_object_fit_cover_clamps_corner_radii_to_visible_bounds(cx: &mut TestAppContext) {
    let window = cx.add_empty_window();
    window.draw(point(px(0.), px(0.)), size(px(100.), px(100.)), |_, _| {
        img(ImageSource::Render(test_image_with_size(200, 100)))
            .size_full()
            .rounded(px(100.))
            .object_fit(ObjectFit::Cover)
            .into_any_element()
    });

    let (corner_radius, expected_corner_radius) = window.update(|window, _| {
        (
            window
                .rendered_frame
                .scene
                .polychrome_sprites
                .last()
                .map(|sprite| sprite.corner_radii.top_left),
            px(50.).scale(window.scale_factor()),
        )
    });
    assert_eq!(corner_radius, Some(expected_corner_radius));
}

struct PlaybackView {
    image: Option<Arc<RenderImage>>,
}

impl Render for PlaybackView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(self.image.clone().map(|image| img(image).id(TEST_IMG_ID)))
    }
}

fn open_playback_window(cx: &mut TestAppContext) -> WindowHandle<PlaybackView> {
    let frames = [10, 20].map(|width| {
        Frame::from_parts(
            ImageBuffer::from_pixel(width, 1, Rgba([0, 0, 0, 255])),
            0,
            0,
            image::Delay::from_numer_denom_ms(100, 1),
        )
    });
    let image = Arc::new(RenderImage::new(SmallVec::<[Frame; 1]>::from_iter(frames)));
    let window = cx.open_window(size(px(100.), px(100.)), move |_, _| PlaybackView {
        image: Some(image),
    });
    window
        .update(cx, |_, window, _| window.activate_window())
        .unwrap();
    cx.run_until_parked();
    window
}

fn painted_image_width(
    window: WindowHandle<PlaybackView>,
    cx: &mut TestAppContext,
) -> Option<Pixels> {
    window
        .update(cx, |_, window, _| {
            let scale = window.scale_factor();
            window
                .rendered_frame
                .scene
                .polychrome_sprites
                .last()
                .map(|sprite| px(sprite.bounds.size.width.0 / scale))
        })
        .unwrap()
}

#[gpui::test]
fn animated_image_waits_until_the_encoded_delay(cx: &mut TestAppContext) {
    let window = open_playback_window(cx);
    assert_eq!(painted_image_width(window, cx), Some(px(10.)));
    assert_eq!(
        window
            .update(cx, |_, window, cx| window.simulate_next_frame(cx))
            .unwrap(),
        0
    );
    cx.executor().advance_clock(Duration::from_millis(80));
    cx.run_until_parked();
    assert_eq!(painted_image_width(window, cx), Some(px(10.)));
    cx.executor().advance_clock(Duration::from_millis(30));
    cx.run_until_parked();
    assert_eq!(painted_image_width(window, cx), Some(px(20.)));
}

#[gpui::test]
fn replacing_an_animated_image_keeps_painting_after_its_pending_frame(cx: &mut TestAppContext) {
    let window = open_playback_window(cx);
    cx.executor().advance_clock(Duration::from_millis(110));
    cx.run_until_parked();
    assert_eq!(painted_image_width(window, cx), Some(px(20.)));
    window
        .update(cx, |view, _, cx| {
            view.image = Some(test_image_with_size(6, 1));
            cx.notify();
        })
        .unwrap();
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(400));
    cx.run_until_parked();
    assert_eq!(painted_image_width(window, cx), Some(px(6.)));
}

#[gpui::test]
fn animated_image_resumes_after_reduced_motion_is_disabled(cx: &mut TestAppContext) {
    let window = open_playback_window(cx);
    cx.update(|cx| cx.set_reduce_motion(true));
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(350));
    cx.run_until_parked();
    assert_eq!(painted_image_width(window, cx), Some(px(10.)));

    cx.update(|cx| cx.set_reduce_motion(false));
    cx.run_until_parked();
    cx.executor().advance_clock(Duration::from_millis(110));
    cx.run_until_parked();
    assert_eq!(painted_image_width(window, cx), Some(px(20.)));
}
