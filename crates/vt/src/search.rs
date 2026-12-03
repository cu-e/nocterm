//! Cancellable grid search. Literal matching streams; regex work uses bounded batches.
use crate::Emulator;
use alacritty_terminal::{
    grid::Dimensions as _,
    index::{Column, Line},
    term::cell::Flags,
};
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

mod literal;
mod navigation;
mod regex_line;
mod retained;
use literal::Literal;
pub use navigation::SearchNavigation;
use navigation::Summary;
use regex_line::LogicalLine;
pub use retained::CompletedSearch;
use retained::HistoryPrefix;

/// Maximum query length in Unicode scalar values.
pub const MAX_SEARCH_QUERY: usize = 2_048;
/// Regexes operate on complete logical lines, joining soft wraps only.
pub const MAX_REGEX_LINE_BYTES: usize = 64 * 1024;
/// Maximum entries in the 128 KiB navigation span, excluding the saved endpoints.
pub const MAX_NAVIGATION_MATCHES: usize = 8_192;
// Live cells keep at most 64 combining scalars. A hard break sorts after them.
const HARD_BREAK_PART: u16 = u16::MAX;
const MAX_REGEX_BATCH_BYTES: usize = 64 * 1024;
const MAX_REGEX_COMPILED_BYTES: usize = 256 * 1024;
const MAX_REGEX_WORK_TIME: Duration = Duration::from_millis(250);

/// Why a bounded search could not produce a result.
#[derive(Clone, Debug, PartialEq, thiserror::Error)]
pub enum SearchError {
    #[error("Search is limited to {max} characters.")]
    QueryTooLong { max: usize },
    #[error("Enter text to search.")]
    EmptyQuery,
    #[error("Invalid or oversized regular expression: {0}")]
    InvalidRegex(#[source] regex::Error),
    #[error("Search was cancelled.")]
    Cancelled,
    #[error("Regular expression exceeded the search work budget. Simplify the pattern.")]
    WorkBudgetExceeded,
    #[error(
        "Regular expression search is limited to {max} bytes per logical line. Use literal mode for longer lines."
    )]
    LogicalLineTooLong { max: usize },
    #[error("Unexpected regular expression work.")]
    UnexpectedRegexWork,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchOptions {
    pub regex: bool,
    pub case_sensitive: bool,
    pub whole_word: bool,
}
impl Default for SearchOptions {
    fn default() -> Self {
        Self {
            regex: false,
            case_sensitive: true,
            whole_word: false,
        }
    }
}
/// Grid position, including a combining-scalar offset on the cell.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct SearchPoint {
    pub line: i32,
    pub column: u16,
    pub(crate) part: u16,
}
/// Search origin remembered on the emulator that produced it.
#[derive(Clone, Copy, Debug)]
pub struct SearchAnchor {
    point: SearchPoint,
    history: Option<(u64, u64)>,
}
impl SearchAnchor {
    pub(crate) fn new(point: SearchPoint, layout: u64, scroll: u64) -> Self {
        Self {
            point,
            history: (point.line < 0).then_some((layout, scroll)),
        }
    }

    pub(crate) fn resolve(self, layout: u64, scroll: u64, top: i32) -> Option<SearchPoint> {
        let Some((saved_layout, saved_scroll)) = self.history else {
            return Some(self.point);
        };
        if layout != saved_layout {
            return None;
        }
        let rows = i32::try_from(scroll.wrapping_sub(saved_scroll)).ok()?;
        let line = self.point.line.checked_sub(rows)?;
        (line >= top).then_some(SearchPoint { line, ..self.point })
    }
}
/// Inclusive cell range; search never replaces the user selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SearchMatch {
    pub start: SearchPoint,
    pub end: SearchPoint,
}
impl SearchMatch {
    fn translated(self, shift: i32) -> Self {
        let translate = |point: SearchPoint| SearchPoint {
            line: point.line - shift,
            ..point
        };
        Self {
            start: translate(self.start),
            end: translate(self.end),
        }
    }
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SearchDirection {
    Next,
    Previous,
    Stay,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SearchResult {
    pub active: Option<SearchMatch>,
    pub ordinal: u64,
    pub count: u64,
}
#[derive(Debug, PartialEq)]
pub enum SearchProgress {
    Searching,
    Invalidated,
    Complete(SearchResult),
    Failed(SearchError),
    /// Run this bounded work on a background executor, then call accept_work.
    Work(RegexWork),
}
#[derive(Debug)]
pub struct RegexWork {
    regex: Arc<regex::Regex>,
    lines: Vec<LogicalLine>,
    generation: u64,
    direction: SearchDirection,
    anchor: Option<SearchPoint>,
    cancelled: Arc<AtomicBool>,
    summary: Summary,
}
impl PartialEq for RegexWork {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.regex, &other.regex)
            && self.lines == other.lines
            && self.generation == other.generation
            && self.direction == other.direction
            && self.anchor == other.anchor
            && self.summary == other.summary
    }
}
impl Eq for RegexWork {}
#[derive(Debug)]
pub struct SearchBatch {
    generation: u64,
    cancelled: Arc<AtomicBool>,
    summary: Summary,
}
impl RegexWork {
    fn check_budget(&self, started: Instant) -> Result<(), SearchError> {
        if self.cancelled.load(Ordering::Relaxed) {
            return Err(SearchError::Cancelled);
        }
        if started.elapsed() > MAX_REGEX_WORK_TIME {
            return Err(SearchError::WorkBudgetExceeded);
        }
        Ok(())
    }
    /// No terminal state is accessed here. Only a bounded navigation list may be retained.
    pub fn run(mut self) -> Result<SearchBatch, SearchError> {
        let started = Instant::now();
        let mut summary = std::mem::take(&mut self.summary);
        // The check after each line also guards entry to the next line.
        self.check_budget(started)?;
        for line in &self.lines {
            for found in self.regex.find_iter(line.text()) {
                self.check_budget(started)?;
                if let Some(found) = line.range(found.range()) {
                    summary.record(found, self.direction, self.anchor);
                }
            }
            self.check_budget(started)?;
        }
        Ok(SearchBatch {
            generation: self.generation,
            cancelled: self.cancelled,
            summary,
        })
    }
}
#[derive(Clone, Copy)]
struct Cursor {
    shift: i32,
    line: i32,
    end_line: i32,
    column: usize,
    part: u16,
    trim: Option<usize>,
    end_column: usize,
    wrapped: bool,
}
enum Tick {
    Inspection,
    Scalar(char, SearchPoint),
    HardBreak(SearchPoint),
    End,
}
impl Cursor {
    fn new(e: &Emulator) -> Self {
        Self {
            shift: 0,
            line: e.search_grid().topmost_line().0,
            end_line: e.search_grid().bottommost_line().0,
            column: 0,
            part: 0,
            trim: None,
            end_column: 0,
            wrapped: false,
        }
    }
    fn tick(&mut self, e: &Emulator) -> Tick {
        if self.line > self.end_line {
            return Tick::End;
        }
        let grid = e.search_grid();
        let row = &grid[Line(self.line - self.shift)];
        if self.trim.is_none() {
            self.wrapped = row[Column(grid.columns() - 1)]
                .flags
                .contains(Flags::WRAPLINE);
            self.trim = Some(if self.wrapped {
                grid.columns()
            } else {
                row.occupied_end()
            });
        }
        if self.column == 0 && self.part == 0 {
            let trim = self.trim.unwrap();
            if !self.wrapped && trim > 0 {
                let cell = &row[Column(trim - 1)];
                if cell.c == ' ' && cell.zerowidth().is_none_or(|s| s.is_empty()) {
                    self.trim = Some(trim - 1);
                    return Tick::Inspection;
                }
            }
            self.end_column = trim;
        }
        if self.column >= self.end_column {
            let point = SearchPoint {
                line: self.line,
                column: self.end_column.min(grid.columns() - 1) as u16,
                part: HARD_BREAK_PART,
            };
            let wrapped = self.wrapped;
            self.line += 1;
            self.column = 0;
            self.part = 0;
            self.trim = None;
            return if wrapped {
                Tick::Inspection
            } else {
                Tick::HardBreak(point)
            };
        }
        let cell = &row[Column(self.column)];
        if cell
            .flags
            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
        {
            self.column += 1;
            self.part = 0;
            return Tick::Inspection;
        }
        let marks = cell.zerowidth().unwrap_or_default();
        debug_assert!(marks.len() < usize::from(HARD_BREAK_PART));
        let scalar = if self.part == 0 {
            Some(cell.c)
        } else {
            marks.get(usize::from(self.part) - 1).copied()
        };
        let point = SearchPoint {
            line: self.line,
            column: self.column as u16,
            part: self.part,
        };
        if usize::from(self.part) >= marks.len() {
            self.column += 1;
            self.part = 0;
        } else {
            self.part += 1;
        }
        scalar.map_or(Tick::Inspection, |scalar| Tick::Scalar(scalar, point))
    }
}
struct RegexState {
    regex: Arc<regex::Regex>,
    line: LogicalLine,
    lines: Vec<LogicalLine>,
    bytes: usize,
    waiting: bool,
}
impl RegexState {
    fn finish_line(&mut self) {
        // Regex results with empty ranges are never selectable.
        if !self.line.text().is_empty() {
            self.bytes += self.line.text().len();
            self.lines.push(std::mem::take(&mut self.line));
        }
    }
}
enum Matcher {
    Literal(Literal),
    Regex(RegexState),
}
/// Retains only the literal query or a bounded batch of complete regex lines.
pub struct SearchScan {
    generation: u64,
    options: SearchOptions,
    cursor: Cursor,
    prefix: HistoryPrefix,
    matcher: Matcher,
    anchor: Option<SearchPoint>,
    direction: SearchDirection,
    summary: Summary,
    target: Option<u64>,
    complete: Option<SearchResult>,
    error: Option<SearchError>,
    cancelled: Arc<AtomicBool>,
}
impl Drop for SearchScan {
    fn drop(&mut self) {
        self.cancelled.store(true, Ordering::Relaxed);
    }
}
impl SearchScan {
    /// Restarts an invalidated scan with the same compiled query and direction.
    /// The caller must have awaited or discarded any outstanding regex work.
    pub fn restart(&mut self, e: &Emulator, anchor: Option<SearchPoint>) {
        let generation = e.search_generation();
        if self.generation == generation {
            return;
        }
        self.generation = generation;
        self.anchor = anchor;
        self.cursor = Cursor::new(e);
        self.prefix = HistoryPrefix::start(self.cursor.line, false);
        self.summary = Summary::default();
        self.target = None;
        self.complete = None;
        self.error = None;
        self.reset_matcher();
    }

    fn reset_matcher(&mut self) {
        match &mut self.matcher {
            Matcher::Literal(state) => state.reset(),
            Matcher::Regex(state) => {
                state.line = LogicalLine::default();
                state.lines.clear();
                state.bytes = 0;
                if std::mem::take(&mut state.waiting) {
                    self.cancelled.store(true, Ordering::Relaxed);
                    self.cancelled = Arc::new(AtomicBool::new(false));
                }
            }
        }
    }

    /// Starts a refresh from a retained primary-history prefix for the same query.
    /// Pass the selected position resolved in the current grid, if still available.
    /// Returns false when the surviving prefix or selection requires a new scan.
    pub fn refresh_retained(&mut self, e: &Emulator, anchor: Option<SearchPoint>) -> bool {
        if self.error.is_some() || matches!(&self.matcher, Matcher::Regex(state) if state.waiting) {
            return false;
        }
        let HistoryPrefix::Saved(prefix) = &mut self.prefix else {
            return false;
        };
        let Some((cursor, selected)) = prefix.resume(e, &mut self.summary.navigation, anchor)
        else {
            return false;
        };
        self.summary.best = selected;
        self.cursor = cursor;
        self.generation = e.search_generation();
        self.direction = SearchDirection::Stay;
        self.anchor = anchor.map(|point| SearchPoint {
            line: point.line + cursor.shift,
            ..point
        });
        self.complete = None;
        self.reset_matcher();
        true
    }

    fn checkpoint(&mut self, e: &Emulator) -> Option<SearchProgress> {
        if !self.prefix.can_checkpoint(self.cursor) || self.cursor.wrapped {
            return None;
        }
        match &self.matcher {
            Matcher::Literal(state) if !state.at_boundary() => return None,
            Matcher::Regex(state) if !state.line.text().is_empty() => return None,
            _ => (),
        }
        if let Some(work) = self.work() {
            return Some(work);
        }
        let without_hard_breaks = match &self.matcher {
            Matcher::Literal(state) => !state.crosses_hard_breaks(),
            Matcher::Regex(_) => true,
        };
        self.prefix.checkpoint(
            e,
            self.cursor,
            self.summary.navigation.checkpoint(),
            without_hard_breaks,
        );
        None
    }

    /// A complete result belongs to the current grid version.
    pub fn is_complete_for(&self, e: &Emulator) -> bool {
        self.complete.is_some() && self.generation == e.search_generation()
    }

    /// Looks up a cached ordinal in the current completed grid version.
    pub fn navigation_match(&self, e: &Emulator, ordinal: u64) -> Option<SearchMatch> {
        if !self.is_complete_for(e) {
            return None;
        }
        self.summary
            .navigation
            .get(ordinal)
            .map(|found| found.translated(self.cursor.shift))
    }

    /// Preserves navigation after completion and retains the matcher only with a history checkpoint.
    pub fn into_completed(self) -> Option<CompletedSearch> {
        CompletedSearch::capture(self)
    }

    /// Moves out the retained span and endpoints of a finished search with matches.
    pub fn take_navigation(&mut self) -> Option<SearchNavigation> {
        self.complete?;
        self.prefix = HistoryPrefix::Unavailable;
        (self.summary.navigation.count() > 0).then(|| {
            let mut navigation = std::mem::take(&mut self.summary.navigation);
            navigation.translate(self.cursor.shift);
            navigation
        })
    }

    pub fn provisional(&self) -> Option<SearchMatch> {
        if self.direction == SearchDirection::Previous || self.target.is_some() {
            None
        } else {
            self.summary
                .best
                .map(|(found, _)| found.translated(self.cursor.shift))
        }
    }
    /// Rebuilds the navigation span around a known one-based match ordinal.
    /// Use an ordinal from the current search and grid version. The anchor applies
    /// if the grid changes before completion.
    pub fn navigate(
        e: &Emulator,
        query: &str,
        options: SearchOptions,
        direction: SearchDirection,
        anchor: Option<SearchPoint>,
        ordinal: u64,
    ) -> Result<Self, SearchError> {
        Self::new(e, query, options, direction, anchor, Some(ordinal))
    }

    pub(crate) fn new(
        e: &Emulator,
        query: &str,
        options: SearchOptions,
        direction: SearchDirection,
        anchor: Option<SearchPoint>,
        target: Option<u64>,
    ) -> Result<Self, SearchError> {
        let chars: Vec<_> = query.chars().take(MAX_SEARCH_QUERY + 1).collect();
        if chars.len() > MAX_SEARCH_QUERY {
            return Err(SearchError::QueryTooLong {
                max: MAX_SEARCH_QUERY,
            });
        }
        if chars.is_empty() {
            return Err(SearchError::EmptyQuery);
        }
        let matcher = if options.regex {
            let pattern = if options.whole_word {
                format!(r"\b(?:{query})\b")
            } else {
                query.to_owned()
            };
            let regex = regex::RegexBuilder::new(&pattern)
                .case_insensitive(!options.case_sensitive)
                .size_limit(MAX_REGEX_COMPILED_BYTES)
                .dfa_size_limit(MAX_REGEX_COMPILED_BYTES)
                .build()
                .map_err(SearchError::InvalidRegex)?;
            Matcher::Regex(RegexState {
                regex: Arc::new(regex),
                line: LogicalLine::default(),
                lines: Vec::new(),
                bytes: 0,
                waiting: false,
            })
        } else {
            Matcher::Literal(Literal::new(chars, options.case_sensitive))
        };
        let cursor = Cursor::new(e);
        Ok(Self {
            generation: e.search_generation(),
            options,
            cursor,
            prefix: HistoryPrefix::start(cursor.line, target.is_some()),
            matcher,
            anchor,
            direction,
            summary: Summary {
                navigation: SearchNavigation::around(target.unwrap_or(1)),
                best: None,
            },
            target,
            complete: None,
            error: None,
            cancelled: Arc::new(AtomicBool::new(false)),
        })
    }
    fn work(&mut self) -> Option<SearchProgress> {
        let Matcher::Regex(state) = &mut self.matcher else {
            return None;
        };
        if state.lines.is_empty() || state.waiting {
            return None;
        }
        state.waiting = true;
        state.bytes = 0;
        Some(SearchProgress::Work(RegexWork {
            regex: state.regex.clone(),
            lines: std::mem::take(&mut state.lines),
            generation: self.generation,
            direction: self.direction,
            anchor: self.anchor,
            cancelled: self.cancelled.clone(),
            summary: self.summary.take_for_work(),
        }))
    }
    pub fn accept_work(
        &mut self,
        e: &Emulator,
        result: Result<SearchBatch, SearchError>,
    ) -> SearchProgress {
        if e.search_generation() != self.generation {
            if self.prefix.has_saved()
                && let Matcher::Regex(state) = &mut self.matcher
                && state.waiting
                && let Ok(batch) = result
                && batch.generation == self.generation
                && Arc::ptr_eq(&batch.cancelled, &self.cancelled)
            {
                self.summary = batch.summary;
                state.waiting = false;
            }
            return SearchProgress::Invalidated;
        }
        let Matcher::Regex(state) = &mut self.matcher else {
            return SearchProgress::Failed(SearchError::UnexpectedRegexWork);
        };
        if let Ok(batch) = &result {
            if batch.generation != self.generation {
                return SearchProgress::Invalidated;
            }
            if !Arc::ptr_eq(&batch.cancelled, &self.cancelled) {
                return SearchProgress::Failed(SearchError::UnexpectedRegexWork);
            }
        }
        if !state.waiting {
            return SearchProgress::Failed(SearchError::UnexpectedRegexWork);
        }
        state.waiting = false;
        match result {
            Ok(batch) => self.summary = batch.summary,
            Err(error) => {
                self.error = Some(error.clone());
                return SearchProgress::Failed(error);
            }
        }
        SearchProgress::Searching
    }
    /// Visits at most budget grid inspections or Unicode scalars on this thread.
    pub fn step(&mut self, e: &Emulator, budget: usize) -> SearchProgress {
        if e.search_generation() != self.generation {
            return SearchProgress::Invalidated;
        }
        if let Some(error) = &self.error {
            return SearchProgress::Failed(error.clone());
        }
        if let Some(result) = self.complete {
            return SearchProgress::Complete(result);
        }
        if matches!(&self.matcher,Matcher::Regex(state) if state.waiting) {
            return SearchProgress::Searching;
        }
        for _ in 0..budget {
            if self.cursor.line == self.cursor.shift
                && self.cursor.trim.is_none()
                && let Some(work) = self.checkpoint(e)
            {
                return work;
            }
            if matches!(&self.matcher,Matcher::Regex(state) if !state.lines.is_empty() && state.bytes+state.line.text().len()>=MAX_REGEX_BATCH_BYTES)
                && let Some(work) = self.work()
            {
                return work;
            }
            let (scalar, point) = match self.cursor.tick(e) {
                Tick::Inspection => continue,
                Tick::End => {
                    if let Matcher::Regex(state) = &mut self.matcher {
                        state.finish_line();
                    }
                    if let Some(work) = self.work() {
                        return work;
                    }
                    if let Matcher::Literal(state) = &mut self.matcher
                        && let Some(found) = state.finish()
                    {
                        self.summary.record(found, self.direction, self.anchor);
                    }
                    let mut result = self.summary.finish(self.direction, self.target);
                    result.active = result
                        .active
                        .map(|found| found.translated(self.cursor.shift));
                    self.complete = Some(result);
                    return SearchProgress::Complete(result);
                }
                Tick::HardBreak(point) => {
                    self.prefix.hard_break(point.line);
                    ('\n', point)
                }
                Tick::Scalar(scalar, point) => (scalar, point),
            };
            match &mut self.matcher {
                Matcher::Literal(state) => {
                    if let Some(found) = state.advance(scalar, point, self.options) {
                        self.summary.record(found, self.direction, self.anchor);
                    }
                }
                Matcher::Regex(state) => {
                    if point.part == HARD_BREAK_PART {
                        state.finish_line();
                    } else {
                        if state.line.text().len() + scalar.len_utf8() > MAX_REGEX_LINE_BYTES {
                            let error = SearchError::LogicalLineTooLong {
                                max: MAX_REGEX_LINE_BYTES,
                            };
                            self.error = Some(error.clone());
                            return SearchProgress::Failed(error);
                        }
                        state.line.push(scalar, point);
                    }
                }
            }
        }
        self.work().unwrap_or(SearchProgress::Searching)
    }
}

#[cfg(test)]
mod tests;
