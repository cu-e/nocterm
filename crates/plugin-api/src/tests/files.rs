//! The files of a plugin's terminal: paths the host asks about, answers it accepts, and the
//! base64 the bytes travel in.

use alloc::{string::String, vec, vec::Vec};

use crate::{
    LimitError, base64,
    capability::{
        files::{
            FileAnswer, FileEntry, FileFailure, FileOp, FileReply, MAX_FILE_BYTES,
            MAX_FILE_ENTRIES, check_path,
        },
        net::Request,
    },
};

#[test]
fn base64_round_trips_every_length_and_refuses_what_is_not_base64() {
    let bytes: Vec<u8> = (0..=255u8).collect();
    for len in 0..40 {
        let text = base64::encode(&bytes[..len]);
        assert_eq!(base64::decoded_len(&text), Some(len));
        assert_eq!(base64::decode(&text).as_deref(), Some(&bytes[..len]));
    }
    assert_eq!(base64::encode(b"Man"), "TWFu");
    assert_eq!(base64::encode(b"Ma"), "TWE=");
    for wrong in ["TWF", "TW=u", "T===", "TWE=TWFu", "TW!u"] {
        assert_eq!(base64::decode(wrong), None, "{wrong}");
    }
}

#[test]
fn segmented_base64_only_pads_the_end_and_keeps_bytes_across_every_split() {
    let bytes: Vec<u8> = (0..=255).collect();
    assert!(base64::encode_segments(&[&[][..], &[]]).is_empty());
    for len in 0..=28 {
        let expected = base64::encode(&bytes[..len]);
        for first in 0..=len {
            for second in first..=len {
                let parts = [
                    &bytes[..first],
                    &[],
                    &bytes[first..second],
                    &bytes[second..len],
                ];
                assert_eq!(base64::encode_segments(&parts), expected);
            }
        }
    }

    let file = bytes.repeat(MAX_FILE_BYTES / bytes.len());
    assert_eq!(
        base64::encode_segments(&file.chunks(32 * 1024).collect::<Vec<_>>()),
        base64::encode(&file),
    );
}

#[test]
fn the_host_asks_only_about_plain_absolute_paths() {
    for good in ["/", "/plugins", "/plugins/", "/a b/c.yml"] {
        assert_eq!(check_path(good), Ok(()), "{good}");
    }
    for bad in [
        "", "plugins", "/a/../b", "/a/./b", "//etc", "/a//b", "/a\0b",
    ] {
        assert!(check_path(bad).is_err(), "{bad}");
    }
    let rename = FileOp::Rename {
        from: String::from("/a"),
        to: String::from("/../b"),
    };
    assert!(rename.check().is_err());
}

fn reply(answer: FileAnswer) -> FileReply {
    FileReply {
        terminal: String::from("srv-1"),
        request: 3,
        answer,
    }
}

fn entry(name: &str) -> FileEntry {
    FileEntry {
        name: String::from(name),
        directory: false,
        size: Some(1),
        modified: None,
    }
}

#[test]
fn answers_hold_plain_names_and_bounded_contents() {
    assert_eq!(
        reply(FileAnswer::Listed(vec![entry("a.yml")])).check(),
        Ok(())
    );
    for bad in ["", ".", "..", "a/b", "a\nb", "exe.\u{202e}txt"] {
        assert!(
            reply(FileAnswer::Listed(vec![entry(bad)])).check().is_err(),
            "{bad:?}"
        );
    }
    let many = vec![entry("a"); MAX_FILE_ENTRIES + 1];
    assert!(reply(FileAnswer::Listed(many)).check().is_err());
    let full = base64::encode(&vec![7u8; MAX_FILE_BYTES]);
    assert_eq!(reply(FileAnswer::Content(full)).check(), Ok(()));
    let over = base64::encode(&vec![7u8; MAX_FILE_BYTES + 1]);
    assert!(reply(FileAnswer::Content(over)).check().is_err());
    assert_eq!(
        reply(FileAnswer::Content(String::from("abc"))).check(),
        Err(LimitError::Syntax { field: "content" })
    );
    assert_eq!(
        reply(FileAnswer::Failed(FileFailure::NotFound)).check(),
        Ok(())
    );
}

#[test]
fn a_bytes_request_carries_base64() {
    let request = |body: &str| Request {
        method: crate::capability::net::Method::Post,
        path: String::from("/write"),
        body: Some(String::from(body)),
        bytes: true,
    };
    assert_eq!(request("TWFu").check(), Ok(()));
    assert!(request("not base64").check().is_err());
}

#[test]
fn base64_keeps_full_plugin_files_and_the_established_padding_contract() {
    let bytes: Vec<u8> = (0..MAX_FILE_BYTES)
        .map(|offset| ((offset >> 7) ^ offset) as u8)
        .collect();
    for length in MAX_FILE_BYTES - 2..=MAX_FILE_BYTES {
        let input = &bytes[..length];
        let encoded = base64::encode(input);
        assert_eq!(encoded.len(), length.div_ceil(3) * 4);
        assert_eq!(base64::decoded_len(&encoded), Some(length));
        assert_eq!(base64::decode(&encoded).as_deref(), Some(input));
        assert_eq!(reply(FileAnswer::Content(encoded)).check(), Ok(()));
    }

    assert_eq!(base64::decode("AB=="), Some(vec![0]));
    assert_eq!(base64::decode("AAB="), Some(vec![0, 0]));
    for malformed in ["AAAAA=AA", "AAA=AAAA", "AAAAA==="] {
        assert_eq!(base64::decode(malformed), None, "{malformed}");
    }

    let encoded = base64::encode(&bytes);
    for offset in [0, encoded.len() / 2, encoded.len() - 4] {
        let mut malformed = encoded.clone();
        malformed.replace_range(offset..offset + 1, "%");
        assert_eq!(base64::decoded_len(&malformed), Some(MAX_FILE_BYTES));
        assert_eq!(base64::decode(&malformed), None);
    }
}

#[test]
#[ignore = "manual timing of Base64 for plugin file and network payloads"]
fn measure_plugin_file_base64() {
    use std::{hint::black_box, io::Write as _, time::Instant};

    for count in [64, 4096, MAX_FILE_BYTES] {
        let input: Vec<u8> = (0..count)
            .map(|offset| ((offset >> 7) ^ offset) as u8)
            .collect();
        let encoded = base64::encode(&input);
        assert_eq!(base64::decode(&encoded).as_deref(), Some(input.as_slice()));

        let repeats = (8_000_000 / count).max(64);
        let mut encode_ns = [0; 7];
        let mut decode_ns = [0; 7];
        for (enc, dec) in encode_ns.iter_mut().zip(&mut decode_ns) {
            let start = Instant::now();
            for _ in 0..repeats {
                black_box(base64::encode(black_box(&input)));
            }
            *enc = start.elapsed().as_nanos() / repeats as u128;
            let start = Instant::now();
            for _ in 0..repeats {
                black_box(base64::decode(black_box(&encoded)));
            }
            *dec = start.elapsed().as_nanos() / repeats as u128;
        }
        encode_ns.sort_unstable();
        decode_ns.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{count} bytes, median encode {} ns, median decode {} ns",
            encode_ns[3],
            decode_ns[3],
        )
        .unwrap();
    }
}
