//! A derived lookup for append-only transcript identities. The accepted row
//! remains the authority; fingerprints only select a possible first match.
use super::MAX_LIVE_ENTRIES;
use crate::{model::ids::ToolId, thread::Entry};
use std::{collections::HashMap, hash::BuildHasher as _};

const INDEX_THRESHOLD: usize = 64;

/// Derived lookup for a single append-only sequence of tool identities.
/// Start with a fresh index when replacing, truncating or reordering rows.
/// Feed every appended tool once the index is initialized. The row's exact
/// identity, not its fingerprint, determines the first matching entry.
#[derive(Clone, Default)]
pub struct ToolRows {
    // One first row per fingerprint, not another copy of provider IDs.
    index: Option<HashMap<u64, usize>>,
}

impl ToolRows {
    pub fn find(&mut self, entries: &[Entry], id: &ToolId) -> Option<usize> {
        // Restored and live transcripts share the 20,000-row ceiling. Do
        // not construct an index for a larger, unadmitted synthetic state.
        if entries.len() > MAX_LIVE_ENTRIES
            || (entries.len() < INDEX_THRESHOLD && self.index.is_none())
        {
            return first_match(entries, id);
        }
        let index = self.index.get_or_insert_with(|| {
            let mut index = HashMap::new();
            for (row, entry) in entries.iter().enumerate() {
                if let Entry::Tool(call) = entry {
                    insert_first(&mut index, &call.id, row);
                }
            }
            index
        });
        let row = *index.get(&index.hasher().hash_one(id))?;
        resolve_candidate(entries, id, row)
    }

    pub fn appended(&mut self, id: &ToolId, row: usize) {
        if let Some(index) = &mut self.index
            && row < MAX_LIVE_ENTRIES
        {
            insert_first(index, id, row);
        }
    }
}

fn insert_first(index: &mut HashMap<u64, usize>, id: &ToolId, row: usize) {
    let fingerprint = index.hasher().hash_one(id);
    index.entry(fingerprint).or_insert(row);
}

fn first_match(entries: &[Entry], id: &ToolId) -> Option<usize> {
    entries
        .iter()
        .position(|entry| matches!(entry, Entry::Tool(call) if &call.id == id))
}

fn resolve_candidate(entries: &[Entry], id: &ToolId, row: usize) -> Option<usize> {
    if matches!(entries.get(row), Some(Entry::Tool(call)) if &call.id == id) {
        return Some(row);
    }
    // Another ID can have the same fingerprint. Never use a hash match
    // as identity, and preserve the reducer's first occurrence rule.
    first_match(entries, id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::tools::ToolRecord;

    #[test]
    fn a_colliding_fingerprint_resolves_only_the_first_exact_id() {
        let entries = [
            Entry::Tool(ToolRecord::new("other", "collision candidate")),
            Entry::Tool(ToolRecord::new("wanted", "first")),
            Entry::Tool(ToolRecord::new("wanted", "duplicate")),
        ];
        assert_eq!(resolve_candidate(&entries, &"wanted".into(), 0), Some(1));
        assert_eq!(resolve_candidate(&entries, &"missing".into(), 0), None);
        assert_eq!(resolve_candidate(&entries, &"other".into(), 0), Some(0));
    }
}
