//! Splits bounded script output into frames, discarding malformed frames
//! through their closing `@@end` marker.

pub(crate) const END: &str = "@@end";
const MAX_FRAME: usize = 1024 * 1024;
const MAX_LINE: usize = 64 * 1024;
const MAX_LINES: usize = 16 * 1024;
const RETAINED_FRAME: usize = 64 * 1024;

#[derive(Default)]
pub(crate) struct FrameReader {
    partial: Vec<u8>,
    frame: String,
    lines: usize,
    size: usize,
    discarding: bool,
    long_line: bool,
}

impl FrameReader {
    /// Delivers complete frames individually, without buffering the chunk's
    /// potentially unbounded number of frames.
    pub(crate) fn push(&mut self, bytes: &[u8], mut complete: impl FnMut(&str)) {
        let mut rest = bytes;
        while let Some(newline) = rest.iter().position(|byte| *byte == b'\n') {
            self.fragment(&rest[..newline]);
            self.line(&mut complete);
            rest = &rest[newline + 1..];
        }
        self.fragment(rest);
    }

    fn fragment(&mut self, bytes: &[u8]) {
        if self.long_line {
            return;
        }
        if bytes.len() > MAX_LINE.saturating_sub(self.partial.len()) {
            self.discard();
            self.partial.clear();
            self.long_line = true;
        } else {
            self.partial.extend_from_slice(bytes);
        }
    }

    fn line(&mut self, complete: &mut impl FnMut(&str)) {
        if self.long_line {
            self.long_line = false;
            return;
        }
        let raw = self.partial.strip_suffix(b"\r").unwrap_or(&self.partial);
        if raw == END.as_bytes() {
            if !self.discarding {
                complete(&self.frame);
            }
            self.reset_frame();
            self.discarding = false;
        } else if !self.discarding {
            // Keep the same conservative byte allowance per line, including
            // empty lines and the worst-case expansion of lossy UTF-8.
            let cost = raw
                .len()
                .saturating_mul(3)
                .saturating_add(2 * std::mem::size_of::<String>() + 1);
            if self.lines >= MAX_LINES || cost > MAX_FRAME.saturating_sub(self.size) {
                self.discard();
            } else {
                self.size += cost;
                self.lines += 1;
                self.frame.push_str(&String::from_utf8_lossy(raw));
                self.frame.push('\n');
            }
        }
        self.partial.clear();
    }

    fn discard(&mut self) {
        self.discarding = true;
        self.reset_frame();
    }

    fn reset_frame(&mut self) {
        if self.frame.capacity() > RETAINED_FRAME {
            self.frame = String::new();
        } else {
            self.frame.clear();
        }
        self.lines = 0;
        self.size = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push(reader: &mut FrameReader, bytes: &[u8]) -> Vec<Vec<String>> {
        let mut frames = Vec::new();
        reader.push(bytes, |frame| {
            frames.push(frame.split_terminator('\n').map(str::to_owned).collect())
        });
        frames
    }

    #[test]
    fn empty_lines_are_bounded_and_bad_frames_stay_discarded() {
        let mut reader = FrameReader::default();
        let empty = vec![b'\n'; 2_000_000];
        assert!(push(&mut reader, &empty).is_empty());
        assert!(reader.lines <= MAX_LINES);
        assert!(push(&mut reader, b"tail\n@@end\n").is_empty());
        assert_eq!(push(&mut reader, b"ok\n@@end\n"), [vec!["ok"]]);
    }

    #[test]
    fn oversized_fragment_cannot_become_a_valid_suffix() {
        let mut reader = FrameReader::default();
        assert!(push(&mut reader, &vec![b'x'; 2 * MAX_FRAME]).is_empty());
        assert!(reader.partial.len() <= MAX_LINE);
        assert!(push(&mut reader, b"@@end\ntruncated\n@@end\n").is_empty());
        assert_eq!(push(&mut reader, b"valid\n@@end\n"), [vec!["valid"]]);
    }

    #[test]
    fn frames_are_reassembled_across_chunks() {
        let mut reader = FrameReader::default();
        assert!(push(&mut reader, b"@@a\r\none\ntw").is_empty());
        let frames = push(&mut reader, b"o\n@@end\n@@a\nthree\n@@e");
        assert_eq!(frames, [vec!["@@a", "one", "two"]]);
        let frames = push(&mut reader, b"nd\n");
        assert_eq!(frames, [vec!["@@a", "three"]]);
    }

    #[test]
    fn fragmented_frames_preserve_empty_lines_and_replace_invalid_utf8() {
        let mut reader = FrameReader::default();
        assert!(push(&mut reader, b"\nname \xc3").is_empty());
        assert_eq!(
            push(&mut reader, b"\xb6\xff\r\r\n@@end\n@@end\n"),
            [vec!["", "name ö�\r"], vec![]]
        );
    }

    #[test]
    fn runaway_output_is_dropped() {
        let mut reader = FrameReader::default();
        let line = vec![b'x'; 4096];
        for _ in 0..300 {
            push(&mut reader, &line);
            push(&mut reader, b"\n");
        }
        let frames = push(&mut reader, b"last\n@@end\n");
        assert!(frames.is_empty());
        assert_eq!(push(&mut reader, b"fresh\n@@end\n"), [vec!["fresh"]]);
    }
}
