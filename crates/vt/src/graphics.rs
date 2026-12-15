//! Inline terminal graphics. VT retains encoded sources and grid anchors only.
//! The client decodes visible sources through the injected native port.
mod decode;
mod layout;
mod protocol;
mod sixel_size;
mod store;

pub use decode::*;
use std::sync::Arc;
pub(crate) use store::Graphics;

pub const MAX_SOURCE_BYTES: usize = 24 * 1024 * 1024;
pub const MAX_DIMENSION: u32 = 4096;
pub const MAX_PIXELS: usize = 4 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    File,
    Rgb {
        width: u32,
        height: u32,
        alpha: bool,
    },
    Sixel {
        transparent: bool,
    },
}

/// Direct data only. File and raw pixels carry base64, SIXEL carries the raster stream.
#[derive(PartialEq, Eq)]
pub struct Source {
    pub format: Format,
    pub zlib: bool,
    pub bytes: Vec<u8>,
}
impl std::fmt::Debug for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Source")
            .field("format", &self.format)
            .field("zlib", &self.zlib)
            .field("length", &self.bytes.len())
            .finish()
    }
}

/// A contiguous slice of a placement, clipped to surviving rows of the viewport.
/// The full rectangle may start above the visible grid.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placement {
    pub id: u64,
    pub source: Arc<Source>,
    pub col: u16,
    pub row: i32,
    pub cols: u16,
    pub rows: u16,
    pub first_row: u16,
    pub visible_rows: u16,
    pub stretch: bool,
}

/// Keep amortized growth without rounding a valid transfer beyond the byte budget.
pub(crate) fn append(output: &mut Vec<u8>, bytes: &[u8]) {
    if output.capacity() > MAX_SOURCE_BYTES / 2 && output.len() + bytes.len() > output.capacity() {
        output.reserve_exact(MAX_SOURCE_BYTES - output.len());
    }
    output.extend_from_slice(bytes);
}
