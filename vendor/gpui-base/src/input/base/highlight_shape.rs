// Nocterm modifications, licensed under the upstream Apache-2.0 license.

use gpui::{Bounds, Corners, Hsla, Path, Pixels, Point, Window, fill, point};

/// The fill for a visible selection, in shaped text coordinates.
pub(super) enum SelectionHighlight {
    Rect(Bounds<Pixels>),
    Outline(Path<Pixels>),
}

impl SelectionHighlight {
    pub(super) fn new(
        corners: &[Corners<Point<Pixels>>],
        origin: Point<Pixels>,
        scale_factor: f32,
    ) -> Option<Self> {
        if let [one] = corners {
            let left = one.top_left.x.min(one.top_right.x);
            let right = one.top_left.x.max(one.top_right.x);
            let rect = Bounds::from_corners(
                origin + point(left, one.top_left.y),
                origin + point(right, one.bottom_right.y),
            );
            // GPUI snaps solid quads to device pixels. Keep partial coverage
            // for a nonzero shape narrower than one device pixel.
            if f32::from(rect.size.width) * scale_factor >= 1.
                && f32::from(rect.size.height) * scale_factor >= 1.
            {
                return Some(Self::Rect(rect));
            }
        }
        outline_path(corners, origin).map(Self::Outline)
    }

    pub(super) fn paint(self, color: Hsla, window: &mut Window) {
        match self {
            Self::Rect(bounds) => window.paint_quad(fill(bounds, color)),
            Self::Outline(path) => window.paint_path(path, color),
        }
    }
}

pub(super) fn outline_path(
    corners: &[Corners<Point<Pixels>>],
    origin: Point<Pixels>,
) -> Option<Path<Pixels>> {
    let points = frame_outline_points(corners);
    let mut builder = gpui::PathBuilder::fill();
    builder.move_to(origin + *points.first()?);
    for point in points.iter().skip(1) {
        builder.line_to(origin + *point);
    }
    builder.close();
    builder.build().ok()
}

pub(super) fn frame_outline_points(corners: &[Corners<Point<Pixels>>]) -> Vec<Point<Pixels>> {
    let rects = corners
        .iter()
        .map(|corners| (corners.top_left, corners.bottom_right))
        .collect::<Vec<_>>();
    let mut points = Vec::with_capacity(rects.len() * 4);
    let first = rects[0];
    let last = rects[rects.len() - 1];
    points.push(first.0);
    points.push(point(first.1.x, first.0.y));
    for pair in rects.windows(2) {
        let current = pair[0];
        let next = pair[1];
        points.push(current.1);
        points.push(point(next.1.x, current.1.y));
        points.push(point(next.1.x, next.1.y));
    }
    if points.last() != Some(&last.1) {
        points.push(last.1);
    }
    points.push(point(last.0.x, last.1.y));
    for pair in rects.windows(2).rev() {
        let current = pair[1];
        let next = pair[0];
        points.push(point(current.0.x, current.0.y));
        points.push(point(next.0.x, current.0.y));
        points.push(point(next.0.x, next.0.y));
    }
    if points.last() != points.first() {
        points.push(points[0]);
    }
    points
}
