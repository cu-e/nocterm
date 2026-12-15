//! Bound string controls before VTE's std-mode OSC allocation. Ordinary output
//! takes the borrowed fast path. A graphic is never forwarded as terminal text.
use crate::graphics::MAX_SOURCE_BYTES;

const MAX_OSC_BYTES: usize = 1024 * 1024;
const MAX_HEADER: usize = 4096;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Kitty,
    Sixel,
    Iterm,
}

pub(crate) enum Input<'a> {
    Bytes(&'a [u8]),
    Graphic(Kind, &'a [u8], Vec<u8>),
    Abort,
    Reset,
}

#[derive(Default, Clone, Copy)]
enum State {
    #[default]
    Pass,
    Escape,
    Osc,
    Probe(Kind),
    Data(Kind),
    End(Kind),
    Discard(bool),
}
#[derive(Default)]
pub(crate) struct OscGuard {
    state: State,
    payload: Vec<u8>,
    header: Vec<u8>,
}
impl OscGuard {
    pub(crate) fn dispatch(
        &mut self,
        mut bytes: &[u8],
        graphics: bool,
        mut feed: impl FnMut(Input<'_>),
    ) {
        while let Some(&byte) = bytes.first() {
            match self.state {
                State::Pass => {
                    // Withhold the control introducer until the sequence is identified.
                    let Some(index) = memchr::memchr(0x1b, bytes) else {
                        feed(Input::Bytes(bytes));
                        return;
                    };
                    feed(Input::Bytes(&bytes[..=index]));
                    bytes = &bytes[index + 1..];
                    self.state = State::Escape;
                }
                State::Escape => {
                    bytes = &bytes[1..];
                    match byte {
                        b']' => {
                            self.payload.clear();
                            self.payload.push(byte);
                            self.state = State::Osc;
                        }
                        b'_' | b'P' if graphics => {
                            self.header.clear();
                            self.header.push(byte);
                            self.state = State::Probe(if byte == b'_' {
                                Kind::Kitty
                            } else {
                                Kind::Sixel
                            });
                        }
                        _ => {
                            feed(Input::Bytes(&[byte]));
                            if graphics && byte == b'c' {
                                feed(Input::Reset);
                            }
                            // Match VTE: high bytes, repeated ESC and most C0s keep Escape.
                            if matches!(byte, 0x18 | 0x1a | 0x20..=0x7e) {
                                self.state = State::Pass;
                            }
                        }
                    }
                }
                State::Osc => {
                    self.osc(byte, graphics, &mut feed);
                    bytes = &bytes[1..];
                }
                State::Probe(kind) => {
                    self.probe(kind, byte, &mut feed);
                    bytes = &bytes[1..];
                }
                State::Data(kind) => {
                    bytes = self.data(kind, bytes, &mut feed);
                }
                State::End(kind) => {
                    if byte == b'\\' {
                        self.complete(kind, &mut feed);
                        bytes = &bytes[1..];
                    } else {
                        self.abort(&mut feed);
                        feed(Input::Bytes(b"\x1b"));
                        self.state = State::Escape;
                    }
                }
                State::Discard(osc) => {
                    let Some(index) = terminator(bytes, osc) else {
                        return;
                    };
                    let end = bytes[index];
                    bytes = &bytes[index + 1..];
                    self.resume(end, &mut feed);
                }
            }
        }
    }

    fn osc(&mut self, byte: u8, graphics: bool, feed: &mut impl FnMut(Input<'_>)) {
        if matches!(byte, 0x07 | 0x18 | 0x1a | 0x1b) {
            if graphics && self.payload == b"]1337;FileEnd" && matches!(byte, 7 | 27) {
                feed(Input::Bytes(b"\\"));
                self.header.clear();
                self.header.extend_from_slice(b"FileEnd");
                self.payload.clear();
                self.finish_data(Kind::Iterm, byte, feed);
                return;
            }
            feed(Input::Bytes(&self.payload));
            feed(Input::Bytes(&[byte]));
            self.payload.clear();
            self.state = if byte == 0x1b {
                State::Escape
            } else {
                State::Pass
            };
        } else if self.payload.len() == MAX_OSC_BYTES {
            // VTE has seen only ESC. Clear that escape without dispatching a partial OSC.
            feed(Input::Bytes(b"\\"));
            self.payload.clear();
            self.state = State::Discard(true);
        } else {
            self.payload.push(byte);
            if graphics
                && matches!(
                    self.payload.as_slice(),
                    b"]1337;File=" | b"]1337;MultipartFile=" | b"]1337;FilePart="
                )
            {
                feed(Input::Bytes(b"\\"));
                self.header.clear();
                self.header.extend_from_slice(&self.payload[6..]);
                self.payload.clear();
                self.state = if self.header == b"FilePart=" {
                    State::Data(Kind::Iterm)
                } else {
                    State::Probe(Kind::Iterm)
                };
            }
        }
    }

    fn probe(&mut self, kind: Kind, byte: u8, feed: &mut impl FnMut(Input<'_>)) {
        let start = match kind {
            Kind::Kitty => byte == b'G',
            Kind::Sixel => byte == b'q',
            Kind::Iterm => byte == b':',
        };
        if start {
            if kind != Kind::Iterm {
                feed(Input::Bytes(b"\\"));
                self.header.remove(0);
            }
            self.payload.clear();
            self.state = State::Data(kind);
        } else if kind == Kind::Iterm {
            if matches!(byte, 7 | 24 | 26 | 27) {
                if self.header.starts_with(b"MultipartFile=") {
                    self.finish_data(kind, byte, feed);
                } else {
                    self.abort(feed);
                    self.resume(byte, feed);
                }
            } else if self.header.len() >= MAX_HEADER {
                self.abort(feed);
                self.state = State::Discard(true);
            } else {
                self.header.push(byte)
            }
        } else if kind == Kind::Sixel
            && self.header.len() < 64
            && matches!(byte, b'0'..=b'9' | b';')
        {
            self.header.push(byte);
        } else {
            feed(Input::Bytes(&self.header));
            feed(Input::Bytes(&[byte]));
            self.state = if byte == 27 {
                State::Escape
            } else {
                State::Pass
            };
        }
    }

    fn data<'a>(
        &mut self,
        kind: Kind,
        bytes: &'a [u8],
        feed: &mut impl FnMut(Input<'_>),
    ) -> &'a [u8] {
        let osc = kind == Kind::Iterm;
        let count = terminator(bytes, osc).unwrap_or(bytes.len());
        let cap = if kind == Kind::Kitty {
            64 * 1024
        } else {
            MAX_SOURCE_BYTES
        };
        if count > cap - self.payload.len() {
            self.abort(feed);
            self.state = State::Discard(osc);
        } else {
            crate::graphics::append(&mut self.payload, &bytes[..count]);
        }
        let Some((&end, rest)) = bytes[count..].split_first() else {
            return &[];
        };
        if matches!(self.state, State::Discard(_)) {
            self.resume(end, feed)
        } else {
            self.finish_data(kind, end, feed)
        }
        rest
    }
    fn finish_data(&mut self, kind: Kind, end: u8, feed: &mut impl FnMut(Input<'_>)) {
        match end {
            27 => self.state = State::End(kind),
            7 => self.complete(kind, feed),
            _ => {
                self.abort(feed);
                self.state = State::Pass;
            }
        }
    }
    fn complete(&mut self, kind: Kind, feed: &mut impl FnMut(Input<'_>)) {
        feed(Input::Graphic(
            kind,
            &self.header,
            std::mem::take(&mut self.payload),
        ));
        self.state = State::Pass;
    }
    fn abort(&mut self, feed: &mut impl FnMut(Input<'_>)) {
        self.payload = Vec::new();
        feed(Input::Abort);
    }
    fn resume(&mut self, end: u8, feed: &mut impl FnMut(Input<'_>)) {
        self.state = if end == 27 {
            feed(Input::Bytes(b"\x1b"));
            State::Escape
        } else {
            State::Pass
        };
    }

    #[cfg(test)]
    fn advance(&mut self, bytes: &[u8], mut feed: impl FnMut(&[u8])) {
        self.dispatch(bytes, true, |input| match input {
            Input::Bytes(bytes) => feed(bytes),
            _ => panic!("expected ordinary terminal bytes"),
        });
    }
}
fn terminator(bytes: &[u8], osc: bool) -> Option<usize> {
    if !osc {
        return memchr::memchr3(0x18, 0x1a, 0x1b, bytes);
    }
    // Stop at BEL even if many inline files arrived in the same read.
    let pos = memchr::memchr3(7, 0x18, 0x1b, bytes);
    memchr::memchr(0x1a, &bytes[..pos.unwrap_or(bytes.len())]).or(pos)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unterminated_osc_remains_bounded_and_no_truncated_payload_reaches_vte() {
        let mut guard = OscGuard::default();
        let mut output: Vec<u8> = Vec::new();
        guard.advance(b"prefix\x1b]52;c;", |bytes| output.extend(bytes));
        let chunk = [b'A'; 8192];
        for _ in 0..512 {
            guard.advance(&chunk, |bytes| output.extend(bytes));
        }
        assert!(guard.payload.capacity() <= MAX_OSC_BYTES);
        assert!(guard.payload.is_empty());
        assert_eq!(output, b"prefix\x1b\\");
        guard.advance(b"\x07suffix", |bytes| output.extend(bytes));
        assert_eq!(output, b"prefix\x1b\\suffix");
    }
    #[test]
    fn fragmented_escape_controls_intermediates_and_unicode_pass_without_reinterpretation() {
        let input =
            b"\xf0\x9f\x8c\x8d\x1b\0]0;\xce\xbb\x1b\\\x1b ]literal\x1b[31mred\x1b[0m\x1b\x18]text";
        let mut guard = OscGuard::default();
        let mut output: Vec<u8> = Vec::new();
        for byte in input {
            guard.advance(&[*byte], |bytes| output.extend(bytes));
        }
        assert_eq!(output, input);
    }

    #[test]
    fn osc_at_exact_ingress_limit_is_forwarded_without_truncation() {
        let mut input = b"\x1b]0;".to_vec();
        input.extend(std::iter::repeat_n(b'x', MAX_OSC_BYTES - 3));
        input.push(0x07);
        let mut guard = OscGuard::default();
        let mut output: Vec<u8> = Vec::new();
        for chunk in input.chunks(997) {
            guard.advance(chunk, |bytes| output.extend(bytes));
        }
        assert_eq!(output, input);
        assert!(guard.payload.capacity() <= MAX_OSC_BYTES);
    }
}
