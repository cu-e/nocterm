//! Native decoding boundary. The terminal schedules one request for a visible
//! source and consumes the complete, presentation-ready result on success.

use super::Source;
use std::{error::Error, time::Duration};

/// Total retained pixel storage of one graphic, including all animation frames.
pub const MAX_FRAME_BYTES: usize = 32 * 1024 * 1024;
pub const MAX_FRAME_COUNT: usize = 256;

#[derive(Debug, thiserror::Error)]
pub enum DecodeError {
    #[error("Invalid terminal graphic")]
    Invalid,
    #[error("Terminal graphic exceeds decoding limits")]
    Limit,
    #[error("Unsupported terminal graphic")]
    Unsupported,
    #[error("Could not decode terminal graphic")]
    Backend(#[source] Box<dyn Error + Send + Sync>),
}

/// A full canvas with all animation composition and disposal already applied.
pub struct GraphicFrame {
    /// Tightly packed BGRA8 pixels, top to bottom, with straight alpha.
    pub bgra: Vec<u8>,
    /// Zero for a still. Animated frames have a positive display interval.
    pub delay: Duration,
}

impl std::fmt::Debug for GraphicFrame {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GraphicFrame")
            .field("bytes", &self.bgra.len())
            .field("delay", &self.delay)
            .finish()
    }
}

#[derive(Debug)]
pub struct DecodedGraphic {
    pub width: u32,
    pub height: u32,
    /// At least one frame. All frames share the same dimensions.
    pub frames: Vec<GraphicFrame>,
    /// Total number of plays including the first, or unlimited when absent.
    pub plays: Option<u32>,
}

impl DecodedGraphic {
    /// Charge the retained allocations, including any spare pixel capacity.
    pub fn byte_len(&self) -> usize {
        self.frames.iter().map(|frame| frame.bgra.capacity()).sum()
    }
}

/// Decodes only the supplied bytes. No file names or session authority cross
/// this boundary. Callers must schedule this work away from the render thread.
pub trait GraphicDecoder: Send + Sync {
    fn decode(&self, source: &Source) -> Result<DecodedGraphic, DecodeError>;
}
