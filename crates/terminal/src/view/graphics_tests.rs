use super::*;
use nocterm_vt::graphics::{DecodeError, DecodedGraphic, GraphicDecoder, GraphicFrame, Source};
use std::sync::atomic::{AtomicUsize, Ordering};

const STILL: &[u8] = b"\x1b_Ga=T,f=24,s=1,v=1,c=3,r=2;AQID\x1b\\";
const ANIMATED: &[u8] = b"\x1b_Ga=T,f=24,s=1,v=1,c=3,r=2;BAUG\x1b\\";
const INVALID: &[u8] = b"\x1b_Ga=T,f=24,s=1,v=1,c=3,r=2;AAAA\x1b\\";

#[derive(Default)]
struct Decoder(AtomicUsize);

impl GraphicDecoder for Decoder {
    fn decode(&self, source: &Source) -> Result<DecodedGraphic, DecodeError> {
        self.0.fetch_add(1, Ordering::SeqCst);
        let frame = |value| GraphicFrame {
            bgra: vec![value, 2, 1, 255],
            delay: Duration::from_millis(100),
        };
        let frames = match source.bytes.as_slice() {
            b"AQID" => vec![frame(3)],
            b"BAUG" => vec![frame(6), frame(7)],
            _ => return Err(DecodeError::Invalid),
        };
        Ok(DecodedGraphic {
            width: 1,
            height: 1,
            frames,
            plays: Some(2),
        })
    }
}

/// First paint starts a visible decode. Drain its result, then paint pixels.
fn draw(cx: &mut TestAppContext, handle: AnyWindowHandle) {
    for _ in 0..2 {
        cx.update_window(handle, |_, window, cx| window.render_frame(cx))
            .unwrap();
        cx.run_until_parked();
    }
}

#[gpui_kit::test]
fn graphics_share_the_grid_and_release_their_atlas_entry_on_erase(cx: &mut TestAppContext) {
    let decoder = Arc::new(Decoder::default());
    let (handle, view, transport) = fixture_with_options(cx, None, Some(decoder.clone()));
    emit(cx, &transport, 0, Event::Output(STILL.to_vec()));
    draw(cx, handle);
    let image = cx
        .update_window(handle, |_, window, cx| {
            let view = view.read(cx);
            assert!(view.focus_handle(cx).is_focused(window));
            let grid = view.painted_geometry().unwrap();
            let painted = view.painted_graphics();
            assert_eq!(painted.len(), 1);
            let first = &painted[0];
            assert_eq!(first.bounds.origin, grid.origin);
            assert!(f32::from(first.clip.size.width - grid.cell_width * 3.).abs() < 0.01);
            assert_eq!(first.clip.size.height, grid.line_height * 2.);
            assert_eq!(first.image.as_bytes(first.index), Some(&[3, 2, 1, 255][..]));
            assert!(window.has_image_atlas_entry(&first.image));
            first.image.clone()
        })
        .unwrap();
    emit(cx, &transport, 0, Event::Output(b"\x1b[1S".to_vec()));
    draw(cx, handle);
    view.read_with(cx, |view, _| {
        let grid = view.painted_geometry().unwrap();
        let painted = view.painted_graphics();
        assert_eq!(painted[0].bounds.origin.y, grid.origin.y - grid.line_height);
        assert_eq!(painted[0].bounds.size.height, grid.line_height * 2.);
        assert_eq!(painted[0].clip.origin, grid.origin);
        assert_eq!(painted[0].clip.size.height, grid.line_height);
        assert!(Arc::ptr_eq(&painted[0].image, &image));
    });
    assert_eq!(decoder.0.load(Ordering::SeqCst), 1);
    emit(cx, &transport, 0, Event::Output(b"\x1b[2J\x1b[H".to_vec()));
    draw(cx, handle);
    cx.update_window(handle, |_, window, cx| {
        assert!(view.read(cx).painted_graphics().is_empty());
        assert!(!window.has_image_atlas_entry(&image));
    })
    .unwrap();
}

#[gpui_kit::test]
fn animation_obeys_frame_deadlines_and_play_count_without_decoding_again(cx: &mut TestAppContext) {
    let decoder = Arc::new(Decoder::default());
    let (handle, view, transport) = fixture_with_options(cx, None, Some(decoder.clone()));
    emit(cx, &transport, 0, Event::Output(ANIMATED.to_vec()));
    draw(cx, handle);
    let image = view.read_with(cx, |view, _| {
        let painted = view.painted_graphics();
        assert_eq!(painted[0].index, 0);
        painted[0].image.clone()
    });
    let changes = Rc::new(Cell::new(0));
    let _observe = cx.update(|cx| {
        let changes = changes.clone();
        cx.observe(&view, move |_, _| changes.set(changes.get() + 1))
    });
    for expected in [1, 0, 1] {
        let before = changes.get();
        cx.executor().advance_clock(Duration::from_millis(100));
        cx.run_until_parked();
        assert!(
            changes.get() > before,
            "the next frame should wake the grid"
        );
        draw(cx, handle);
        view.read_with(cx, |view, _| {
            let painted = view.painted_graphics();
            assert_eq!(painted[0].index, expected);
            assert!(Arc::ptr_eq(&painted[0].image, &image));
        });
    }
    let before = changes.get();
    cx.executor().advance_clock(Duration::from_millis(150));
    cx.run_until_parked();
    assert_eq!(changes.get(), before, "the last frame should stay still");
    draw(cx, handle);
    cx.update_window(handle, |_, window, cx| {
        assert_eq!(view.read(cx).painted_graphics()[0].index, 1);
        assert!(window.has_image_atlas_entry(&image));
    })
    .unwrap();
    assert_eq!(decoder.0.load(Ordering::SeqCst), 1);
}

#[gpui_kit::test]
fn invalid_pixels_are_not_retried_on_cursor_or_text_paints(cx: &mut TestAppContext) {
    let decoder = Arc::new(Decoder::default());
    let (handle, view, transport) = fixture_with_options(cx, None, Some(decoder.clone()));
    emit(cx, &transport, 0, Event::Output(INVALID.to_vec()));
    draw(cx, handle);
    emit(cx, &transport, 0, Event::Output(b"\r\ntext".to_vec()));
    draw(cx, handle);
    view.read_with(cx, |view, _| {
        assert!(view.painted_graphics().is_empty());
        assert!(view.painted_frame().cells.iter().any(|cell| cell.ch == 'x'));
    });
    assert_eq!(decoder.0.load(Ordering::SeqCst), 1);
}

#[gpui_kit::test]
fn hidden_terminal_stops_animation_and_skips_new_decodes(cx: &mut TestAppContext) {
    struct OtherTab;
    impl Render for OtherTab {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    let decoder = Arc::new(Decoder::default());
    let (handle, view, transport) = fixture_with_options(cx, None, Some(decoder.clone()));
    emit(cx, &transport, 0, Event::Output(ANIMATED.to_vec()));
    draw(cx, handle);
    cx.executor().advance_clock(Duration::from_millis(100));
    draw(cx, handle);
    let image = cx
        .update_window(handle, |_, window, cx| {
            let image = view.read(cx).painted_graphics()[0].image.clone();
            assert!(window.has_image_atlas_entry(&image));
            window.replace_root(cx, |_, _| OtherTab);
            image
        })
        .unwrap();
    draw(cx, handle);
    cx.update_window(handle, |_, window, _| {
        assert!(!window.has_image_atlas_entry(&image));
    })
    .unwrap();
    let changes = Rc::new(Cell::new(0));
    let _observe = cx.update(|cx| {
        let changes = changes.clone();
        cx.observe(&view, move |_, _| changes.set(changes.get() + 1))
    });
    emit(cx, &transport, 0, Event::Output(STILL.to_vec()));
    cx.executor().advance_clock(Duration::from_millis(200));
    cx.run_until_parked();
    assert_eq!(changes.get(), 0);
    assert_eq!(decoder.0.load(Ordering::SeqCst), 1);
}
