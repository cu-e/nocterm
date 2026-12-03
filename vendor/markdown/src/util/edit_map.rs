//! Deal with several changes in events, batching them together.
//!
//! Preferably, changes should be kept to a minimum.
//! Sometimes, it’s needed to change the list of events, because parsing can be
//! messy, and it helps to expose a cleaner interface of events to the compiler
//! and other users.
//! It can also help to merge many adjacent similar events.
//! And, in other cases, it’s needed to parse subcontent: pass some events
//! through another tokenizer and inject the result.

use crate::event::{Event, Kind, Name, Point};
use alloc::{vec, vec::Vec};

/// Shift `previous` and `next` links according to `jumps`.
///
/// This fixes links in case there are events removed or added between them.
fn shift_links(events: &mut [Event], jumps: &[(usize, usize, usize)]) {
    let mut jump_index = 0;
    let mut index = 0;
    let mut add = 0;
    let mut rm = 0;

    while index < events.len() {
        let rm_curr = rm;

        while jump_index < jumps.len() && jumps[jump_index].0 <= index {
            add = jumps[jump_index].2;
            rm = jumps[jump_index].1;
            jump_index += 1;
        }

        // Ignore items that will be removed.
        if rm > rm_curr {
            index += rm - rm_curr;
        } else {
            if let Some(link) = &events[index].link {
                if let Some(next) = link.next {
                    events[next].link.as_mut().unwrap().previous = Some(index + add - rm);

                    while jump_index < jumps.len() && jumps[jump_index].0 <= next {
                        add = jumps[jump_index].2;
                        rm = jumps[jump_index].1;
                        jump_index += 1;
                    }

                    events[index].link.as_mut().unwrap().next = Some(next + add - rm);
                    index = next;
                    continue;
                }
            }

            index += 1;
        }
    }
}

// Nocterm: collect edits without scanning the entire batch for every event.
#[derive(Debug)]
struct Edit {
    at: usize,
    remove: usize,
    add: Vec<Event>,
    before: bool,
}

impl Edit {
    fn merge(&mut self, next: &mut Self) {
        self.remove += next.remove;
        if next.before {
            next.add.append(&mut self.add);
            core::mem::swap(&mut self.add, &mut next.add);
        } else {
            self.add.append(&mut next.add);
        }
    }
}

/// Tracks a bunch of edits.
#[derive(Debug)]
pub struct EditMap {
    edits: Vec<Edit>,
}

impl EditMap {
    /// Create a new edit map.
    pub fn new() -> Self {
        Self { edits: vec![] }
    }

    /// Create an edit: a remove and/or add at a certain place.
    pub fn add(&mut self, index: usize, remove: usize, add: Vec<Event>) {
        self.push(index, remove, add, false);
    }

    /// Create an edit: but insert `add` before existing additions.
    pub fn add_before(&mut self, index: usize, remove: usize, add: Vec<Event>) {
        self.push(index, remove, add, true);
    }

    fn push(&mut self, at: usize, remove: usize, add: Vec<Event>, before: bool) {
        if remove != 0 || !add.is_empty() {
            self.edits.push(Edit {
                at,
                remove,
                add,
                before,
            });
        }
    }

    /// Done, change the events.
    pub fn consume(&mut self, events: &mut Vec<Event>) {
        if self.edits.is_empty() {
            return;
        }

        // Keep submission order at each offset when combining prepends and appends.
        self.edits.sort_by_key(|edit| edit.at);
        self.edits.dedup_by(|next, merged| {
            if next.at == merged.at {
                merged.merge(next);
                true
            } else {
                false
            }
        });

        if self.edits.len() == 1 {
            let edit = self.edits.pop().unwrap();
            shift_links(events, &[(edit.at, edit.remove, edit.add.len())]);
            drop(events.splice(edit.at..edit.at + edit.remove, edit.add));
            return;
        }

        let mut jumps = Vec::with_capacity(self.edits.len());
        let mut added = 0;
        let mut removed = 0;
        let mut headroom = 0;
        for edit in &self.edits {
            added += edit.add.len();
            removed += edit.remove;
            jumps.push((edit.at, removed, added));
            headroom = headroom.max(added.saturating_sub(removed));
        }
        shift_links(events, &jumps);
        drop(jumps);

        let final_len = events.len() + added - removed;
        if added == 0 {
            self.remove_events(events);
        } else if headroom <= events.capacity() - events.len() {
            self.reuse_events(events, final_len, headroom);
        } else {
            self.replace_events(events, final_len);
        }
    }

    fn remove_events(&mut self, events: &mut Vec<Event>) {
        let mut edits = self.edits.drain(..).peekable();
        let mut index = 0;
        let mut remove_until = 0;
        events.retain(|_| {
            if edits.peek().map_or(false, |edit| edit.at == index) {
                let edit = edits.next().unwrap();
                remove_until = edit.at + edit.remove;
            }
            let keep = index >= remove_until;
            index += 1;
            keep
        });
    }

    fn reuse_events(&mut self, events: &mut Vec<Event>, final_len: usize, headroom: usize) {
        // Moving the original events up by the largest prefix growth keeps
        // every unread event at or ahead of the write cursor. Fillers are
        // overwritten or truncated before the events go back to the parser.
        events.resize_with(events.len() + headroom, || Event {
            kind: Kind::Enter,
            name: Name::Data,
            point: Point {
                line: 1,
                column: 1,
                index: 0,
                vs: 0,
            },
            link: None,
        });
        events.rotate_right(headroom);
        let mut read = headroom;
        let mut write = 0;
        for edit in self.edits.drain(..) {
            while read < headroom + edit.at {
                if read != write {
                    events.swap(read, write);
                }
                read += 1;
                write += 1;
            }
            read += edit.remove;
            for event in edit.add {
                events[write] = event;
                write += 1;
            }
        }
        while read < events.len() {
            if read != write {
                events.swap(read, write);
            }
            read += 1;
            write += 1;
        }
        debug_assert_eq!(write, final_len);
        events.truncate(final_len);
    }

    fn replace_events(&mut self, events: &mut Vec<Event>, final_len: usize) {
        let mut result = Vec::with_capacity(final_len);
        let mut original = core::mem::take(events).into_iter();
        let mut consumed = 0;
        for mut edit in self.edits.drain(..) {
            result.extend(original.by_ref().take(edit.at - consumed));
            if edit.remove > 0 {
                let _ = original.nth(edit.remove - 1);
            }
            result.append(&mut edit.add);
            consumed = edit.at + edit.remove;
        }
        result.extend(original);
        *events = result;
    }
}

#[cfg(test)]
mod tests;
