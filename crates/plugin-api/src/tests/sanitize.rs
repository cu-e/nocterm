use alloc::{string::String, vec, vec::Vec};
use nocterm_plugin_model::sanitize_text;
use proptest::prelude::*;

use crate::{Node, NodeKind, View, sanitize_code, sanitize_display};

#[test]
fn invisible_and_directional_characters_are_removed() {
    let hostile = "a\u{202E}b\u{2066}c\u{200B}d\u{7}e\u{2028}f\u{FEFF}g\u{85}h\n";
    assert_eq!(sanitize_display(hostile, 50), "abcdefgh");
}

#[test]
fn combining_marks_stop_at_two_per_base() {
    let stacked = "e\u{301}\u{302}\u{303}\u{304}x";
    assert_eq!(sanitize_display(stacked, 50), "e\u{301}\u{302}x");
}

#[test]
fn text_is_cut_to_the_cap_in_characters() {
    assert_eq!(sanitize_display("héllo wörld", 5), "héllo");
    assert_eq!(sanitize_display("abc", 0), "");
}

fn clean(c: char) -> bool {
    !c.is_control()
        && !matches!(
            c,
            '\u{202A}'..='\u{202E}'
                | '\u{2066}'..='\u{2069}'
                | '\u{200B}'..='\u{200F}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{FEFF}'
        )
}

proptest! {
    #[test]
    fn sanitizing_is_bounded_idempotent_and_leaves_no_controls(text in ".{0,200}", cap in 0usize..64) {
        let once = sanitize_display(&text, cap);
        prop_assert!(once.chars().count() <= cap);
        prop_assert_eq!(sanitize_display(&once, cap), once.clone());
        prop_assert!(once.chars().all(clean));
    }

    #[test]
    fn text_and_code_match_the_full_sanitized_prefix(
        characters in proptest::collection::vec(
            prop_oneof![
                any::<char>(),
                proptest::sample::select(vec![
                    'a', ' ', '\t', '\n', '\r', '\0', '\u{7f}', '\u{85}',
                    '\u{301}', '\u{302}', '\u{303}', '\u{200d}', '\u{202e}', '\u{fe0f}',
                ]),
            ],
            0..256,
        ),
        cap in 0usize..300,
    ) {
        let raw: String = characters.into_iter().collect();
        let plain: String = sanitize_text(&raw).chars().take(cap).collect();
        let code: String = legacy_code(&raw).chars().take(cap).collect();
        prop_assert_eq!(sanitize_display(&raw, cap), plain);
        prop_assert_eq!(sanitize_code(&raw, cap), code);
    }
}

fn legacy_code(text: &str) -> String {
    let mut output = String::new();
    for (index, line) in text.split('\n').enumerate() {
        if index > 0 {
            output.push('\n');
        }
        output.push_str(&sanitize_text(&line.replace('\t', "    ")));
    }
    output
}

#[test]
fn a_code_cap_can_cut_through_tab_expansion_without_losing_line_breaks() {
    assert_eq!(sanitize_code("\n\t\u{301}\u{302}\u{303}\n", 3), "\n  ");
    assert_eq!(
        sanitize_code("\n\t\u{301}\u{302}\u{303}\n", 40),
        "\n    \u{301}\u{302}\n",
    );
    assert_eq!(sanitize_display("safe\0\u{202e}suffix", 4), "safe");
    assert_eq!(sanitize_display("a\u{007f}b", 3), "ab");
}

#[test]
fn accepted_text_does_not_keep_oversized_or_empty_guest_buffers() {
    let mut reserved = String::with_capacity(1024 * 1024);
    reserved.push_str("status");
    let invisible = "\u{200d}".repeat(crate::MAX_CODE);
    let accepted = View {
        nodes: vec![
            Node::new(NodeKind::Text(reserved)),
            Node::new(NodeKind::Code(invisible.clone())),
            Node::new(NodeKind::Code(invisible + "a")),
        ],
        refresh: None,
    }
    .validated()
    .unwrap();
    let [label, empty, sparse] = accepted.nodes() else {
        panic!("the accepted view has three nodes");
    };
    let NodeKind::Text(label) = &label.kind else {
        panic!("status is a text node");
    };
    let (NodeKind::Code(empty), NodeKind::Code(sparse)) = (&empty.kind, &sparse.kind) else {
        panic!("the other nodes contain code");
    };
    assert_eq!(label, "status");
    assert!(label.capacity() <= crate::MAX_TEXT);
    assert_eq!(empty.capacity(), 0);
    assert_eq!(sparse, "a");
    assert!(sparse.capacity() <= 8);
}

#[test]
#[ignore = "manual release timing fixture"]
fn measure_guest_text_validation() {
    use std::{hint::black_box, io::Write as _, time::Instant};

    for (name, input, code, count) in [
        (
            "ascii",
            "ordinary status text, source ready. ".repeat(5),
            false,
            256,
        ),
        (
            "mixed",
            "Статус 🧪 café a\u{301}\u{302}\u{303} ".repeat(10),
            false,
            256,
        ),
        (
            "controls",
            "\u{202e}一\u{85}a\u{200d}\u{301}\u{302}\u{303}\0".repeat(400),
            false,
            16,
        ),
        (
            "code",
            "build:\n\t echo a\u{202e}\u{301}\u{302}\u{303}\n".repeat(180),
            true,
            16,
        ),
    ] {
        let node = |text| {
            Node::new(if code {
                NodeKind::Code(text)
            } else {
                NodeKind::Text(text)
            })
        };
        let raw = View {
            nodes: vec![node(input.clone()); count],
            refresh: None,
        };
        let expected_text: String = if code {
            legacy_code(&input).chars().take(crate::MAX_CODE).collect()
        } else {
            sanitize_text(&input)
                .chars()
                .take(crate::MAX_TEXT)
                .collect()
        };
        let expected = vec![node(expected_text); count];
        let mut durations = [0; 25];
        for batch in &mut durations {
            let samples = vec![raw.clone(); 24];
            let start = Instant::now();
            let checked: Vec<_> = samples
                .into_iter()
                .map(|sample| black_box(sample).validated().unwrap())
                .collect();
            *batch = start.elapsed().as_nanos() / 24;
            assert!(checked.iter().all(|view| view.nodes() == expected));
        }
        durations.sort_unstable();
        writeln!(
            std::io::stdout().lock(),
            "{name} {count} nodes median/p95 ns: {}/{}",
            durations[12],
            durations[23]
        )
        .unwrap();
    }
}
