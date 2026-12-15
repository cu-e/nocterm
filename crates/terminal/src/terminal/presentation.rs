//! Screen, search, synchronized updates and presentation revisions.
use super::*;

pub(super) struct TerminalScreen {
    emulator: Emulator,
    display_revision: u64,
    find: FindState,
    find_task: Option<Task<()>>,
    program_title: Option<String>,
    sync_timer: Option<Task<()>>,
    completed_scan: Option<nocterm_vt::CompletedSearch>,
}
impl TerminalScreen {
    pub(super) fn new(options: EmulatorOptions, graphics: bool) -> Self {
        Self {
            emulator: Emulator::new(TermSize::default(), options).with_graphics(graphics),
            display_revision: 0,
            find: FindState::default(),
            find_task: None,
            program_title: None,
            sync_timer: None,
            completed_scan: None,
        }
    }
    pub(super) fn emulator(&self) -> &Emulator {
        &self.emulator
    }
    pub(super) fn revision(&self) -> u64 {
        self.display_revision
    }
    pub(super) fn title(&self) -> Option<&str> {
        self.program_title.as_deref()
    }
    pub(super) fn set_title(&mut self, title: Option<String>) -> bool {
        if self.program_title == title {
            return false;
        }
        self.program_title = title;
        true
    }
    pub(super) fn apply_options(&mut self, options: EmulatorOptions) -> bool {
        self.emulator.set_options(options)
    }
    pub(super) fn set_palette(&mut self, palette: Palette) {
        self.emulator.set_palette(palette);
    }
    /// Clears the screen the way a new emulator of the current size would be
    /// and paints `bytes` on it, as the host holds the screen right now.
    ///
    /// Scrollback, modes, selection, a running search, a held synchronized
    /// update and the program's title are discarded; the emulator's change
    /// counters keep counting forward, so caches keyed by them miss. Of what
    /// the picture provokes only a title survives: a snapshot asks no
    /// questions, rings no bell and writes no clipboard. Returns what the host
    /// must do.
    pub(super) fn restore(&mut self, bytes: &[u8]) -> Vec<Effect> {
        self.emulator.reset();
        self.find_task = None;
        self.completed_scan = None;
        self.find.searching = false;
        self.find.confirmed = false;
        self.find.result = SearchResult::default();
        self.find.anchor = None;
        self.sync_timer = None;
        self.program_title = None;
        self.emulator
            .advance(bytes)
            .into_iter()
            .filter(|effect| matches!(effect, Effect::Title(_)))
            .collect()
    }
    pub(super) fn advance(&mut self, bytes: &[u8]) -> Vec<Effect> {
        self.emulator.advance(bytes)
    }
    pub(super) fn resize(&mut self, size: TermSize) -> bool {
        if size == self.emulator.size() {
            return false;
        }
        self.emulator.resize(size);
        true
    }
    pub(super) fn stop_sync(&mut self) {
        self.sync_timer = None;
    }
    pub(super) fn emit_output(&mut self, cx: &mut Context<Terminal>) {
        self.display_revision = self.display_revision.wrapping_add(1);
        cx.emit(TerminalEvent::Output);
    }
    pub(super) fn scroll(&mut self, scroll: Scroll, cx: &mut Context<Terminal>) {
        if self.emulator.scroll(scroll) {
            self.emit_output(cx);
        }
    }
    pub(super) fn prepare_input(&mut self, cx: &mut Context<Terminal>) {
        if self.emulator.prepare_input() {
            self.emit_output(cx);
        }
    }
    pub(super) fn complete_native_paste(&mut self, cx: &mut Context<Terminal>) {
        self.emulator.scroll(Scroll::Bottom);
        self.emulator.clear_selection();
        self.emit_output(cx);
    }

    pub(super) fn select_all(&mut self, cx: &mut Context<Terminal>) {
        self.emulator.select_all();
        self.emit_output(cx);
    }
    pub(super) fn clear_selection(&mut self, cx: &mut Context<Terminal>) {
        self.emulator.clear_selection();
        self.emit_output(cx);
    }
    pub(super) fn begin_selection(
        &mut self,
        kind: nocterm_vt::SelectionKind,
        at: nocterm_vt::CellPoint,
        side: nocterm_vt::Side,
        cx: &mut Context<Terminal>,
    ) {
        self.emulator.start_selection(kind, at, side);
        self.emit_output(cx);
    }
    pub(super) fn extend_selection(
        &mut self,
        at: nocterm_vt::CellPoint,
        side: nocterm_vt::Side,
        scroll: i32,
        cx: &mut Context<Terminal>,
    ) -> bool {
        let scrolled = scroll != 0 && self.emulator.scroll(Scroll::Lines(scroll));
        let selection_changed = self.emulator.update_selection(at, side);
        if scrolled || selection_changed {
            self.emit_output(cx);
        }
        scrolled
    }
    pub(super) fn schedule_sync(&mut self, cx: &mut Context<Terminal>) {
        if self.sync_timer.is_some() {
            return;
        }
        let Some(deadline) = self.emulator.sync_deadline() else {
            return;
        };
        let wait = deadline.saturating_duration_since(Instant::now());
        self.sync_timer = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let _ = this.update(cx, |this, cx| this.finish_sync(cx));
        }));
    }
    pub(super) fn finish_sync(&mut self) -> Option<Vec<Effect>> {
        self.sync_timer = None;
        match self.emulator.sync_deadline() {
            Some(deadline) if deadline <= Instant::now() => Some(self.emulator.finish_sync()),
            _ => None,
        }
    }
}
impl TerminalScreen {
    pub(super) fn find(&self) -> &FindState {
        &self.find
    }

    pub(super) fn begin_find(
        &mut self,
        query: String,
        direction: SearchDirection,
        anchor: Option<SearchPoint>,
        cx: &mut Context<Terminal>,
    ) {
        self.find_task = None;
        self.emulator.clear_search();
        self.find = FindState {
            options: self.find.options,
            query: query
                .chars()
                .take(nocterm_vt::MAX_SEARCH_QUERY + 1)
                .collect(),
            ..Default::default()
        };
        let anchor = anchor.map(|point| self.emulator.search_anchor(point));
        self.scan_find(direction, anchor, None, Duration::ZERO, cx);
    }

    pub(super) fn set_find_options(&mut self, options: SearchOptions, cx: &mut Context<Terminal>) {
        if self.find.options == options {
            return;
        }
        self.find.options = options;
        self.scan_find(
            SearchDirection::Stay,
            self.find.anchor,
            None,
            Duration::ZERO,
            cx,
        );
    }

    pub(super) fn find_next(&mut self, previous: bool, cx: &mut Context<Terminal>) {
        let result = self.find.result;
        let target = self.completed_scan.as_ref().and_then(|scan| {
            if !scan.is_complete_for(&self.emulator) || result.count == 0 {
                return None;
            }
            let ordinal = if previous {
                if result.ordinal == 1 {
                    result.count
                } else {
                    result.ordinal - 1
                }
            } else if result.ordinal == result.count {
                1
            } else {
                result.ordinal + 1
            };
            Some((ordinal, scan.navigation_match(&self.emulator, ordinal)))
        });
        if let Some((ordinal, Some(found))) = target {
            self.find.result.active = Some(found);
            self.find.result.ordinal = ordinal;
            self.find.anchor = Some(self.emulator.search_anchor(found.start));
            self.emulator.show_search_match(found);
            self.emit_output(cx);
            return;
        }
        self.scan_find(
            if previous {
                SearchDirection::Previous
            } else {
                SearchDirection::Next
            },
            self.find.anchor,
            target.map(|(ordinal, _)| ordinal),
            Duration::ZERO,
            cx,
        );
    }

    pub(super) fn clear_find(&mut self, cx: &mut Context<Terminal>) {
        self.completed_scan = None;
        self.find_task = None;
        self.find = FindState {
            options: self.find.options,
            ..Default::default()
        };
        self.emulator.clear_search();
        self.emit_output(cx);
    }

    pub(super) fn refresh_find(&mut self, cx: &mut Context<Terminal>) {
        if self.find.query.is_empty() {
            return;
        }
        // A running task owns its restart throttle. Continuous output must not
        // keep postponing the start of every attempt indefinitely.
        if self.find.searching {
            return;
        }
        self.scan_find(
            SearchDirection::Stay,
            self.find.anchor,
            None,
            Duration::from_millis(100),
            cx,
        );
    }

    fn scan_find(
        &mut self,
        direction: SearchDirection,
        anchor: Option<SearchAnchor>,
        ordinal: Option<u64>,
        delay: Duration,
        cx: &mut Context<Terminal>,
    ) {
        self.find_task = None;
        let previous = self.completed_scan.take();
        let automatic = !delay.is_zero();
        self.find.error = None;
        if !automatic {
            self.find.confirmed = false;
            self.find.result = SearchResult::default();
        }
        self.find.result.active = None;
        self.find.anchor = anchor;
        self.emulator.clear_search();
        if self.find.query.is_empty() {
            self.find.searching = false;
            self.find.anchor = None;
            self.emit_output(cx);
            return;
        }
        let anchor_point = self.resolve_find_anchor(anchor);
        let query = &self.find.query;
        let options = self.find.options;
        let retained = previous
            .filter(|_| automatic)
            .and_then(|completed| completed.into_refresh(&self.emulator, anchor_point));
        let reused = retained.is_some();
        let scan = if let Some(scan) = retained {
            Ok(scan)
        } else if let Some(ordinal) = ordinal {
            nocterm_vt::SearchScan::navigate(
                &self.emulator,
                query,
                options,
                direction,
                anchor_point,
                ordinal,
            )
        } else {
            self.emulator
                .search_with_options(query, options, direction, anchor_point)
        };
        let scan = match scan {
            Ok(scan) => scan,
            Err(error) => {
                self.find.error = Some(error.to_string());
                self.find.confirmed = false;
                self.find.result = SearchResult::default();
                self.find.searching = false;
                self.find.anchor = None;
                self.emit_output(cx);
                return;
            }
        };
        self.find.searching = true;
        self.emit_output(cx);
        self.find_task = Some(
            SearchRun {
                scan: Some(scan),
                anchor,
                reuse_prefix: reused,
                restart: automatic,
                previewed: None,
            }
            .spawn(delay, cx),
        );
    }

    fn resolve_find_anchor(&self, saved: Option<SearchAnchor>) -> Option<SearchPoint> {
        saved.and_then(|anchor| self.emulator.resolve_search_anchor(anchor))
    }

    fn step_find(&mut self, run: &mut SearchRun, cx: &mut Context<Terminal>) -> SearchProgress {
        if run.restart {
            let point = self.resolve_find_anchor(run.anchor);
            if !(run.reuse_prefix && run.scan().refresh_retained(&self.emulator, point)) {
                run.reuse_prefix = false;
                run.scan().restart(&self.emulator, point);
            }
            run.restart = false;
            run.previewed = None;
        }
        let progress = run.scan().step(&self.emulator, 4_096);
        if matches!(progress, SearchProgress::Searching)
            && let Some(found) = run.scan().provisional()
            && run.previewed != Some(found)
        {
            run.previewed = Some(found);
            self.find.result.active = Some(found);
            self.find.anchor = Some(self.emulator.search_anchor(found.start));
            self.emulator.show_search_match(found);
            self.emit_output(cx);
        }
        if let SearchProgress::Failed(error) = &progress {
            self.find.error = Some(error.to_string());
            self.find.confirmed = false;
            self.find.result = SearchResult::default();
            self.find.searching = false;
            self.find.anchor = None;
            self.find_task = None;
            self.emulator.clear_search();
            self.emit_output(cx);
        }
        if let SearchProgress::Complete(result) = progress {
            self.completed_scan = run
                .scan
                .take()
                .and_then(nocterm_vt::SearchScan::into_completed);
            self.find.confirmed = true;
            self.find.result = result;
            self.find.anchor = result
                .active
                .map(|active| self.emulator.search_anchor(active.start));
            self.find.searching = false;
            self.find_task = None;
            if let Some(active) = result.active
                && run.previewed != Some(active)
            {
                self.emulator.show_search_match(active);
            }
            self.emit_output(cx);
        }
        progress
    }
}
struct SearchRun {
    scan: Option<nocterm_vt::SearchScan>,
    reuse_prefix: bool,
    anchor: Option<SearchAnchor>,
    restart: bool,
    previewed: Option<nocterm_vt::SearchMatch>,
}
impl SearchRun {
    fn scan(&mut self) -> &mut nocterm_vt::SearchScan {
        self.scan.as_mut().expect("active find task owns its scan")
    }

    fn spawn(mut self, delay: Duration, cx: &mut Context<Terminal>) -> Task<()> {
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(delay).await;
            loop {
                let progress = this.update(cx, |this, cx| this.screen.step_find(&mut self, cx));
                match progress {
                    Ok(SearchProgress::Work(work)) => {
                        let result = cx
                            .background_executor()
                            .spawn(async move { work.run() })
                            .await;
                        let accepted = this.update(cx, |this, _| {
                            self.scan().accept_work(this.emulator(), result)
                        });
                        if matches!(accepted, Ok(SearchProgress::Invalidated)) {
                            self.restart = true;
                            cx.background_executor()
                                .timer(Duration::from_millis(100))
                                .await;
                        } else if accepted.is_err() {
                            break;
                        }
                        // A batch can contain many short logical lines; no per-line timer.
                    }
                    Ok(SearchProgress::Searching) => {
                        super::pump::yield_once().await;
                    }
                    Ok(SearchProgress::Invalidated) => {
                        self.restart = true;
                        cx.background_executor()
                            .timer(Duration::from_millis(100))
                            .await;
                    }
                    _ => break,
                }
            }
        })
    }
}
