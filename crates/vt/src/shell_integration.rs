//! Bounded OSC observer. Unknown output never authorizes injecting commands.

use std::path::PathBuf;

/// The shell-observation effect of a prepared submission, independent of its storage.
#[derive(Clone, Copy)]
pub enum ShellInput {
    Empty,
    Text,
    LineBreak,
}

impl ShellInput {
    /// Classify before moving the bytes to the transport. Apply only after admission.
    pub fn classify(bytes: &[u8]) -> Self {
        match bytes {
            [] => Self::Empty,
            [b'\r' | b'\n'] => Self::LineBreak,
            [_] => Self::Text,
            _ if memchr::memchr2(b'\r', b'\n', bytes).is_some() => Self::LineBreak,
            _ => Self::Text,
        }
    }
}

/// Observes bounded OSC 7 directory reports and OSC 133 shell prompt markers.
///
/// Markers are observations of the byte stream, not authenticated authority to
/// send commands. Callers retain session validation and input admission.
#[derive(Default)]
pub struct ShellIntegration {
    state: u8,
    payload: Vec<u8>,
    cwd: Option<PathBuf>,
    at_prompt: bool,
    known: bool,
    dirty_input: bool,
}

impl ShellIntegration {
    /// The last complete, valid local file URI reported by the shell.
    pub fn cwd(&self) -> Option<&std::path::Path> {
        self.cwd.as_deref()
    }
    /// Whether the observed shell markers indicate a prompt.
    pub fn at_prompt(&self) -> bool {
        self.at_prompt
    }
    /// Whether a recognized shell marker has been observed.
    pub fn known(&self) -> bool {
        self.known
    }
    /// Whether nonempty input has been admitted since the last clean marker.
    pub fn dirty_input(&self) -> bool {
        self.dirty_input
    }
    /// Observed prompt availability and whether its input is dirty.
    pub fn prompt_state(&self) -> (Option<bool>, bool) {
        (self.known.then_some(self.at_prompt), self.dirty_input)
    }

    /// Consumes output fragments; returns whether the reported directory changed.
    pub fn advance(&mut self, mut bytes: &[u8]) -> bool {
        let mut previous_cwd = None;
        while let Some((&byte, rest)) = bytes.split_first() {
            bytes = rest;
            match (self.state, byte) {
                (0, 0x1b) => self.state = 1,
                (0, _) => {
                    // Dense ANSI output often has only a few bytes between escapes.
                    let (prefix, tail) = bytes.split_at(bytes.len().min(8));
                    let escape = prefix
                        .iter()
                        .position(|byte| *byte == 0x1b)
                        .or_else(|| memchr::memchr(0x1b, tail).map(|index| prefix.len() + index));
                    let Some(escape) = escape else {
                        break;
                    };
                    bytes = &bytes[escape + 1..];
                    self.state = 1;
                }
                (1, b']') => {
                    self.state = 2;
                    self.payload.clear();
                }
                (1, _) => self.state = 0,
                (2, 7) | (3, b'\\') => {
                    if let Some(path) = self.finish() {
                        // Keep the directory from before this fragment for the final comparison.
                        let old = self.cwd.replace(path);
                        previous_cwd.get_or_insert(old);
                    }
                    self.state = 0;
                }
                (2, 0x1b) => self.state = 3,
                (2, _) if self.payload.len() < 8192 => self.payload.push(byte),
                (2, _) => {
                    self.payload.clear();
                    self.state = 4;
                }
                (3, _) => {
                    self.payload.clear();
                    self.state = 0;
                }
                (4, 7) => self.state = 0,
                (4, 0x1b) => self.state = 5,
                (5, b'\\') => self.state = 0,
                (5, _) => self.state = 4,
                _ => {}
            }
        }
        previous_cwd.is_some_and(|old| self.cwd != old)
    }

    fn finish(&mut self) -> Option<PathBuf> {
        let text = std::str::from_utf8(&self.payload).ok()?;
        if matches!(text, "133;A" | "133;B" | "133;C" | "133;D") {
            self.known = true;
        }
        match text {
            "133;A" => {
                self.at_prompt = true;
                self.dirty_input = false;
            }
            "133;B" => self.at_prompt = true,
            "133;C" | "133;D" => {
                self.at_prompt = false;
                self.dirty_input = false;
            }
            _ => {
                let rest = text.strip_prefix("7;file://")?;
                let slash = rest.find('/')?;
                let host = &rest[..slash];
                if !host.is_empty() && host != "localhost" {
                    return None;
                }
                return decode(&rest[slash..]).map(PathBuf::from);
            }
        }
        None
    }

    /// Records bytes only after the caller admits them to the original session.
    pub fn input(&mut self, bytes: &[u8]) {
        self.admit_input(ShellInput::classify(bytes));
    }

    /// Records a previously classified submission after admission.
    pub fn admit_input(&mut self, input: ShellInput) {
        match input {
            ShellInput::Empty => {}
            ShellInput::Text => self.dirty_input = true,
            ShellInput::LineBreak => self.at_prompt = false,
        }
    }
}

fn decode(value: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut input = value.bytes();
    while let Some(b) = input.next() {
        if b == b'%' {
            let high = (input.next()? as char).to_digit(16)?;
            let low = (input.next()? as char).to_digit(16)?;
            bytes.push((high * 16 + low) as u8);
        } else {
            bytes.push(b);
        }
    }
    if bytes.contains(&0) || bytes.contains(&b'\r') || bytes.contains(&b'\n') {
        return None;
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fragmented_osc_prompt_and_cwd() {
        let mut s = ShellIntegration::default();
        for b in b"\x1b]7;file://localhost/home/a%20b\x1b\\\x1b]133;A\x07" {
            s.advance(&[*b]);
        }
        assert_eq!(s.cwd(), Some(std::path::Path::new("/home/a b")));
        assert!(s.at_prompt());
        s.input(b"vim\r");
        assert!(!s.at_prompt());
        s.advance(b"\x1b]133;A\x07");
        s.input(b"x");
        assert!(s.dirty_input());
    }
    #[test]
    fn ordinary_output_and_unknown_markers_never_establish_a_prompt() {
        let mut s = ShellIntegration::default();
        s.advance(b"$ prompt-looking text\x1b]133;unknown\x07");
        assert!(!s.known());
        assert_eq!(s.prompt_state(), (None, false));
        s.input(b"echo hi\r");
        s.advance(b"command output stopped");
        assert_eq!(s.prompt_state(), (None, false));
    }

    #[test]
    fn shell_markers_preserve_input_and_completion_transitions() {
        let mut s = ShellIntegration::default();
        s.advance(b"\x1b]133;A\x07");
        assert_eq!(s.prompt_state(), (Some(true), false));
        s.input(b"x");
        s.advance(b"\x1b]133;B\x07");
        assert_eq!(s.prompt_state(), (Some(true), true));
        s.input(b"\r");
        assert_eq!(s.prompt_state(), (Some(false), true));
        for marker in *b"CD" {
            s.advance(&[0x1b, b']', b'1', b'3', b'3', b';', marker, 7]);
            assert_eq!(s.prompt_state(), (Some(false), false));
        }
        s.advance(b"\x1b]133;A\x07");
        assert_eq!(s.prompt_state(), (Some(true), false));
    }

    #[test]
    fn cwd_changes_only_after_a_complete_valid_local_uri() {
        let mut s = ShellIntegration::default();
        assert!(!s.advance(b"\x1b]7;file:///home/a"));
        assert!(s.advance(b"\x07"));
        assert!(!s.advance(b"\x1b]7;file:///home/a\x07"));
        for uri in [
            "file://attacker/etc",
            "https://localhost/etc",
            "file:///bad%",
            "file:///bad%GG",
            "file:///bad%0A",
            "file:///bad%0D",
            "file:///bad%FF",
        ] {
            assert!(!s.advance(format!("\x1b]7;{uri}\x07").as_bytes()));
            assert_eq!(s.cwd(), Some(std::path::Path::new("/home/a")));
        }
    }

    #[test]
    fn cwd_notification_reports_only_the_net_change_in_a_fragment() {
        let mut shell = ShellIntegration::default();
        assert!(shell.advance(b"output\x1b]7;file:///home/a\x07"));
        let mut output = vec![b'x'; 8192];
        output.extend_from_slice(b"\x1b[32m\x1b]7;file:///home/b\x07\x1b]7;file:///home/a\x1b\\");
        assert!(!shell.advance(&output));
        assert_eq!(shell.cwd(), Some(std::path::Path::new("/home/a")));
        assert!(!shell.advance(b"\x1b]7;file:///home//a\x07"));
        assert_eq!(shell.cwd().unwrap().as_os_str(), "/home//a");
        assert!(!shell.advance(b"\x1b[0m more output\x1b"));
        assert!(shell.advance(b"]7;file:///home/c\x07"));
        assert_eq!(shell.cwd(), Some(std::path::Path::new("/home/c")));
    }

    #[test]
    #[ignore = "manual release-mode performance measurement"]
    fn measure_shell_observation_during_output() {
        use std::{hint::black_box, io::Write as _, time::Instant};

        const PACKETS: u32 = 1_000;
        let plain = vec![b'x'; 8192];
        let mut sparse_sgr = [b'x'; 128];
        sparse_sgr[..5].copy_from_slice(b"\x1b[32m");
        for (label, output) in [
            ("plain", plain),
            ("sparse SGR", sparse_sgr.repeat(64)),
            ("dense SGR", b"\x1b[32mx\x1b[0mabcdef".repeat(512)),
        ] {
            let mut shell = ShellIntegration::default();
            assert!(shell.advance(b"\x1b]7;file:///home/terminal\x07"));
            let mut samples = [0; 31];
            for sample in &mut samples {
                let start = Instant::now();
                for _ in 0..PACKETS {
                    assert!(!black_box(&mut shell).advance(black_box(&output)));
                }
                *sample = start.elapsed().as_nanos() / u128::from(PACKETS);
            }
            samples.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "{label} ({} bytes): p50={} ns, p95={} ns per packet",
                output.len(),
                samples[15],
                samples[29]
            )
            .unwrap();
            assert_eq!(shell.cwd(), Some(std::path::Path::new("/home/terminal")));
        }
    }

    #[test]
    fn admitted_input_with_a_line_break_leaves_the_prompt_without_marking_it_dirty() {
        let mut shell = ShellIntegration::default();
        shell.advance(b"\x1b]133;A\x07");
        shell.admit_input(ShellInput::classify(b""));
        assert_eq!(shell.prompt_state(), (Some(true), false));

        let mut paste = vec![b'x'; 4096];
        for line_break in *b"\n\r" {
            paste[4095] = line_break;
            shell.admit_input(ShellInput::classify(&paste));
            assert_eq!(shell.prompt_state(), (Some(false), false));
            shell.advance(b"\x1b]133;A\x07");
        }
    }

    #[test]
    #[ignore = "manual release-mode performance measurement"]
    fn measure_shell_input_observation() {
        use std::{hint::black_box, io::Write as _, time::Instant};

        let text = vec![b'x'; 3_300_000];
        let mut multiline = text.clone();
        multiline[3_299_999] = b'\n';
        for (bytes, iterations) in [
            (b"x".as_slice(), 100_000_u32),
            (b"\r".as_slice(), 100_000),
            (text.as_slice(), 100),
            (multiline.as_slice(), 100),
        ] {
            let mut shell = ShellIntegration::default();
            let mut samples = [0; 31];
            for sample in &mut samples {
                let start = Instant::now();
                for _ in 0..iterations {
                    black_box(&mut shell).input(black_box(bytes));
                }
                *sample = start.elapsed().as_nanos();
            }
            samples.sort_unstable();
            writeln!(
                std::io::stdout().lock(),
                "{} bytes, last byte {:#04x}: p50={:.2} ns, p95={:.2} ns per observation",
                bytes.len(),
                bytes[bytes.len() - 1],
                samples[15] as f64 / f64::from(iterations),
                samples[29] as f64 / f64::from(iterations),
            )
            .unwrap();
        }
    }

    #[test]
    fn oversized_osc_cannot_smuggle_a_prompt_and_recovers_at_both_terminators() {
        for terminator in [b"\x07".as_slice(), b"\x1b\\".as_slice()] {
            let mut s = ShellIntegration::default();
            s.advance(b"\x1b]");
            s.advance(&vec![b'x'; 8193]);
            s.advance(b"133;A");
            s.advance(terminator);
            assert_eq!(s.prompt_state(), (None, false));
            s.advance(b"\x1b]133;A\x07");
            assert_eq!(s.prompt_state(), (Some(true), false));
        }
    }

    #[test]
    fn hostile_sequences_never_escape_bounds_or_change_cwd() {
        let mut s = ShellIntegration::default();
        s.advance(b"\x1b]7;file://attacker/etc\x07");
        assert!(s.cwd().is_none());
        s.advance(b"\x1b]7;file://localhost/%00\x07");
        assert!(s.cwd().is_none());
        s.advance(b"\x1b]");
        s.advance(&vec![b'x'; 100_000]);
        assert_eq!(s.prompt_state(), (None, false));
        s.advance(b"\x07\x1b]133;A\x07");
        assert_eq!(s.prompt_state(), (Some(true), false));
    }
}
