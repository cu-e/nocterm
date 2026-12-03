//! Sanitizing of every string a guest supplies.

use alloc::string::String;
use nocterm_plugin_model::sanitized_text_chars;

/// `text` as one inert line of at most `cap` characters.
///
/// Strips C0 and C1 controls, bidirectional controls (U+202A to U+202E, U+2066 to U+2069),
/// zero-width characters, U+2028, U+2029 and U+FEFF, and keeps at most two combining marks per
/// base character. It applies to every guest string: view text, labels, help and option labels.
/// There is no normalization, because it would add a dependency and names are ASCII.
pub fn sanitize_display(text: &str, cap: usize) -> String {
    if let Some(prefix) = text
        .get(..text.len().min(cap))
        .filter(|prefix| printable_ascii(prefix))
    {
        return String::from(prefix);
    }
    collect_text(sanitized_text_chars(text).take(cap), text.len().min(cap))
}

pub(crate) fn sanitize_display_in_place(text: &mut String, cap: usize) {
    if text.capacity() > cap || !printable_ascii(text) {
        *text = sanitize_display(text, cap);
    }
}

pub(crate) fn is_sanitized_display(text: &str) -> bool {
    printable_ascii(text) || sanitized_text_chars(text).eq(text.chars())
}

fn printable_ascii(text: &str) -> bool {
    text.bytes().all(|byte| matches!(byte, b' '..=b'~'))
}

/// `text` as inert lines of at most `cap` characters in all: each line as
/// [`sanitize_display`] keeps it, tabs as four spaces, and `\n` between the lines.
pub fn sanitize_code(text: &str, cap: usize) -> String {
    if let Some(prefix) = text
        .get(..text.len().min(cap))
        .filter(|prefix| printable_code_ascii(prefix))
    {
        return String::from(prefix);
    }
    collect_text(code_chars(text).take(cap), text.len().min(cap))
}

pub(crate) fn sanitize_code_in_place(text: &mut String, cap: usize) {
    if text.capacity() > cap || !printable_code_ascii(text) {
        *text = sanitize_code(text, cap);
    }
}

pub(crate) fn is_sanitized_code(text: &str) -> bool {
    printable_code_ascii(text) || code_chars(text).eq(text.chars())
}

fn printable_code_ascii(text: &str) -> bool {
    text.bytes().all(|byte| matches!(byte, b' '..=b'~' | b'\n'))
}

fn collect_text(mut characters: impl Iterator<Item = char>, byte_hint: usize) -> String {
    let Some(first) = characters.next() else {
        return String::new();
    };
    let mut output = String::with_capacity(byte_hint);
    output.push(first);
    output.extend(characters);
    if output.len() < output.capacity() / 2 {
        output.shrink_to_fit();
    }
    output
}

fn code_chars(text: &str) -> impl Iterator<Item = char> + '_ {
    // A new line or the spaces of an expanded tab reset the combining-mark count.
    text.split_inclusive(['\n', '\t']).flat_map(|segment| {
        let (content, suffix) = match segment.as_bytes().last() {
            Some(b'\n') => (&segment[..segment.len() - 1], "\n"),
            Some(b'\t') => (&segment[..segment.len() - 1], "    "),
            _ => (segment, ""),
        };
        sanitized_text_chars(content).chain(suffix.chars())
    })
}
