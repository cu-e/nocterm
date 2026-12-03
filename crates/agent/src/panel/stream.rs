//! Display-only reveal visits changed rows and the live backlog, never the whole history.
use nocterm_ai::thread::Entry;
use std::{
    collections::{HashMap, HashSet},
    time::Duration,
};

pub(super) const REVEAL_INTERVAL: Duration = Duration::from_millis(16);

fn advance_prefix(text: &str, mut end: usize, intervals: u128) -> usize {
    // Only the newest prefix is published when several animation steps are due.
    for _ in 0..intervals {
        if end == text.len() {
            break;
        }
        let remaining = text.len() - end;
        end += remaining.div_ceil(6).max(12).min(remaining);
        while !text.is_char_boundary(end) {
            end += 1;
        }
    }
    end
}

#[derive(Default)]
pub(super) struct StreamReveal {
    bytes: HashMap<usize, usize>,
    backlog: HashSet<usize>,
    known_rows: Option<usize>,
}
impl StreamReveal {
    pub(super) fn observe(
        &mut self,
        entries: &[Entry],
        dirty: &[usize],
        live: bool,
        reduced: bool,
    ) -> Vec<usize> {
        let Some(known) = self.known_rows else {
            self.known_rows = Some(entries.len());
            return Vec::new();
        };
        self.known_rows = Some(entries.len());
        let mut changed = Vec::new();
        for &index in dirty {
            let Some(Entry::Agent(text)) = entries.get(index) else {
                self.bytes.remove(&index);
                self.backlog.remove(&index);
                continue;
            };
            let shown = self
                .bytes
                .entry(index)
                .or_insert(if index < known || !live || reduced {
                    text.len()
                } else {
                    0
                });
            if *shown > text.len() {
                *shown = text.len();
            }
            while !text.is_char_boundary(*shown) {
                *shown -= 1;
            }
            if *shown < text.len() {
                self.backlog.insert(index);
            }
        }
        if reduced {
            for index in self.backlog.drain() {
                if let Some(Entry::Agent(text)) = entries.get(index) {
                    self.bytes.insert(index, text.len());
                    changed.push(index);
                }
            }
        }
        changed
    }
    pub(super) fn advance(
        &mut self,
        entries: &[Entry],
        reduced: bool,
        elapsed: Duration,
    ) -> Vec<usize> {
        let intervals = (elapsed.as_nanos() / REVEAL_INTERVAL.as_nanos()).max(1);
        let mut changed = Vec::with_capacity(self.backlog.len());
        self.backlog.retain(|&index| {
            let Some(Entry::Agent(text)) = entries.get(index) else {
                return false;
            };
            let shown = self
                .bytes
                .get_mut(&index)
                .expect("backlog owns reveal position");
            let end = if reduced {
                text.len()
            } else {
                advance_prefix(text, (*shown).min(text.len()), intervals)
            };
            if end != *shown {
                *shown = end;
                changed.push(index);
            }
            end < text.len()
        });
        changed
    }
    pub(super) fn slice<'a>(&self, index: usize, text: &'a str) -> &'a str {
        let mut end = self
            .bytes
            .get(&index)
            .copied()
            .unwrap_or(text.len())
            .min(text.len());
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        &text[..end]
    }
    pub(super) fn text(&self, index: usize, text: &str) -> String {
        self.slice(index, text).to_owned()
    }
    pub(super) fn pending(&self) -> bool {
        !self.backlog.is_empty()
    }
    #[cfg(test)]
    pub(super) fn backlog_len(&self) -> usize {
        self.backlog.len()
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn unicode_backlog_visits_only_dirty_rows_and_advances_only_on_ticks() {
        let mut reveal = StreamReveal::default();
        let mut entries = (0..2000)
            .map(|_| Entry::Agent("historical".into()))
            .collect::<Vec<_>>();
        reveal.observe(&entries, &[], false, false);
        entries.push(Entry::Agent("Привет 👨‍👩‍👧‍👦 世界!".repeat(200)));
        let Entry::Agent(full) = &entries[2000] else {
            unreachable!()
        };
        reveal.observe(&entries, &[2000], true, false);
        assert_eq!(reveal.backlog_len(), 1);
        let initial = reveal.text(2000, full);
        for _ in 0..5000 {
            reveal.observe(&entries, &[], false, false);
            assert!(reveal.pending());
        }
        assert_eq!(reveal.text(2000, full), initial);
        reveal.advance(&entries, false, REVEAL_INTERVAL);
        assert!(!reveal.text(2000, full).is_empty());
        assert!(reveal.text(2000, full).len() < full.len());
        for _ in 0..100 {
            reveal.advance(&entries, false, REVEAL_INTERVAL);
        }
        assert_eq!(reveal.text(2000, full), *full);
    }

    #[test]
    fn a_late_tick_publishes_only_the_latest_due_unicode_prefix() {
        let full = "Ответ 👨‍👩‍👧‍👦 世界!\n".repeat(160);
        let entries = [Entry::Agent(full.clone())];
        let mut on_time = StreamReveal::default();
        let mut delayed = StreamReveal::default();
        for reveal in [&mut on_time, &mut delayed] {
            reveal.observe(&[], &[], false, false);
            reveal.observe(&entries, &[0], true, false);
        }

        for _ in 0..7 {
            assert_eq!(on_time.advance(&entries, false, REVEAL_INTERVAL), [0]);
        }
        assert_eq!(delayed.advance(&entries, false, REVEAL_INTERVAL * 7), [0]);
        assert_eq!(delayed.slice(0, &full), on_time.slice(0, &full));
        assert!(delayed.slice(0, &full).len() < full.len());
        assert_eq!(delayed.advance(&entries, false, Duration::MAX), [0]);
        assert_eq!(delayed.slice(0, &full), full);
        assert!(delayed.advance(&entries, false, REVEAL_INTERVAL).is_empty());
    }
    #[test]
    fn historical_and_reduced_motion_text_is_immediate() {
        let mut reveal = StreamReveal::default();
        let mut entries = vec![Entry::Agent("old".into())];
        reveal.observe(&entries, &[], true, false);
        assert_eq!(reveal.text(0, "old"), "old");
        entries.push(Entry::Agent("new".into()));
        reveal.observe(&entries, &[1], true, true);
        assert!(!reveal.pending());
        assert_eq!(reveal.text(1, "new"), "new");
    }
}
