//! Physical decoder/encoder behavior belongs to the native adapter.
use super::*;
use nocterm_ai::images::{ImageFormat, MAX_IMAGE_BYTES, PromptImage, PromptImageError};
pub(super) fn encoded(format: image::ImageFormat, width: u32, height: u32) -> Vec<u8> {
    let pixel = image::DynamicImage::ImageRgb8(image::RgbImage::from_pixel(
        width,
        height,
        image::Rgb([31, 53, 71]),
    ));
    let mut output = Cursor::new(Vec::new());
    pixel.write_to(&mut output, format).unwrap();
    output.into_inner()
}
#[test]
fn every_supported_format_is_fully_decoded_and_preserves_prompt_payload() {
    for (format, expected) in [
        (image::ImageFormat::Png, ImageFormat::Png),
        (image::ImageFormat::Jpeg, ImageFormat::Jpeg),
        (image::ImageFormat::Gif, ImageFormat::Gif),
        (image::ImageFormat::WebP, ImageFormat::WebP),
    ] {
        let bytes = encoded(format, 2, 2);
        let image = PromptImage::validate(bytes.clone(), &NativeImageCodec).unwrap();
        assert_eq!(image.bytes(), bytes);
        assert_eq!(image.mime_type(), expected.mime());
        assert_eq!(image.dimensions(), (2, 2));
        let bounds = PreviewBounds::new(24, 24).unwrap();
        let (prepared, decoded) =
            PromptImage::validate_for_preview(bytes.clone(), &NativeImageCodec).unwrap();
        assert_eq!(prepared.bytes(), bytes);
        assert_eq!(prepared.encoded_data(), image.encoded_data());
        let reused = decoded.unwrap().thumbnail(bounds).unwrap();
        let separate = NativeImageCodec
            .thumbnail(image.shared_bytes(), bounds)
            .unwrap();
        assert_eq!(reused.bytes(), separate.bytes());
        let expected = image::load_from_memory(separate.bytes())
            .unwrap()
            .into_rgba8();
        let (_, decoded) = NativeImageCodec
            .inspect_for_preview(image.shared_bytes())
            .unwrap();
        let PreviewImage::Pixels(reused) = decoded.unwrap().render_preview(bounds).unwrap() else {
            panic!("the native inspection source returns pixels for display");
        };
        let PreviewImage::Pixels(direct) = NativeImageCodec
            .render_preview(image.shared_bytes(), bounds)
            .unwrap()
        else {
            panic!("the native decoder returns pixels for display");
        };
        assert_eq!(reused.dimensions(), expected.dimensions());
        assert_eq!(direct.dimensions(), expected.dimensions());
        assert_eq!(reused.into_rgba(), *expected.as_raw());
        assert_eq!(direct.into_rgba(), expected.into_raw());
    }
}
#[test]
fn corrupt_data_header_bombs_and_source_limits_preserve_typed_refusals() {
    use std::error::Error as _;
    let mut bytes = encoded(image::ImageFormat::Png, 2, 2);
    bytes.truncate(33);
    assert!(matches!(
        PromptImage::validate_for_preview(bytes.clone(), &NativeImageCodec),
        Err(PromptImageError::Decode(
            ImageCodecError::InvalidData { .. }
        ))
    ));
    let error = PromptImage::validate(bytes, &NativeImageCodec).unwrap_err();
    assert!(matches!(error, PromptImageError::Decode(_)));
    assert!(error.source().is_some());
    let PromptImageError::Decode(ImageCodecError::InvalidData { source }) = error else {
        panic!("expected native decoding cause");
    };
    assert!(source.downcast_ref::<image::ImageError>().is_some());
    let mut bytes = encoded(image::ImageFormat::Png, 2, 2);
    bytes[16..20].copy_from_slice(&4097u32.to_be_bytes());
    assert!(matches!(
        PromptImage::validate(bytes, &NativeImageCodec),
        Err(PromptImageError::Decode(ImageCodecError::Dimensions))
    ));
    assert!(matches!(
        PromptImage::validate(vec![0; MAX_IMAGE_BYTES + 1], &NativeImageCodec),
        Err(PromptImageError::TooLarge)
    ));
}
#[test]
fn bounded_preview_downsizes_with_aspect_and_preserves_alpha() {
    let mut source = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        800,
        400,
        image::Rgba([12, 34, 56, 77]),
    ))
    .write_to(&mut source, image::ImageFormat::Png)
    .unwrap();
    let bounds = PreviewBounds::new(640, 640).unwrap();
    let source: Arc<[u8]> = source.into_inner().into();
    let preview = NativeImageCodec.thumbnail(source.clone(), bounds).unwrap();
    assert_eq!(preview.dimensions(), (640, 320));
    assert!(preview.bytes().len() <= images::MAX_PREVIEW_BYTES);
    let decoded = image::load_from_memory(preview.bytes()).unwrap().to_rgba8();
    assert_eq!(decoded.get_pixel(100, 100).0[3], 77);
    let PreviewImage::Pixels(raw) = NativeImageCodec.render_preview(source, bounds).unwrap() else {
        panic!("the native decoder returns pixels for display");
    };
    assert_eq!(raw.dimensions(), (640, 320));
    assert_eq!(raw.into_rgba(), decoded.into_raw());
}

#[test]
#[ignore = "manual release benchmark"]
fn measure_native_image_validation_and_preview() {
    use std::time::Instant;

    let codec = NativeImageCodec;
    let bounds = PreviewBounds::new(640, 640).unwrap();
    for (width, height, preview_size) in [
        (320, 180, (640, 360)),
        (1920, 1080, (640, 360)),
        (3840, 2160, (640, 360)),
        (4096, 4096, (640, 640)),
    ] {
        let source = image::RgbaImage::from_fn(width, height, |x, y| {
            image::Rgba([(x % 256) as u8, (y % 256) as u8, 71, 77])
        });
        let mut encoded = Cursor::new(Vec::new());
        source
            .write_to(&mut encoded, image::ImageFormat::Png)
            .unwrap();
        drop(source);
        let encoded = encoded.into_inner();
        let preview_source: Arc<[u8]> = encoded.clone().into();
        let mut validation_times = Vec::with_capacity(9);
        let mut preview_times = Vec::with_capacity(9);
        let mut reused_times = Vec::with_capacity(9);
        let mut render_times = Vec::with_capacity(9);
        for _ in 0..9 {
            let input = encoded.clone();
            let start = Instant::now();
            let checked = PromptImage::validate(input, &codec).unwrap();
            validation_times.push(start.elapsed());
            assert_eq!(checked.dimensions(), (width, height));
            assert_eq!(checked.bytes(), encoded);
            drop(checked);

            let input = Arc::clone(&preview_source);
            let start = Instant::now();
            let preview = codec.thumbnail(input, bounds).unwrap();
            preview_times.push(start.elapsed());
            assert_eq!(preview.dimensions(), preview_size);
            let decoded = image::load_from_memory(preview.bytes())
                .unwrap()
                .into_rgba8();
            assert_eq!(decoded.get_pixel(100, 100).0[3], 77);

            let input = Arc::clone(&preview_source);
            let start = Instant::now();
            let PreviewImage::Pixels(display) = codec.render_preview(input, bounds).unwrap() else {
                panic!("the native decoder returns pixels for display");
            };
            render_times.push(start.elapsed());
            assert_eq!(display.dimensions(), preview.dimensions());
            assert_eq!(display.into_rgba(), decoded.into_raw());

            let input = encoded.clone();
            let start = Instant::now();
            let (original, decoded) = PromptImage::validate_for_preview(input, &codec).unwrap();
            let prepared = match decoded {
                Some(decoded) => decoded.thumbnail(bounds),
                None => codec.thumbnail(original.shared_bytes(), bounds),
            }
            .unwrap();
            reused_times.push(start.elapsed());
            assert_eq!(original.bytes(), encoded);
            assert_eq!(prepared.bytes(), preview.bytes());
        }
        validation_times.sort_unstable();
        preview_times.sort_unstable();
        reused_times.sort_unstable();
        render_times.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{width}x{height} RGBA PNG ({} bytes), validation {:?}, PNG preview {:?}, inspection and PNG preview {:?}, pixel preview {:?}",
            encoded.len(),
            validation_times[4],
            preview_times[4],
            reused_times[4],
            render_times[4],
        )
        .unwrap();
    }
}

#[test]
fn png_sink_refuses_the_first_byte_over_its_limit() {
    let mut sink = PreviewSink::default();
    sink.write_all(&vec![0; images::MAX_PREVIEW_BYTES]).unwrap();
    assert_eq!(
        sink.write_all(&[0]).unwrap_err().kind(),
        std::io::ErrorKind::FileTooLarge
    );
}
#[test]
fn png_validation_rejects_a_bad_checksum_after_the_final_pixel_rows() {
    let mut bytes = encoded(image::ImageFormat::Png, 1536, 1024);
    let mut chunk = 8;
    let mut last_data_crc = None;
    while chunk < bytes.len() {
        let length = u32::from_be_bytes(bytes[chunk..chunk + 4].try_into().unwrap()) as usize;
        let crc = chunk + 8 + length;
        if &bytes[chunk + 4..chunk + 8] == b"IDAT" {
            last_data_crc = Some(crc);
        }
        chunk = crc + 4;
    }
    bytes[last_data_crc.unwrap()] ^= 1;
    let bytes: Arc<[u8]> = bytes.into();
    assert!(matches!(
        NativeImageCodec.inspect(Arc::clone(&bytes)),
        Err(ImageCodecError::InvalidData { .. })
    ));
    assert!(matches!(
        NativeImageCodec.inspect_for_preview(Arc::clone(&bytes)),
        Err(ImageCodecError::InvalidData { .. })
    ));
    let bounds = PreviewBounds::new(640, 640).unwrap();
    assert!(matches!(
        NativeImageCodec.thumbnail(Arc::clone(&bytes), bounds),
        Err(ImageCodecError::InvalidData { .. })
    ));
    assert!(matches!(
        NativeImageCodec.render_preview(bytes, bounds),
        Err(ImageCodecError::InvalidData { .. })
    ));
}

#[test]
fn png_preview_pixels_match_reference_across_fractional_and_asymmetric_bounds() {
    let pattern = |x: u32, y: u32| {
        [
            (x ^ (y * 17)) as u8,
            (x * 3 + y * 11) as u8,
            (x * y) as u8,
            ((x + y) * 29) as u8,
        ]
    };
    for (width, height) in [(253, 839), (839, 253), (1024, 1)] {
        let rgba = image::RgbaImage::from_fn(width, height, |x, y| image::Rgba(pattern(x, y)));
        for raster in [
            image::DynamicImage::from(rgba.clone()).into_rgb8().into(),
            rgba.into(),
        ] {
            let mut output = Cursor::new(Vec::new());
            image::DynamicImage::write_to(&raster, &mut output, image::ImageFormat::Png).unwrap();
            let source: Arc<[u8]> = output.into_inner().into();
            for (bound_width, bound_height) in [(1, 1), (255, 511), (640, 640), (608, 107)] {
                let bounds = PreviewBounds::new(bound_width, bound_height).unwrap();
                let expected = raster.thumbnail(bound_width, bound_height).into_rgba8();
                let native = NativeImageCodec
                    .render_preview(Arc::clone(&source), bounds)
                    .unwrap();
                let PreviewImage::Pixels(native) = native else {
                    panic!("expected display pixels");
                };
                assert_eq!(native.dimensions(), expected.dimensions());
                assert_eq!(&native.into_rgba(), expected.as_raw());
                let encoded = NativeImageCodec
                    .thumbnail(Arc::clone(&source), bounds)
                    .unwrap();
                let round_trip = image::load_from_memory(encoded.bytes())
                    .unwrap()
                    .into_rgba8();
                assert_eq!(round_trip, expected);
            }
        }
    }
}

#[test]
fn large_rgb_pngs_validate_for_attachment_without_retaining_a_full_frame() {
    let codec = NativeImageCodec;
    for (width, height) in [(1920, 800), (800, 1920)] {
        let bytes = encoded(image::ImageFormat::Png, width, height);
        let image = image::load_from_memory(&bytes).unwrap();
        let source: Arc<[u8]> = bytes.into();
        let (original, retained) = codec.inspect_for_preview(Arc::clone(&source)).unwrap();
        assert!(Arc::ptr_eq(original.bytes(), &source));
        assert_eq!(
            (original.facts().width(), original.facts().height()),
            (width, height)
        );
        assert!(retained.is_none());

        let bounds = PreviewBounds::new(503, 417).unwrap();
        let expected = image
            .thumbnail(bounds.width(), bounds.height())
            .into_rgba8();
        let PreviewImage::Pixels(pixels) = codec.render_preview(source, bounds).unwrap() else {
            panic!("expected display pixels");
        };
        assert_eq!(pixels.dimensions(), expected.dimensions());
        assert_eq!(&pixels.into_rgba(), expected.as_raw());
    }
}

#[test]
fn large_rgba_png_inspection_keeps_the_original_and_matches_preview_inspection() {
    let mut output = Cursor::new(Vec::new());
    image::DynamicImage::ImageRgba8(image::RgbaImage::from_pixel(
        257,
        511,
        image::Rgba([41, 79, 111, 53]),
    ))
    .write_to(&mut output, image::ImageFormat::Png)
    .unwrap();
    let source: Arc<[u8]> = output.into_inner().into();
    let inspected = NativeImageCodec.inspect(Arc::clone(&source)).unwrap();
    let (preview_inspected, decoded) = NativeImageCodec
        .inspect_for_preview(Arc::clone(&source))
        .unwrap();
    assert!(decoded.is_some());
    assert_eq!(inspected.facts(), preview_inspected.facts());
    assert_eq!(
        (inspected.facts().width(), inspected.facts().height()),
        (257, 511)
    );
    assert!(Arc::ptr_eq(inspected.bytes(), &source));
    assert!(Arc::ptr_eq(preview_inspected.bytes(), &source));
}

#[test]
fn header_dimension_corruption_never_becomes_trusted_evidence() {
    let mut bytes = encoded(image::ImageFormat::Png, 2, 2);
    bytes[16..20].copy_from_slice(&3u32.to_be_bytes());
    assert!(NativeImageCodec.inspect(bytes.into()).is_err());
}
#[test]
fn a_valid_16_bit_png_cannot_allocate_over_the_decoder_budget() {
    let bytes = include_bytes!("fixtures/memory-limit.png");
    assert!(images::preflight(bytes).is_ok());
    let error = NativeImageCodec
        .inspect(Arc::from(bytes.as_slice()))
        .unwrap_err();
    let ImageCodecError::AllocationLimit { source } = error else {
        panic!("expected allocation refusal");
    };
    assert!(source.downcast_ref::<image::ImageError>().is_some());
}
#[test]
fn prompt_image_failures_expose_native_decoding_causes_through_the_public_error_chain() {
    use std::error::Error;
    let mut corrupt = encoded(image::ImageFormat::Png, 2, 2);
    corrupt.truncate(33);
    let allocation = include_bytes!("fixtures/memory-limit.png").to_vec();
    for bytes in [corrupt, allocation] {
        let error = PromptImage::validate(bytes, &NativeImageCodec).unwrap_err();
        let mut source: Option<&(dyn Error + 'static)> = Some(&error);
        let mut found = false;
        while let Some(cause) = source {
            found |= cause.downcast_ref::<image::ImageError>().is_some();
            source = cause.source();
        }
        assert!(
            found,
            "public error chain must expose native ImageError: {error}"
        );
    }
}
