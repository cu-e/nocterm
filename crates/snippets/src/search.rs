//! Literal matching with whole-string Unicode lowercase for non-ASCII fields.
use memchr::{memchr2, memmem::Finder};

use crate::Library;

pub(super) fn partition(
    library: &Library,
    profile: Option<&str>,
    group: Option<&str>,
    query: &str,
) -> (Vec<usize>, Vec<usize>) {
    let query = query.trim().to_lowercase();
    let finder = (!query.is_empty() && query.is_ascii()).then(|| Finder::new(query.as_bytes()));
    let mut folded = String::new();
    let (mut current, mut other) = (Vec::new(), Vec::new());
    for (index, snippet) in library.snippets.iter().enumerate() {
        if query.is_empty()
            || [&snippet.name, &snippet.description, &snippet.content]
                .into_iter()
                .any(|text| contains(text, &query, finder.as_ref(), &mut folded))
        {
            if snippet.matches(profile, group) {
                current.push(index);
            } else {
                other.push(index);
            }
        }
    }
    (current, other)
}

fn contains(text: &str, query: &str, finder: Option<&Finder<'_>>, folded: &mut String) -> bool {
    if !text.is_ascii() {
        return text.to_lowercase().contains(query);
    }
    let Some(finder) = finder else { return false };
    let needle = query.as_bytes();
    let text_bytes = text.as_bytes();
    let Some(prefix) = text_bytes.get(..needle.len()) else {
        return false;
    };
    let has = |byte: u8| memchr2(byte, byte.to_ascii_uppercase(), text_bytes).is_some();
    if needle.len() == 1 {
        return has(needle[0]);
    }
    if prefix.eq_ignore_ascii_case(needle) {
        return true;
    }
    // On longer fields a missing edge byte can rule out the copy and search.
    if text.len() > 128 && (!has(needle[0]) || !has(needle[needle.len() - 1])) {
        return false;
    }
    folded.clear();
    folded.push_str(text);
    folded.make_ascii_lowercase();
    finder.find(folded.as_bytes()).is_some()
}
