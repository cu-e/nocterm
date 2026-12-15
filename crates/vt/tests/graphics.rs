use nocterm_vt::{
    Effect, Emulator, Frame, Scroll, TermSize,
    graphics::{Format, MAX_SOURCE_BYTES},
};
use std::sync::Arc;

fn terminal() -> Emulator {
    Emulator::new(TermSize::new(40, 8, 8, 16), Default::default()).with_graphics(true)
}
fn snapshot(terminal: &Emulator) -> Frame {
    let mut frame = Frame::default();
    terminal.snapshot(&mut frame);
    frame
}
const RAW: &[u8] = b"\x1b_Ga=T,i=2,f=24,s=1,v=1,c=4,r=3;AQID\x1b\\";

#[test]
fn fragmented_transfers_preserve_text_replies_and_order() {
    let mut term = terminal();
    let stream=b"a\x1b]0;title\x07\x1b_Gi=9,s=1,v=1,a=q,t=d,f=24;AAAA\x1b\\\x1b[c\x1b_Ga=T,i=3,q=1,s=2,v=1,m=1,f=24;AQID\x1b\\\x1b_Gm=0;BAUG\x1b\\b";
    let effects: Vec<_> = stream
        .iter()
        .flat_map(|byte| term.advance(&[*byte]))
        .collect();
    assert_eq!(
        effects,
        vec![
            Effect::Title(Some("title".into())),
            Effect::Reply(b"\x1b_Gi=9;OK\x1b\\".to_vec()),
            Effect::Reply(b"\x1b[?62;4c".to_vec())
        ]
    );
    let frame = snapshot(&term);
    assert_eq!(frame.row_text(0), "a b");
    assert_eq!(frame.graphics.len(), 1);
    let source = &frame.graphics[0].source;
    assert_eq!(source.bytes, b"AQIDBAUG");
    assert_eq!(
        source.format,
        Format::Rgb {
            width: 2,
            height: 1,
            alpha: false
        }
    );
}

#[test]
fn image_ids_share_pixels_and_delete_invalidates_paint_even_with_a_stationary_cursor() {
    let mut term = terminal();
    term.advance(RAW);
    term.advance(b"\x1b_Ga=p,i=2,p=7,C=1,c=2,r=2\x1b\\");
    let frame = snapshot(&term);
    assert_eq!(frame.graphics[0].visible_rows, 3);
    assert!(Arc::ptr_eq(
        &frame.graphics[0].source,
        &frame.graphics[1].source
    ));
    let before = term.paint_generation();
    term.advance(b"\x1b_Ga=d,d=i,i=2,p=7\x1b\\");
    assert_ne!(before, term.paint_generation());
    assert_eq!(snapshot(&term).graphics.len(), 1);
    term.advance(b"\x1b_Ga=d,d=I,i=2\x1b\\");
    assert!(snapshot(&term).graphics.is_empty());
    assert_eq!(
        term.advance(b"\x1b_Ga=p,i=2\x1b\\"),
        vec![Effect::Reply(
            b"\x1b_Gi=2;ENOENT:unknown image\x1b\\".to_vec()
        )]
    );
}

#[test]
fn inline_file_and_multipart_reserve_the_same_space_without_exposing_payload_text() {
    let mut term = terminal();
    for stream in [&b"\x1b]1337;File=inline=1;width=5;height=2;preserveAspectRatio=0:R0lGODlhEAAQAA==\x07!"[..],
         b"\x1b]1337;MultipartFile=inline=1;width=5;height=2;preserveAspectRatio=0\x07\x1b]1337;FilePart=R0lGODlh\x07\x1b]1337;FilePart=EAAQAA==\x1b\\\x1b]1337;FileEnd\x07!"]{
        term.reset();
        for chunk in stream.chunks(3){assert!(term.advance(chunk).is_empty());}
        let frame=snapshot(&term);
        let placement=&frame.graphics[0];
        assert_eq!((placement.cols,placement.rows),(5,2));
        assert_eq!(placement.source.bytes,b"R0lGODlhEAAQAA==");
        assert_eq!(frame.row_text(1),"     !");
    }
    term.reset();
    term.advance(b"\x1b]1337;File=inline=1:R0lGODlhEAAQAA==\x1b\\");
    let p = &snapshot(&term).graphics[0];
    assert_eq!((p.cols, p.rows), (2, 1));
}

#[test]
fn anchors_clip_on_scroll_and_follow_the_original_screen() {
    let mut term = terminal();
    term.advance(RAW);
    term.advance(b"\x1b[1S");
    let clipped = snapshot(&term);
    assert_eq!(
        (clipped.graphics[0].row, clipped.graphics[0].visible_rows),
        (-1, 2)
    );
    assert!(term.scroll(Scroll::Top));
    assert_eq!(snapshot(&term).graphics[0].visible_rows, 3);
    term.scroll(Scroll::Bottom);
    term.advance(b"\x1b[?1049h\x1b[H");
    assert!(snapshot(&term).graphics.is_empty());
    term.advance(b"\x1bP0;1q\"1;1;16;6#2!16~\x1b\\");
    let p = &snapshot(&term).graphics[0];
    assert_eq!(p.source.format, Format::Sixel { transparent: true });
    assert_eq!((p.cols, p.rows), (2, 1));
    term.advance(b"\x1b[?1049l");
    assert_eq!(clipped.graphics, snapshot(&term).graphics);
    term.advance(b"\x1b[2J");
    assert!(snapshot(&term).graphics.is_empty());
}

#[test]
fn disabled_and_non_inline_transfers_cannot_open_paths_or_forward_file_contents() {
    let mut headless = Emulator::new(TermSize::default(), Default::default());
    assert!(headless.advance(RAW).is_empty());
    assert!(snapshot(&headless).graphics.is_empty());
    let mut term = terminal();
    let result = term.advance(
        b"\x1b_Ga=T,t=f,f=100,i=8;L2V0Yy9wYXNzd2Q=\x1b\\\x1b]1337;File=inline=0:AAAA\x07done",
    );
    assert_eq!(
        result,
        vec![Effect::Reply(
            b"\x1b_Gi=8;ENOTSUP:unsupported graphics command\x1b\\".to_vec()
        )]
    );
    let frame = snapshot(&term);
    assert!(frame.graphics.is_empty());
    assert_eq!(frame.row_text(0), "done");
}

#[test]
fn oversized_and_aborted_commands_recover_at_the_next_sequence() {
    let mut term = terminal();
    term.advance(b"\x1b]1337;File=inline=1:");
    let chunk = [b'A'; 65536];
    for _ in 0..=MAX_SOURCE_BYTES / chunk.len() {
        term.advance(&chunk);
    }
    term.advance(b"\x07\x1b_Ga=T,f=100;AAAA\x18ok");
    assert!(snapshot(&term).graphics.is_empty());
    term.advance(RAW);
    let frame = snapshot(&term);
    assert_eq!(frame.row_text(0), "ok");
    assert_eq!(frame.graphics[0].col, 2);
}

#[test]
fn old_id_eviction_and_reset_cannot_revive_stale_anchors() {
    let mut term = terminal();
    term.advance(RAW);
    for id in 3..=68 {
        term.advance(format!("\x1b_Ga=t,f=24,s=1,v=1,i={id};AQID\x1b\\").as_bytes());
    }
    assert!(snapshot(&term).graphics.is_empty());
    term.reset();
    term.advance(b"\x1b_Ga=p,i=68\x1b\\");
    assert!(snapshot(&term).graphics.is_empty());
    term.advance(b"\x1b[?2026h\x1b[2;4H");
    term.advance(RAW);
    term.advance(b"\x1b[?2026l");
    let p = &snapshot(&term).graphics[0];
    assert_eq!((p.col, p.row), (3, 1));
}

#[test]
fn terminal_reset_discards_named_sources_and_pending_chunks() {
    let mut term = terminal();
    term.advance(RAW);
    term.advance(b"\x1b_Ga=T,f=100,m=1;AAAA\x1b\\\x1bc\x1b_Gm=0;AAAA\x1b\\\x1b_Ga=p,i=2\x1b\\");
    assert!(snapshot(&term).graphics.is_empty());
}

#[test]
fn adjacent_plots_each_produce_one_draw_span_until_a_row_is_erased() {
    let mut term = terminal();
    term.advance(RAW);
    term.advance(b"\x1b[1;7H\x1b_Ga=p,i=2,c=4,r=3,C=1\x1b\\");
    let frame = snapshot(&term);
    assert_eq!(frame.graphics.len(), 2);
    assert!(frame.graphics.iter().all(|span| span.visible_rows == 3));
    term.advance(b"\x1b[2;7H\x1b[K");
    let frame = snapshot(&term);
    assert_eq!(frame.graphics.len(), 3);
    assert_eq!(frame.graphics[0].visible_rows, 3);
    assert_eq!(frame.graphics[1].visible_rows, 1);
    assert_eq!(frame.graphics[2].first_row, 2);
}
