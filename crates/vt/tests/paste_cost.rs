use nocterm_session::Charset;
use nocterm_vt::{Modes, TextCodec};
use std::{hint::black_box, io::Write as _, time::Instant};

#[test]
fn large_utf8_paste_returns_one_exactly_sized_transport_buffer() {
    let line = "á 🌙 selected history\r\n";
    let text = line.repeat(120_000);
    let modes = Modes {
        bracketed_paste: true,
        ..Modes::default()
    };
    let codec = TextCodec::new(Charset::Utf8);
    let bytes = codec.encode_paste(&text, modes, true).unwrap();
    assert_eq!(&bytes[..6], b"\x1b[200~");
    assert_eq!(&bytes[6..6 + text.len()], text.as_bytes());
    assert_eq!(&bytes[6 + text.len()..], b"\x1b[201~\r");
    assert_eq!(bytes.capacity(), bytes.len());
}

#[test]
#[ignore = "run in release mode on a quiet host"]
fn measure_utf8_paste_across_sizes_modes_and_escape_density() {
    let codec = TextCodec::new(Charset::Utf8);
    for size in [1_024, 65_536, 3_300_017] {
        for (label, line) in [
            ("multiline", "á 🌙 selected history\r\nline\n"),
            ("ESC-dense", "\x1b[201~a\x1b\x1b!"),
        ] {
            let text = line.repeat(size / line.len());
            for bracketed_paste in [false, true] {
                let modes = Modes {
                    bracketed_paste,
                    ..Modes::default()
                };
                let mut times = [0; 41];
                for duration in &mut times {
                    let start = Instant::now();
                    let bytes =
                        black_box(codec.encode_paste(black_box(&text), modes, false).unwrap());
                    *duration = start.elapsed().as_nanos();
                    assert!(!bytes.is_empty());
                }
                times.sort_unstable();
                writeln!(
                    std::io::stdout().lock(),
                    "{} bytes, {label}, bracketed={bracketed_paste}, p50/p95 {} / {} ns",
                    text.len(),
                    times[20],
                    times[38]
                )
                .unwrap();
            }
        }
    }
}
