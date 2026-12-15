use crate::NativeImageCodec;
use nocterm_vt::graphics::{DecodeError, DecodedGraphic, Format, GraphicDecoder as _, Source};

fn render(body: &[u8], transparent: bool) -> Result<DecodedGraphic, DecodeError> {
    NativeImageCodec.decode(&Source {
        format: Format::Sixel { transparent },
        bytes: body.to_vec(),
        zlib: false,
    })
}

fn pixel(picture: &DecodedGraphic, x: u32, y: u32) -> [u8; 4] {
    let index = 4 * (y * picture.width + x) as usize;
    picture.frames[0].bgra[index..index + 4].try_into().unwrap()
}

#[test]
fn overprinted_color_layers_preserve_other_dots_and_the_partial_last_band() {
    let body = b"\"1;1;5;8#1;2;100;0;0#2;2;0;0;100#1!3@$#2?A-#1!5~";
    let picture = render(body, true).unwrap();
    assert_eq!((picture.width, picture.height), (5, 8));
    assert_eq!(picture.frames.len(), 1);
    let red = [0, 0, 255, 255];
    let blue = [255, 0, 0, 255];
    assert_eq!(pixel(&picture, 1, 0), red);
    assert_eq!(pixel(&picture, 1, 1), blue);
    assert_eq!(pixel(&picture, 2, 0), red);
    assert_eq!(pixel(&picture, 3, 0), [0; 4]);
    assert_eq!(pixel(&picture, 0, 5), [0; 4]);
    assert_eq!(pixel(&picture, 0, 6), red);
    assert_eq!(pixel(&picture, 4, 7), red);
}

#[test]
fn a_plot_without_raster_attributes_grows_by_six_rows_per_band() {
    let picture = render(b"#2!9~-$#7!3?-", false).unwrap();
    assert_eq!((picture.width, picture.height), (9, 12));
    assert_eq!(pixel(&picture, 8, 5), [33, 33, 204, 255]);
    assert_eq!(pixel(&picture, 2, 7), [0, 0, 0, 255]);
}

#[test]
fn dec_hues_start_at_blue_and_distinguish_lightness_from_saturation() {
    let picture = render(
        b"#0;1;0;50;100@#1;1;120;50;100@#2;1;240;50;100@#3;1;0;50;0@",
        true,
    )
    .unwrap();
    assert_eq!(pixel(&picture, 0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(&picture, 1, 0), [0, 0, 255, 255]);
    assert_eq!(pixel(&picture, 2, 0), [0, 255, 0, 255]);
    assert_eq!(pixel(&picture, 3, 0), [128, 128, 128, 255]);
}

#[test]
fn invalid_commands_and_unbounded_runs_fail_without_a_partial_picture() {
    for invalid in [
        b"@!12".as_slice(),
        b"#1;2;2~",
        b"@#2;2;101;0;0~",
        b"#1;2;1;2;3;4~",
    ] {
        assert!(matches!(render(invalid, true), Err(DecodeError::Invalid)));
    }
    for oversized in [
        b"\"1;1;4096;4096@".as_slice(),
        b"!42949672960000~",
        b"!4096~@",
        b"#256~",
        &b"!4096~$".repeat(700),
    ] {
        assert!(matches!(render(oversized, false), Err(DecodeError::Limit)));
    }
}
