use super::{SearchMatch, SearchPoint};
use std::ops::Range;

/// One logical line and the starts of runs where byte offsets track grid columns.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct LogicalLine {
    text: String,
    origin: Option<SearchPoint>,
    runs: Vec<(usize, SearchPoint)>,
}

impl LogicalLine {
    pub(super) fn text(&self) -> &str {
        &self.text
    }

    pub(super) fn push(&mut self, scalar: char, point: SearchPoint) {
        let byte = self.text.len();
        // A run may cross a multibyte scalar only if its next scalar still has
        // the same byte-to-column offset. Combining positions need their own point.
        let Some(first) = self.origin else {
            self.origin = Some(point);
            self.text.push(scalar);
            return;
        };
        let (start, origin) = self.runs.last().copied().unwrap_or((0, first));
        let extends = origin.part == 0
            && point.part == 0
            && origin.line == point.line
            && usize::from(origin.column) + (byte - start) == usize::from(point.column);
        if !extends {
            self.runs.push((byte, point));
        }
        self.text.push(scalar);
    }

    pub(super) fn range(&self, bytes: Range<usize>) -> Option<SearchMatch> {
        if bytes.is_empty() {
            return None;
        }
        let last = self.text.floor_char_boundary(bytes.end - 1);
        Some(SearchMatch {
            start: self.point_at(bytes.start)?,
            end: self.point_at(last)?,
        })
    }

    fn point_at(&self, byte: usize) -> Option<SearchPoint> {
        let after = self.runs.partition_point(|&(start, _)| start <= byte);
        let (start, mut point) = match after.checked_sub(1) {
            Some(index) => self.runs[index],
            None => (0, self.origin?),
        };
        point.column = u16::try_from(usize::from(point.column) + (byte - start)).ok()?;
        Some(point)
    }
}
