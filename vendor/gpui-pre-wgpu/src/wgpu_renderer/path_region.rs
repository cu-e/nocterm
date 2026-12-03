// Nocterm modifications, licensed under the upstream Apache-2.0 license.
use super::{DevicePixels, Path, ScaledPixels, Size};

/// A pixel-aligned region of the frame and the backing attachment extent.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct PathRegion {
    pub(super) origin: [i32; 2],
    pub(super) extent: Size<DevicePixels>,
}

impl PathRegion {
    const ALIGNMENT: i32 = 64;

    pub(super) fn covering(paths: &[Path<ScaledPixels>], frame: Size<DevicePixels>) -> Self {
        let width = frame.width.0;
        let height = frame.height.0;
        let mut left = width as f32;
        let mut top = height as f32;
        let mut right = 0.0_f32;
        let mut bottom = 0.0_f32;
        for path in paths {
            let bounds = path.clipped_bounds();
            let x0 = bounds.left().0;
            let y0 = bounds.top().0;
            let x1 = bounds.right().0;
            let y1 = bounds.bottom().0;
            if ![x0, y0, x1, y1].iter().all(|edge| edge.is_finite()) {
                return Self {
                    origin: [0, 0],
                    extent: frame,
                };
            }
            if x1 < 0.0 || y1 < 0.0 || x0 > width as f32 || y0 > height as f32 {
                continue;
            }
            left = left.min(x0);
            top = top.min(y0);
            right = right.max(x1);
            bottom = bottom.max(y1);
        }

        let axis = |start: f32, end: f32, length: i32| {
            // Leave transparent texels for linear filtering along each
            // interior edge. The viewport already clips the outer edges.
            let start = (start.floor() as i32)
                .saturating_sub(1)
                .clamp(0, length - 1);
            let end = (end.ceil() as i32)
                .saturating_add(1)
                .clamp(start + 1, length);
            let span = end - start;
            let aligned = (span + Self::ALIGNMENT - 1) / Self::ALIGNMENT * Self::ALIGNMENT;
            (start, aligned.min(length))
        };
        let (x, width) = axis(left, right, width);
        let (y, height) = axis(top, bottom, height);
        let extent = Size {
            width: DevicePixels(width),
            height: DevicePixels(height),
        };
        Self {
            origin: [x, y],
            extent,
        }
        .using_extent(extent, frame)
    }

    /// The bigger attachment can be repositioned to keep its far edge within the frame.
    pub(super) fn using_extent(
        self,
        extent: Size<DevicePixels>,
        frame: Size<DevicePixels>,
    ) -> Self {
        Self {
            origin: [
                self.origin[0].min(frame.width.0 - extent.width.0),
                self.origin[1].min(frame.height.0 - extent.height.0),
            ],
            extent,
        }
    }
}
