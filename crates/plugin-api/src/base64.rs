//! Standard base64 (RFC 4648, with padding), for the bytes of files and request bodies that a
//! plugin passes through as text.

use alloc::{string::String, vec, vec::Vec};

const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

// Each table places six bits in the decoded word. Invalid bytes set its high bits.
const fn decoder(shift: u32) -> [u32; 256] {
    let mut table = [u32::MAX; 256];
    let mut index = 0;
    while index < ALPHABET.len() {
        table[ALPHABET[index] as usize] = (index as u32) << shift;
        index += 1;
    }
    table
}

const FIRST: [u32; 256] = decoder(18);
const SECOND: [u32; 256] = decoder(12);
const THIRD: [u32; 256] = decoder(6);
const FOURTH: [u32; 256] = decoder(0);

const fn encode_pairs() -> [[u8; 2]; 4096] {
    let mut table = [[0; 2]; 4096];
    let mut index = 0;
    while index < table.len() {
        table[index] = [ALPHABET[index >> 6], ALPHABET[index & 63]];
        index += 1;
    }
    table
}

const PAIRS: [[u8; 2]; 4096] = encode_pairs();

/// The base64 text of `bytes`.
pub fn encode(bytes: &[u8]) -> String {
    let mut out = vec![0; bytes.len().div_ceil(3) * 4];
    let (chunks, tail) = bytes.as_chunks();
    let (output, _) = out.as_chunks_mut::<4>();
    encode_groups(chunks, output);
    if !tail.is_empty() {
        encode_tail(tail, &mut output[chunks.len()]);
    }
    String::from_utf8(out).expect("base64 output is ASCII")
}

/// Encodes consecutive byte slices as one Base64 value without joining them first.
pub fn encode_segments(segments: &[impl AsRef<[u8]>]) -> String {
    let len = segments
        .iter()
        .map(|segment| segment.as_ref().len())
        .sum::<usize>();
    let mut out = vec![0; len.div_ceil(3) * 4];
    let (mut output, _) = out.as_chunks_mut::<4>();
    let mut pending = [0; 3];
    let mut filled = 0;
    for mut segment in segments.iter().map(AsRef::as_ref) {
        if filled != 0 {
            let take = (3 - filled).min(segment.len());
            pending[filled..filled + take].copy_from_slice(&segment[..take]);
            filled += take;
            if filled < 3 {
                continue;
            }
            output[0] = encode_chunk(pending);
            output = &mut output[1..];
            segment = &segment[take..];
        }
        let (chunks, tail) = segment.as_chunks::<3>();
        let (completed, remainder) = output.split_at_mut(chunks.len());
        encode_groups(chunks, completed);
        output = remainder;
        pending[..tail.len()].copy_from_slice(tail);
        filled = tail.len();
    }
    if filled != 0 {
        encode_tail(&pending[..filled], &mut output[0]);
    }
    String::from_utf8(out).expect("base64 output is ASCII")
}

fn encode_groups(chunks: &[[u8; 3]], output: &mut [[u8; 4]]) {
    for (&chunk, quad) in chunks.iter().zip(output) {
        *quad = encode_chunk(chunk);
    }
}

fn encode_tail(tail: &[u8], quad: &mut [u8; 4]) {
    *quad = encode_chunk([tail[0], tail.get(1).copied().unwrap_or(0), 0]);
    quad[tail.len() + 1..].fill(b'=');
}

fn encode_chunk([a, b, c]: [u8; 3]) -> [u8; 4] {
    let [first, second] = PAIRS[usize::from(a) << 4 | usize::from(b >> 4)];
    let [third, fourth] = PAIRS[usize::from(b & 15) << 8 | usize::from(c)];
    [first, second, third, fourth]
}

fn decode_word([a, b, c, d]: [u8; 4]) -> u32 {
    FIRST[usize::from(a)] | SECOND[usize::from(b)] | THIRD[usize::from(c)] | FOURTH[usize::from(d)]
}

fn unpack(word: u32) -> [u8; 3] {
    let [_, a, b, c] = word.to_be_bytes();
    [a, b, c]
}

fn decode_quad(quad: [u8; 4]) -> Option<[u8; 3]> {
    let word = decode_word(quad);
    (word < 1 << 24).then(|| unpack(word))
}

fn decode_four(quads: [[u8; 4]; 4]) -> Option<[[u8; 3]; 4]> {
    let words = quads.map(decode_word);
    let [a, b, c, d] = words;
    // Check four complete groups with a single test for invalid bytes.
    (a | b | c | d < 1 << 24).then(|| words.map(unpack))
}

/// The bytes of base64 `text`, or `None` when it is not valid padded base64.
pub fn decode(text: &str) -> Option<Vec<u8>> {
    let (quads, tail) = text.as_bytes().as_chunks();
    if !tail.is_empty() {
        return None;
    }
    let Some((&last, complete)) = quads.split_last() else {
        return Some(Vec::new());
    };
    let padding = match last {
        [_, _, b'=', b'='] => 2,
        [_, _, _, b'='] => 1,
        _ => 0,
    };
    // 'A' contributes zero bits in the positions occupied by padding.
    let mut last = last;
    last[4 - padding..].fill(b'A');
    let decoded_suffix = decode_quad(last)?;
    // Reject a bad first group before initializing the whole output.
    if let Some(&first) = complete.first() {
        decode_quad(first)?;
    }
    let mut out = vec![0; quads.len() * 3 - padding];
    let (triples, suffix) = out.split_at_mut(complete.len() * 3);
    let (blocks, extra) = complete.as_chunks();
    let (output, output_tail) = triples.as_chunks_mut::<3>().0.as_chunks_mut();
    for (&block, block_output) in blocks.iter().zip(output) {
        *block_output = decode_four(block)?;
    }
    for (&quad, quad_output) in extra.iter().zip(output_tail) {
        *quad_output = decode_quad(quad)?;
    }
    suffix.copy_from_slice(&decoded_suffix[..3 - padding]);
    Some(out)
}

/// How many bytes `text` decodes to, without decoding it; `None` when its length or padding
/// cannot be base64. Characters are checked by [`decode`].
pub fn decoded_len(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    if !bytes.len().is_multiple_of(4) {
        return None;
    }
    let padding = bytes.iter().rev().take_while(|&&byte| byte == b'=').count();
    if padding > 2 {
        return None;
    }
    Some(bytes.len() / 4 * 3 - padding)
}
