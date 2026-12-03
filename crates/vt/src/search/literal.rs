//! Streaming literal matching across grid scalars and line boundaries.
use super::{SearchMatch, SearchOptions, SearchPoint};
use std::collections::{HashMap, VecDeque};

pub(super) struct Literal {
    query: Vec<char>,
    prefix: Vec<usize>,
    positions: VecDeque<(SearchPoint, bool, bool)>,
    matched: usize,
    fold: Fold,
    previous_word: bool,
    pending: Option<(SearchMatch, bool)>,
}

impl Literal {
    pub(super) fn new(mut query: Vec<char>, case_sensitive: bool) -> Self {
        let mut fold = Fold::default();
        if !case_sensitive {
            for scalar in &mut query {
                *scalar = fold.scalar(*scalar);
            }
        }
        let mut prefix = vec![0; query.len()];
        for i in 1..query.len() {
            let mut j = prefix[i - 1];
            while j > 0 && query[i] != query[j] {
                j = prefix[j - 1];
            }
            if query[i] == query[j] {
                j += 1;
            }
            prefix[i] = j;
        }
        Self {
            query,
            prefix,
            positions: VecDeque::new(),
            matched: 0,
            fold,
            previous_word: false,
            pending: None,
        }
    }

    pub(super) fn reset(&mut self) {
        self.positions.clear();
        self.matched = 0;
        self.previous_word = false;
        self.pending = None;
    }

    pub(super) fn crosses_hard_breaks(&self) -> bool {
        self.query.contains(&'\n')
    }

    pub(super) fn at_boundary(&self) -> bool {
        self.matched == 0 && self.pending.is_none()
    }

    pub(super) fn finish(&mut self) -> Option<SearchMatch> {
        self.pending
            .take()
            .and_then(|(found, word)| word.then_some(found))
    }

    pub(super) fn advance(
        &mut self,
        scalar: char,
        point: SearchPoint,
        options: SearchOptions,
    ) -> Option<SearchMatch> {
        let word = options.whole_word && regex_syntax::is_word_character(scalar);
        let confirmed = self
            .pending
            .take()
            .and_then(|(found, end_word)| (end_word != word).then_some(found));
        let previous_word = std::mem::replace(&mut self.previous_word, word);
        let scalar = if options.case_sensitive {
            scalar
        } else {
            self.fold.scalar(scalar)
        };
        while self.matched > 0 && scalar != self.query[self.matched] {
            self.matched = self.prefix[self.matched - 1];
        }
        if scalar != self.query[self.matched] {
            return confirmed;
        }
        self.matched += 1;

        // Every scalar in a complete match extended a prefix when it arrived.
        // Saving only those positions still puts the entire match in the deque.
        if self.positions.len() == self.query.len() {
            self.positions.pop_front();
        }
        self.positions.push_back((point, previous_word, word));
        if self.matched != self.query.len() {
            return confirmed;
        }
        self.matched = self.prefix[self.matched - 1];
        let (start, preceding, first_word) = *self.positions.front().unwrap();
        let found = SearchMatch { start, end: point };
        if !options.whole_word {
            return Some(found);
        }
        if preceding != first_word {
            self.pending = Some((found, word));
        }
        confirmed
    }
}

#[derive(Default)]
struct Fold {
    cache: HashMap<char, char>,
}

impl Fold {
    fn scalar(&mut self, c: char) -> char {
        // The least scalar in an ASCII letter's simple fold class is its uppercase form.
        if c.is_ascii() {
            return c.to_ascii_uppercase();
        }
        if let Some(folded) = self.cache.get(&c) {
            return *folded;
        }
        let mut class =
            regex_syntax::hir::ClassUnicode::new([regex_syntax::hir::ClassUnicodeRange::new(c, c)]);
        class
            .try_case_fold_simple()
            .expect("Unicode case tables are enabled");
        let folded = class.iter().next().map_or(c, |range| range.start());
        if self.cache.len() >= 4096 {
            self.cache.clear();
        }
        self.cache.insert(c, folded);
        folded
    }
}
