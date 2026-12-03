use super::*;
use crate::test_support::capture_raster;
use gpui_kit::{
    Context, Image, ImageFormat, IntoElement, ParentElement, Render, Styled, TestAppContext,
    VisualTestContext, Window, div, img, px,
};
use nocterm_connections_model::observation::FlagBytes;
use std::sync::Arc;
#[test]
fn ready_image_projection_reuses_its_single_shared_allocation() {
    let cache = FactsPresentation::default();
    let code = CountryCode::new("de").unwrap();
    let ready = FlagState::Ready(FlagBytes::new(b"<svg/>".to_vec()).unwrap());
    let first = cache.flag(code, Some(ready.clone())).unwrap();
    let repeated = cache.flag(code, Some(ready)).unwrap();
    assert!(same_source(&first, &repeated));
}
#[test]
fn embedded_fallback_waits_until_raw_negative_result() {
    let cache = FactsPresentation::default();
    let code = CountryCode::new("de").unwrap();
    assert!(cache.flag(code, Some(FlagState::Requested)).is_none());
    assert!(cache.flag(code, Some(FlagState::Loading)).is_none());
    assert!(cache.flag(code, Some(FlagState::Unavailable)).is_some());
    assert!(
        cache
            .flag(
                CountryCode::new("xx").unwrap(),
                Some(FlagState::Unavailable)
            )
            .is_none()
    );
}

#[test]
fn ready_source_changes_and_retries_replace_the_presented_flag() {
    let cache = FactsPresentation::default();
    let code = CountryCode::new("de").unwrap();
    let ready = || FlagState::Ready(FlagBytes::new(b"<svg/>".to_vec()).unwrap());
    let old = cache.flag(code, Some(ready())).unwrap();
    let changed = cache.flag(code, Some(ready())).unwrap();
    assert!(
        !same_source(&old, &changed),
        "replacement raw source refreshes presentation"
    );
    assert!(cache.flag(code, Some(FlagState::Loading)).is_none());
    let fallback = cache.flag(code, Some(FlagState::Unavailable)).unwrap();
    assert!(!same_source(&changed, &fallback));
    let current = cache.flag(code, Some(ready())).unwrap();
    assert!(!same_source(&fallback, &current));
}

#[test]
fn projected_flags_evict_old_countries_at_the_byte_budget() {
    let cache = FactsPresentation::default();
    let first_code = CountryCode::new("aa").unwrap();
    let raw = FlagBytes::new(vec![b' '; 256 * 1024]).unwrap();
    let first = cache
        .flag(first_code, Some(FlagState::Ready(raw.clone())))
        .unwrap();
    for second in b'b'..=b'j' {
        let code = CountryCode::new(&format!("a{}", char::from(second))).unwrap();
        cache.flag(code, Some(FlagState::Ready(raw.clone())));
    }
    let revisited = cache.flag(first_code, Some(FlagState::Ready(raw))).unwrap();
    assert!(!same_source(&first, &revisited));
}

#[test]
fn projected_icons_share_canonical_color_and_evict_old_choices() {
    let cache = FactsPresentation::default();
    let os = crate::os::find("ubuntu").unwrap();
    let first = cache.icon_for(os, Some("#abc")).unwrap();
    assert!(same_source(
        &first,
        &cache.icon_for(os, Some("#AABBCC")).unwrap()
    ));
    for color in 0..256 {
        cache.icon_for(os, Some(&format!("#{color:06x}")));
    }
    assert!(!same_source(
        &first,
        &cache.icon_for(os, Some("#abc")).unwrap()
    ));
    let default = cache.icon_for(os, Some("invalid")).unwrap();
    assert!(same_source(&default, &cache.icon_for(os, None).unwrap()));
}

fn same_source(first: &ImageSource, second: &ImageSource) -> bool {
    let (ImageSource::Custom(first), ImageSource::Custom(second)) = (first, second) else {
        panic!("expected a generated image");
    };
    Arc::ptr_eq(first, second)
}

struct ImageView(Option<ImageSource>);

impl Render for ImageView {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().children(
            self.0
                .iter()
                .cloned()
                .map(|source| img(source).size(px(24.))),
        )
    }
}

#[gpui_kit::test]
fn flag_thumbnails_bound_both_dimensions_and_release_previous_rasters(cx: &mut TestAppContext) {
    const COLOR: [u8; 4] = [0xcc, 0x66, 0x33, 0xff];
    let flag = |width: u32, height: u32| {
        format!(r##"<svg xmlns="http://www.w3.org/2000/svg" width="{width}" height="{height}" viewBox="0 0 2 2" preserveAspectRatio="none"><path fill="#3366cc" d="M0 0h2v2H0z"/></svg>"##).into_bytes()
    };
    let cache = FactsPresentation::default();
    let code = CountryCode::new("de").unwrap();
    let (view, window) = cx.add_window_view(|_, _| ImageView(None));

    for ((width, height), (expected_width, expected_height)) in [
        ((512, 320), (128_u32, 80_u32)),
        ((320, 512), (80, 128)),
        ((1, 512), (1, 128)),
        ((24, 16), (48, 32)),
    ] {
        let bytes = flag(width, height);
        let state = FlagState::Ready(FlagBytes::new(bytes).unwrap());
        let source = cache.flag(code, Some(state)).unwrap();
        let (observed, decoded) = capture_raster(&source);
        window.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.0 = Some(observed);
                cx.notify();
            });
            window.draw(cx).clear(cx);
        });
        window.run_until_parked();
        let raster = window.update(|window, cx| {
            window.draw(cx).clear(cx);
            let image = decoded.take().expect("expected decoded flag");
            assert!(window.has_image_atlas_entry(&image));
            image
        });
        assert_eq!(
            raster.size(0),
            gpui_kit::size(expected_width.into(), expected_height.into())
        );
        let (pixels, remainder) = raster.as_bytes(0).unwrap().as_chunks::<4>();
        assert!(remainder.is_empty());
        assert!(pixels.iter().all(|pixel| *pixel == COLOR));

        assert!(cache.flag(code, Some(FlagState::Loading)).is_none());
        drop(source);
        window.update(|window, cx| {
            view.update(cx, |view, cx| {
                view.0 = None;
                cx.notify();
            });
            window.draw(cx).clear(cx);
        });
        assert!(window.update(|window, _| !window.has_image_atlas_entry(&raster)));
        let released = Arc::downgrade(&raster);
        drop(raster);
        assert!(released.upgrade().is_none());
    }
}

#[gpui_kit::test]
fn rendered_icon_releases_raster_and_both_atlas_entries_after_its_last_source(
    cx: &mut TestAppContext,
) {
    let cache = FactsPresentation::default();
    let os = crate::os::find("ubuntu").unwrap();
    let source = cache.icon_for(os, Some("#abc")).unwrap();
    let (observed, decoded) = capture_raster(&source);
    let (first_view, first) = cx.add_window_view(|_, _| ImageView(Some(observed.clone())));
    let first = first.update(|window, _| window.window_handle());
    let (second_view, second) = cx.add_window_view(|_, _| ImageView(Some(observed)));
    let second = second.update(|window, _| window.window_handle());
    let mut windows = [first, second].map(|handle| VisualTestContext::from_window(handle, cx));
    let draw = |cx: &mut VisualTestContext| cx.update(|window, cx| window.draw(cx).clear(cx));
    draw(&mut windows[0]);
    cx.run_until_parked();
    for window in &mut windows {
        draw(window);
    }

    let image = decoded.take().expect("expected a decoded image");
    let expected = cx.update(|cx| {
        Image::from_bytes(ImageFormat::Svg, crate::os::svg(os, "#abc"))
            .to_image_data(cx.svg_renderer())
            .unwrap()
    });
    assert_eq!(image.size(0), expected.size(0));
    assert_eq!(image.as_bytes(0), expected.as_bytes(0));
    assert!(
        windows
            .iter_mut()
            .all(|cx| cx.update(|window, _| window.has_image_atlas_entry(&image)))
    );

    for color in 0..256 {
        cache.icon_for(os, Some(&format!("#{color:06x}")));
    }
    assert!(
        windows
            .iter_mut()
            .all(|cx| cx.update(|window, _| window.has_image_atlas_entry(&image)))
    );
    drop(source);
    for (view, window) in [first_view, second_view].into_iter().zip(&mut windows) {
        window.update(|_, cx| {
            view.update(cx, |view, cx| {
                view.0 = None;
                cx.notify();
            })
        });
        draw(window);
    }
    assert!(
        windows
            .iter_mut()
            .all(|cx| cx.update(|window, _| !window.has_image_atlas_entry(&image)))
    );
    let raster = Arc::downgrade(&image);
    drop(image);
    assert!(raster.upgrade().is_none());
}
