//! Request methods reject old delivery even when a new chat reuses its key.
use super::*;
use base64::Engine as _;
use gpui_kit::TestAppContext;
use nocterm_ai::testing::ScriptedImageCodec;
fn pipeline() -> ImagePipeline {
    let codec = Arc::new(ScriptedImageCodec::default());
    ImagePipeline::new(ImageDeps::new(codec.clone(), codec))
}
fn original_source(byte: u8, length: usize) -> PreviewSource {
    let bytes: Arc<[u8]> = vec![byte; length].into();
    let data = base64::engine::general_purpose::STANDARD
        .encode(&bytes)
        .into();
    PreviewSource::Original { data, bytes }
}

fn completed_preview(reusable: &[Weak<PreviewRender>]) -> CompletedPreview {
    let bytes = include_bytes!("../tests/fixtures/prompt.png").to_vec();
    let bounds = nocterm_ai::images::PreviewBounds::new(640, 640).unwrap();
    let preview = nocterm_ai::images::EncodedPreview::new(bytes.into(), bounds).unwrap();
    CompletedPreview::from_encoded(preview, SvgRenderer::new(Arc::new(())), reusable).unwrap()
}

#[test]
fn direct_render_pixels_preserve_color_alpha_and_shape() {
    let bounds = nocterm_ai::images::PreviewBounds::new(2, 2).unwrap();
    let rgba = vec![12, 34, 56, 77, 112, 121, 97, 0];
    let a =
        CompletedPreview::from_pixels(PreviewPixels::new(2, 1, rgba.clone(), bounds).unwrap(), &[])
            .unwrap();
    assert_eq!(
        a.rendered().size(0),
        gpui_kit::size(2u32.into(), 1u32.into())
    );
    assert_eq!(
        a.rendered().as_bytes(0),
        Some([56, 34, 12, 77, 97, 121, 112, 0].as_slice())
    );
    let reusable = [Arc::downgrade(&a.image)];
    let b =
        CompletedPreview::from_pixels(PreviewPixels::new(1, 2, rgba, bounds).unwrap(), &reusable)
            .unwrap();
    assert_ne!(a.rendered().id, b.rendered().id);
}
#[gpui_kit::test]
fn cleared_generation_cannot_install_old_success_or_failure_over_a_reused_key(
    cx: &mut TestAppContext,
) {
    let mut pipeline = pipeline();
    let source = original_source(7, 1);
    let key = source.key();
    let old = cx.update(|cx| pipeline.request(&source, None, cx)).unwrap();
    cx.update(|cx| pipeline.clear(cx));
    let current = cx.update(|cx| pipeline.request(&source, None, cx)).unwrap();
    let image = completed_preview(&[]);
    assert!(pipeline.complete(old, Some(image.clone())).is_none());
    assert!(pipeline.complete(old, None).is_none());
    assert!(matches!(
        pipeline.state(&key),
        Some(PreviewState::Loading(_))
    ));
    assert!(pipeline.complete(current, Some(image)).is_some());
    assert!(matches!(pipeline.state(&key), Some(PreviewState::Ready(_))));
    assert!(
        cx.update(|cx| pipeline.request(&source, None, cx))
            .is_none()
    );
    assert!(pipeline.complete(current, None).is_none());
}

#[gpui_kit::test]
fn retained_source_prevents_aliasing_and_cloned_image_reuses_its_preview(cx: &mut TestAppContext) {
    let mut pipeline = pipeline();
    let source = PreviewSource::Encoded("old image".to_owned().into());
    let key = source.key();
    let ticket = cx.update(|cx| pipeline.request(&source, None, cx)).unwrap();
    assert!(pipeline.complete(ticket, None).is_some());
    assert!(
        cx.update(|cx| pipeline.request(&source, None, cx))
            .is_none()
    );
    let other = PreviewSource::Encoded("new image".to_owned().into());
    assert_ne!(key, other.key());
    assert!(cx.update(|cx| pipeline.request(&other, None, cx)).is_some());
}
#[gpui_kit::test]
fn preview_admission_bounds_concurrent_decodes_and_reclaims_finished_sources(
    cx: &mut TestAppContext,
) {
    let mut pipeline = pipeline();
    let first = original_source(0, 5 * 1024 * 1024);
    let key = first.key();
    let ticket = cx.update(|cx| pipeline.request(&first, None, cx)).unwrap();
    assert!(pipeline.complete(ticket, None).is_some());
    for value in 1..=MAX_ENTRIES {
        let source = original_source(value as u8, 1);
        if let Some(ticket) = cx.update(|cx| pipeline.request(&source, None, cx)) {
            assert!(pipeline.complete(ticket, None).is_some());
        }
    }
    assert!(pipeline.state(&key).is_none());
    cx.update(|cx| pipeline.clear(cx));
    for value in 0..MAX_LOADING {
        assert!(
            cx.update(|cx| pipeline.request(&original_source(value as u8, 1), None, cx))
                .is_some()
        );
    }
    assert!(
        cx.update(|cx| pipeline.request(&original_source(99, 1), None, cx))
            .is_none()
    );
}

#[gpui_kit::test]
fn small_completed_previews_release_their_decode_reservation(cx: &mut TestAppContext) {
    let mut pipeline = pipeline();
    let mut sources = Vec::new();
    for value in 0..16u8 {
        let source = original_source(value, 1024);
        let ticket = cx.update(|cx| pipeline.request(&source, None, cx)).unwrap();
        let image = completed_preview(&[]);
        assert!(pipeline.complete(ticket, Some(image)).is_some());
        sources.push(source);
    }
    for source in sources {
        assert!(matches!(
            pipeline.state(&source.key()),
            Some(PreviewState::Ready(_))
        ));
    }
}

#[gpui_kit::test]
fn four_composer_previews_settle_beside_four_visible_transcript_previews(cx: &mut TestAppContext) {
    let mut pipeline = pipeline();
    let bounds = nocterm_ai::images::PreviewBounds::new(640, 640).unwrap();
    let mut sources = Vec::new();
    for color in 0..8u8 {
        let source = original_source(color, 5 * 1024 * 1024);
        let row = (color < 4).then_some(0);
        let ticket = cx.update(|cx| pipeline.request(&source, row, cx)).unwrap();
        let pixels = PreviewPixels::new(640, 640, vec![color; 640 * 640 * 4], bounds).unwrap();
        let preview = CompletedPreview::from_pixels(pixels, &[]).unwrap();
        assert!(pipeline.complete(ticket, Some(preview)).is_some());
        sources.push((source, row));
    }
    for (color, (source, row)) in sources.iter().enumerate() {
        let Some(PreviewState::Ready(preview)) = pipeline.state(&source.key()) else {
            panic!("expected visible preview {color} to remain ready");
        };
        assert_eq!(preview.rendered().as_bytes(0).unwrap()[0], color as u8);
        assert!(cx.update(|cx| pipeline.request(source, *row, cx)).is_none());
    }
}

#[gpui_kit::test]
fn a_decode_waits_for_temporary_space_while_existing_previews_stay_ready(cx: &mut TestAppContext) {
    let mut pipeline = pipeline();
    let bounds = nocterm_ai::images::PreviewBounds::new(640, 640).unwrap();
    let sources: Vec<_> = (0..7)
        .map(|color| original_source(color, 5 * 1024 * 1024))
        .collect();
    for (color, source) in sources[..4].iter().enumerate() {
        let ticket = cx
            .update(|cx| pipeline.request(source, Some(0), cx))
            .unwrap();
        let pixels =
            PreviewPixels::new(640, 640, vec![color as u8; 640 * 640 * 4], bounds).unwrap();
        let preview = CompletedPreview::from_pixels(pixels, &[]).unwrap();
        assert!(pipeline.complete(ticket, Some(preview)).is_some());
    }
    let first = cx
        .update(|cx| pipeline.request(&sources[4], None, cx))
        .unwrap();
    assert!(
        cx.update(|cx| pipeline.request(&sources[5], None, cx))
            .is_some()
    );
    assert!(
        cx.update(|cx| pipeline.request(&sources[6], None, cx))
            .is_none()
    );
    for source in &sources[..4] {
        assert!(matches!(
            pipeline.state(&source.key()),
            Some(PreviewState::Ready(_))
        ));
    }
    let (_, redraw) = pipeline.complete(first, None).unwrap();
    assert!(redraw.footer());
    assert!(
        cx.update(|cx| pipeline.request(&sources[6], None, cx))
            .is_some()
    );
}

#[gpui_kit::test]
fn a_preview_completion_retries_backpressure_and_redraws_every_waiting_surface(
    cx: &mut TestAppContext,
) {
    let mut pipeline = pipeline();
    let mut tickets = Vec::new();
    for value in 0..MAX_LOADING {
        let source = original_source(value as u8, 1);
        tickets.push(
            cx.update(|cx| pipeline.request(&source, Some(value), cx))
                .unwrap(),
        );
    }
    let waiting = original_source(99, 1);
    assert!(
        cx.update(|cx| pipeline.request(&waiting, None, cx))
            .is_none()
    );

    let (rows, first) = pipeline.complete(tickets[0], None).unwrap();
    assert_eq!(rows.into_iter().collect::<Vec<_>>(), [0]);
    assert!(first.transcript() && first.footer());
    let footer_ticket = cx
        .update(|cx| pipeline.request(&waiting, None, cx))
        .unwrap();
    assert!(
        cx.update(|cx| pipeline.request(&waiting, Some(99), cx))
            .is_none()
    );
    let (rows, shared) = pipeline
        .complete(footer_ticket, Some(completed_preview(&[])))
        .unwrap();
    assert_eq!(rows.into_iter().collect::<Vec<_>>(), [99]);
    assert!(shared.transcript() && shared.footer());
    let (_, next) = pipeline.complete(tickets[1], None).unwrap();
    assert!(next.transcript() && !next.footer());
}

#[gpui_kit::test]
fn identical_previews_share_one_atlas_entry_until_last_eviction(cx: &mut TestAppContext) {
    let mut pipeline = pipeline();
    let source = original_source(0, 1);
    let ticket = cx.update(|cx| pipeline.request(&source, None, cx)).unwrap();
    assert!(
        pipeline
            .complete(ticket, Some(completed_preview(&[])))
            .is_some()
    );
    let duplicate = original_source(1, 1);
    let ticket = cx
        .update(|cx| pipeline.request(&duplicate, None, cx))
        .unwrap();
    let png = completed_preview(&[]);
    let mut rgba = png.rendered().as_bytes(0).unwrap().to_vec();
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    let bounds = nocterm_ai::images::PreviewBounds::new(2, 2).unwrap();
    let raw = PreviewPixels::new(2, 2, rgba, bounds).unwrap();
    let reused = CompletedPreview::from_pixels(raw, &pipeline.reusable_previews()).unwrap();
    let image = reused.rendered().clone();
    assert!(pipeline.complete(ticket, Some(reused)).is_some());

    let window = cx.add_empty_window();
    let state = pipeline.state(&source.key());
    let Some(PreviewState::Ready(first)) = state else {
        panic!("preview was not ready");
    };
    assert_eq!(first.rendered().id, image.id);
    window.draw(
        gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.)),
        gpui_kit::size(gpui_kit::px(400.), gpui_kit::px(400.)),
        |_, _| super::super::entries::EntryRenderer::image(state),
    );
    assert_eq!(image.frame_count(), 1);
    assert_eq!(image.size(0), gpui_kit::size(2u32.into(), 2u32.into()));
    assert_eq!(image.as_bytes(0).unwrap().len(), 2 * 2 * 4);
    assert!(window.update(|window, _| window.has_image_atlas_entry(&image)));

    for value in 2..=MAX_ENTRIES {
        let next = original_source(value as u8, 1);
        let ticket = window
            .update(|_, cx| pipeline.request(&next, None, cx))
            .unwrap();
        assert!(pipeline.complete(ticket, None).is_some());
    }
    assert!(window.update(|window, _| window.has_image_atlas_entry(&image)));
    let next = original_source((MAX_ENTRIES + 1) as u8, 1);
    let ticket = window
        .update(|_, cx| pipeline.request(&next, None, cx))
        .unwrap();
    assert!(pipeline.complete(ticket, None).is_some());
    assert!(!window.update(|window, _| window.has_image_atlas_entry(&image)));
}
