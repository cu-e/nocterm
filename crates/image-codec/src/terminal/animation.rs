//! GIF metadata admission and full-canvas composition. Both passes use the
//! same GIF parser. Only the second pass expands LZW data and touches pixels.
use super::{backend, pixels, swizzle};
use image::{AnimationDecoder as _, ImageDecoder as _, codecs::gif::GifDecoder};
use nocterm_vt::graphics::{
    DecodeError, DecodedGraphic, GraphicFrame, MAX_FRAME_BYTES, MAX_FRAME_COUNT,
};
use std::{io::Cursor, time::Duration};

struct Animation {
    width: u32,
    height: u32,
    count: usize,
    plays: Option<u32>,
}

fn inspect(bytes: &[u8]) -> Result<Animation, DecodeError> {
    let mut options = gif::DecodeOptions::new();
    options.skip_frame_decoding(true);
    options.check_frame_consistency(true);
    let mut metadata = options.read_info(bytes).map_err(backend)?;
    let (width, height) = (u32::from(metadata.width()), u32::from(metadata.height()));
    let frame_bytes = pixels(width, height)? * 4;
    let limit = MAX_FRAME_COUNT.min(MAX_FRAME_BYTES / frame_bytes);
    let mut count = 0;
    while let Some(frame) = metadata.next_frame_info().map_err(backend)? {
        if frame.width == 0 || frame.height == 0 {
            return Err(DecodeError::Invalid);
        }
        count += 1;
        if count > limit {
            return Err(DecodeError::Limit);
        }
    }
    if count == 0 {
        return Err(DecodeError::Invalid);
    }
    // GIF stores repetitions after the initial play. No extension means
    // zero repetitions, whereas an explicit zero requests an infinite loop.
    let plays = match metadata.repeat() {
        _ if count == 1 => Some(1),
        gif::Repeat::Finite(n) => Some(u32::from(n) + 1),
        gif::Repeat::Infinite => None,
    };
    Ok(Animation {
        width,
        height,
        count,
        plays,
    })
}

pub(super) fn decode(
    bytes: &[u8],
    mut limits: image::Limits,
) -> Result<DecodedGraphic, DecodeError> {
    let Animation {
        width,
        height,
        count,
        plays,
    } = inspect(bytes)?;
    let mut decoder = GifDecoder::new(Cursor::new(bytes)).map_err(backend)?;
    // Composition can require the previous canvas, a partial update and
    // the output canvas at once, independently of the retained frame limit.
    limits.max_alloc = Some(3 * 4 * u64::from(width) * u64::from(height));
    decoder.set_limits(limits).map_err(backend)?;
    let mut frames = Vec::with_capacity(count);
    for frame in decoder.into_frames() {
        let frame = frame.map_err(backend)?;
        if frames.len() == count || frame.buffer().dimensions() != (width, height) {
            return Err(DecodeError::Invalid);
        }
        let delay = if count == 1 {
            Duration::ZERO
        } else {
            // A zero-delay GIF must not schedule an unbounded repaint loop.
            Duration::from(frame.delay()).max(Duration::from_millis(20))
        };
        frames.push(GraphicFrame {
            bgra: swizzle(frame.into_buffer().into_raw()),
            delay,
        });
    }
    if frames.len() != count {
        return Err(DecodeError::Invalid);
    }
    Ok(DecodedGraphic {
        width,
        height,
        frames,
        plays,
    })
}
