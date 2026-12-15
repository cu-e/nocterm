use crate::{NativeImageCodec, tests::encoded};
use base64::{
    Engine as _,
    engine::general_purpose::{STANDARD, STANDARD_NO_PAD},
};
use flate2::{Compression, write::ZlibEncoder};
use gif::{DisposalMethod, Encoder, Frame, Repeat};
use image::ImageFormat;
use nocterm_vt::graphics::{
    DecodeError, DecodedGraphic, Format, GraphicDecoder, MAX_DIMENSION, MAX_FRAME_COUNT, Source,
};
use std::{borrow::Cow, error::Error as _, io::Write as _, time::Duration};

fn decode(format: Format, data: &[u8], zlib: bool) -> Result<DecodedGraphic, DecodeError> {
    NativeImageCodec.decode(&Source {
        format,
        bytes: STANDARD.encode(data).into_bytes(),
        zlib,
    })
}

fn compressed(data: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

fn rgba(width: u32, height: u32) -> Format {
    Format::Rgb {
        width,
        height,
        alpha: true,
    }
}

#[test]
fn terminal_pixels_are_ready_for_upload_with_straight_alpha() {
    let rgb = Format::Rgb {
        width: 2,
        height: 1,
        alpha: false,
    };
    let image = decode(rgb, &[10, 20, 30, 40, 50, 60], false).unwrap();
    assert_eq!(image.frames[0].bgra, [30, 20, 10, 255, 60, 50, 40, 255]);
    let unpadded = Source {
        format: rgba(1, 1),
        bytes: STANDARD_NO_PAD.encode([10, 20, 30, 40]).into_bytes(),
        zlib: false,
    };
    let image = NativeImageCodec.decode(&unpadded).unwrap();
    assert_eq!(image.frames[0].bgra, [30, 20, 10, 40]);
}

#[test]
fn terminal_supports_still_files_and_zlib_wrapped_pixels() {
    for format in [
        ImageFormat::Png,
        ImageFormat::Jpeg,
        ImageFormat::WebP,
        ImageFormat::Gif,
    ] {
        let bytes = encoded(format, 2, 1);
        let image = decode(Format::File, &bytes, false).unwrap();
        assert_eq!((image.width, image.height), (2, 1));
        assert_eq!(image.frames.len(), 1);
        assert_eq!(image.plays, Some(1));
        assert_eq!(image.frames[0].delay, Duration::ZERO);
        assert_eq!(image.frames[0].bgra.len(), 8);
        if format != ImageFormat::Jpeg {
            assert_eq!(image.frames[0].bgra, [71, 53, 31, 255].repeat(2));
        }
    }
    let png = compressed(&encoded(ImageFormat::Png, 1, 1));
    let image = decode(Format::File, &png, true).unwrap();
    assert_eq!(image.frames[0].bgra, [71, 53, 31, 255]);
    let data = compressed(&[1, 2, 3, 4].repeat(256 * 256));
    let image = decode(rgba(256, 256), &data, true).unwrap();
    assert_eq!(image.frames[0].bgra, [3, 2, 1, 4].repeat(256 * 256));
}

#[test]
fn extended_webp_checks_the_embedded_lossy_dimensions_before_decoding() {
    let extended = |picture: &[u8]| {
        let mut bytes = b"RIFF".to_vec();
        bytes.extend_from_slice(&(22 + picture.len() as u32).to_le_bytes());
        bytes.extend_from_slice(b"WEBPVP8X\x0a\0\0\0");
        bytes.extend_from_slice(&[0; 10]); // 1 × 1 logical canvas
        bytes.extend_from_slice(picture);
        bytes
    };
    let valid = encoded(ImageFormat::WebP, 1, 1);
    let image = decode(Format::File, &extended(&valid[12..]), false).unwrap();
    assert_eq!(image.frames[0].bgra, [71, 53, 31, 255]);
    let larger = extended(b"VP8 \x0a\0\0\0\0\0\0\x9d\x01\x2a\x02\0\x01\0");
    assert!(matches!(
        decode(Format::File, &larger, false),
        Err(DecodeError::Invalid)
    ));
}

#[test]
fn malformed_or_oversized_raw_transmissions_do_not_produce_partial_images() {
    assert!(matches!(
        decode(rgba(0, 1), &[1], false),
        Err(DecodeError::Invalid)
    ));
    assert!(matches!(
        decode(rgba(MAX_DIMENSION + 1, 1), &[1], false),
        Err(DecodeError::Limit)
    ));
    assert!(matches!(
        decode(rgba(MAX_DIMENSION, MAX_DIMENSION), &[1], false),
        Err(DecodeError::Limit)
    ));
    assert!(matches!(
        decode(rgba(1, 1), &[1, 2, 3], false),
        Err(DecodeError::Invalid)
    ));
    assert!(matches!(
        decode(rgba(1, 1), &compressed(&[0; 4096]), true),
        Err(DecodeError::Limit)
    ));
    let mut data = compressed(&[1, 2, 3, 4]);
    assert!(decode(rgba(1, 1), &data[..data.len() - 1], true).is_err());
    data.push(0);
    assert!(decode(rgba(1, 1), &data, true).is_err());
    let error = NativeImageCodec
        .decode(&Source {
            format: Format::File,
            bytes: b"!!!".to_vec(),
            zlib: false,
        })
        .unwrap_err();
    assert!(error.source().unwrap().is::<base64::DecodeError>());
}

// Each frame updates just one pixel. The second keeps the red first pixel,
// then disposes its own blue pixel before the third frame is painted.
fn animation(repeat: Option<Repeat>, count: usize) -> Vec<u8> {
    let mut data = Vec::new();
    {
        let mut encoder = Encoder::new(&mut data, 2, 1, &[255, 0, 0, 0, 0, 255]).unwrap();
        if let Some(repeat) = repeat {
            encoder.set_repeat(repeat).unwrap();
        }
        for index in 0..count {
            let frame = Frame {
                width: 1,
                height: 1,
                left: (index % 2) as u16,
                buffer: Cow::Owned(vec![(index % 2) as u8]),
                delay: if index == 0 { 0 } else { 7 },
                dispose: if index == 1 {
                    DisposalMethod::Background
                } else {
                    DisposalMethod::Keep
                },
                ..Frame::default()
            };
            encoder.write_frame(&frame).unwrap();
        }
    }
    data
}

#[test]
fn terminal_gifs_preserve_partial_updates_disposal_delays_and_play_counts() {
    for (repeat, plays) in [
        (None, Some(1)),
        (Some(Repeat::Infinite), None),
        (Some(Repeat::Finite(2)), Some(3)),
    ] {
        let image = decode(Format::File, &animation(repeat, 3), false).unwrap();
        assert_eq!(image.plays, plays);
        assert_eq!(image.frames.len(), 3);
        assert_eq!(image.byte_len(), 24);
        assert_eq!(image.frames[0].delay, Duration::from_millis(20));
        assert_eq!(image.frames[1].delay, Duration::from_millis(70));
        assert_eq!(image.frames[0].bgra, [0, 0, 255, 255, 0, 0, 0, 0]);
        assert_eq!(image.frames[1].bgra, [0, 0, 255, 255, 255, 0, 0, 255]);
        assert_eq!(image.frames[2].bgra, image.frames[0].bgra);
    }
}

#[test]
fn gif_limits_account_for_every_full_canvas_even_for_small_partial_updates() {
    let mut huge = animation(None, 3);
    huge[6..10].copy_from_slice(&[0, 8, 0, 8]); // 2048 × 2048 × 4 bytes × 3
    assert!(matches!(
        decode(Format::File, &huge, false),
        Err(DecodeError::Limit)
    ));
    let many = animation(None, MAX_FRAME_COUNT + 1);
    assert!(matches!(
        decode(Format::File, &many, false),
        Err(DecodeError::Limit)
    ));
    let mut outside = animation(None, 2);
    outside[6] = 1;
    assert!(decode(Format::File, &outside, false).is_err());
}

#[test]
fn a_streamed_inline_gif_reaches_the_native_decoder_with_its_frame_timing() {
    let data = STANDARD.encode(animation(Some(Repeat::Infinite), 3));
    let stream = format!("\x1b]1337;File=inline=1;width=8:{data}\x07");
    let mut emulator =
        nocterm_vt::Emulator::new(Default::default(), Default::default()).with_graphics(true);
    for chunk in stream.as_bytes().chunks(11) {
        emulator.advance(chunk);
    }
    let mut frame = Default::default();
    emulator.snapshot(&mut frame);
    let span = &frame.graphics[0];
    assert_eq!(span.cols, 8);
    let decoded = NativeImageCodec.decode(&span.source).unwrap();
    assert_eq!(decoded.frames.len(), 3);
    assert_eq!(decoded.plays, None);
    assert_eq!(decoded.frames[1].delay, Duration::from_millis(70));
}

#[test]
fn codex_sidebar_png_survives_fragmented_output_and_repositioning() {
    use nocterm_vt::{Emulator, Frame, TermSize};

    let mut term =
        Emulator::new(TermSize::new(80, 24, 8, 16), Default::default()).with_graphics(true);
    let png = STANDARD.encode(encoded(ImageFormat::Png, 64, 32));
    let (head, tail) = png.split_at(48);
    let stream = format!(
        "\x1b[?2026h\x1b[3;51H\x1b_Ga=T,t=d,f=100,c=8,r=2,q=2,i=741,m=1,C=1;{head}\x1b\\\
         \x1b_Gm=0,q=2;{tail}\x1b\\\x1b[?2026l"
    );
    for fragment in stream.as_bytes().chunks(11) {
        assert!(term.advance(fragment).is_empty());
    }
    let mut frame = Frame::default();
    term.snapshot(&mut frame);
    let [image] = frame.graphics.as_slice() else {
        panic!("expected one sidebar image")
    };
    assert_eq!(
        (image.col, image.row, image.cols, image.rows),
        (50, 2, 8, 2)
    );
    let pixels = NativeImageCodec.decode(&image.source).unwrap();
    assert_eq!(pixels.frames[0].bgra, [71, 53, 31, 255].repeat(64 * 32));

    let source = image.source.clone();
    let update = b"\x1b[4;61H\x1b_Ga=d,d=i,i=741,q=2;\x1b\\\x1b_Ga=p,i=741,c=4,r=1,C=1,q=2;\x1b\\";
    assert!(term.advance(update).is_empty());
    term.snapshot(&mut frame);
    let [image] = frame.graphics.as_slice() else {
        panic!("expected only the repositioned image")
    };
    assert_eq!(
        (image.col, image.row, image.cols, image.rows),
        (60, 3, 4, 1)
    );
    assert!(std::sync::Arc::ptr_eq(&source, &image.source));
}
