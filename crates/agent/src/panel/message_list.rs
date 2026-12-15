//! Transcript presentation binds reveal, navigation and previews to one visible chat.
use super::{
    AgentPanel,
    image_pipeline::{
        CompletedPreview, ImageKey, ImagePipeline, PreviewRegions, PreviewSource, PreviewState,
        PreviewTicket,
    },
    message_markdown::MessageMarkdown,
    message_menu::MessageMenu,
    navigation::MessageNavigation,
    parts::PartKind,
    stream::{REVEAL_INTERVAL, StreamReveal},
};
use gpui_kit::{
    App, AppContext as _, Context, Entity, EntityId, Task, WeakEntity,
    component::{
        message_scroller::{MessageScroller, MessageScrollerState},
        text::TextViewState,
    },
};
use nocterm_ai::{images::ImageInspector, thread::Entry};
use std::{collections::HashSet, sync::Arc, time::Duration};

#[derive(Clone)]
pub(super) struct ActiveListBinding {
    chat: EntityId,
    generation: Arc<()>,
}
impl ActiveListBinding {
    fn same(&self, other: &Self) -> bool {
        self.chat == other.chat && Arc::ptr_eq(&self.generation, &other.generation)
    }
}
pub(super) struct MessageRows {
    previous: usize,
    count: usize,
    changed: Vec<usize>,
}
/// Only the last copied row shows feedback. Replacing it, the transcript
/// or the active binding drops its timeout.
struct CopiedRow {
    index: usize,
    _timeout: Task<()>,
}

pub(super) struct MessageList {
    pipeline: ImagePipeline,
    scroller: Entity<MessageScrollerState>,
    reveal: StreamReveal,
    tick: Option<Task<()>>,
    copied: Option<CopiedRow>,
    row_count: usize,
    navigation: MessageNavigation,
    expanded: HashSet<usize>,
    binding: Option<ActiveListBinding>,
    thread: Option<WeakEntity<crate::thread::AgentThread>>,
    markdown: MessageMarkdown,
    menu: MessageMenu,
}
impl MessageList {
    pub(super) fn new(images: crate::ImageDeps, cx: &mut Context<AgentPanel>) -> Self {
        let scroller = cx.new(|cx| MessageScrollerState::new(0, cx));
        Self {
            pipeline: ImagePipeline::new(images),
            menu: MessageMenu::new(&scroller, cx),
            scroller,
            reveal: StreamReveal::default(),
            tick: None,
            copied: None,
            row_count: 0,
            navigation: MessageNavigation::default(),
            expanded: HashSet::new(),
            binding: None,
            thread: None,
            markdown: MessageMarkdown::default(),
        }
    }
    pub(super) fn bind_chat(&mut self, chat: EntityId, cx: &mut Context<AgentPanel>) {
        if self
            .binding
            .as_ref()
            .is_some_and(|binding| binding.chat == chat)
        {
            return;
        }
        self.reset(cx);
        self.binding = Some(ActiveListBinding {
            chat,
            generation: Arc::new(()),
        });
    }
    pub(super) fn binding(&self) -> Option<ActiveListBinding> {
        self.binding.clone()
    }
    pub(super) fn copied(&self, index: usize) -> bool {
        self.copied.as_ref().is_some_and(|row| row.index == index)
    }
    pub(super) fn mark_copied(&mut self, index: usize, cx: &mut Context<AgentPanel>) -> bool {
        let changed = !self.copied(index);
        let timer = cx.background_executor().timer(Duration::from_millis(1500));
        let timeout = cx.spawn(async move |panel, cx| {
            timer.await;
            let _ = panel.update(cx, |panel, cx| {
                panel.messages.copied = None;
                panel.layout.parts().notify(PartKind::Transcript, cx);
            });
        });
        self.copied = Some(CopiedRow {
            index,
            _timeout: timeout,
        });
        changed
    }
    pub(super) fn bind_thread(
        &mut self,
        thread: &Entity<crate::thread::AgentThread>,
        cx: &mut Context<AgentPanel>,
    ) {
        let chat = thread.entity_id();
        if self.bound_to(chat) && self.thread.is_some() {
            return;
        }
        self.bind_chat(chat, cx);
        self.thread = Some(thread.downgrade());
    }
    pub(super) fn bound_to(&self, chat: EntityId) -> bool {
        self.binding
            .as_ref()
            .is_some_and(|binding| binding.chat == chat)
    }
    /// The chat the list shows, while it is open.
    pub(super) fn thread(&self) -> Option<Entity<crate::thread::AgentThread>> {
        self.thread.as_ref()?.upgrade()
    }
    pub(super) fn thread_for(
        &self,
        binding: &ActiveListBinding,
    ) -> Option<Entity<crate::thread::AgentThread>> {
        self.current(binding).then(|| self.thread()).flatten()
    }
    fn current(&self, binding: &ActiveListBinding) -> bool {
        self.binding
            .as_ref()
            .is_some_and(|current| current.same(binding))
    }
    pub(super) fn reset(&mut self, cx: &mut Context<AgentPanel>) {
        self.tick = None;
        self.copied = None;
        self.reveal = StreamReveal::default();
        self.scroller.update(cx, |list, cx| list.reset(0, cx));
        self.row_count = 0;
        self.navigation.clear();
        self.expanded.clear();
        self.clear_previews(cx);
        self.binding = None;
        self.thread = None;
        self.markdown.clear();
        self.menu.reset(cx);
    }
    pub(super) fn observe_rows(
        &mut self,
        chat: EntityId,
        generation: u64,
        entries: &[Entry],
        dirty: &[usize],
        live: bool,
        reduced: bool,
    ) -> MessageRows {
        let replaced = self.markdown.observe_transcript(generation);
        let previous = self.row_count;
        self.row_count = entries.len();
        let changed = if replaced {
            self.copied = None;
            self.navigation.clear();
            self.navigation.observe(chat, entries, &[]);
            self.tick = None;
            self.reveal = StreamReveal::default();
            self.reveal.observe(entries, &[], live, reduced);
            (0..entries.len().min(previous)).collect()
        } else {
            self.navigation.observe(chat, entries, dirty);
            let mut changed = dirty.to_vec();
            changed.extend(self.reveal.observe(entries, dirty, live, reduced));
            changed
        };
        MessageRows {
            previous,
            count: self.row_count,
            changed,
        }
    }
    pub(super) fn apply_rows(&mut self, rows: MessageRows, cx: &mut Context<AgentPanel>) {
        if rows.count != rows.previous {
            if rows.count > rows.previous {
                self.scroller
                    .update(cx, |list, cx| list.append(rows.count - rows.previous, cx));
            } else {
                self.scroller
                    .update(cx, |list, cx| list.reset(rows.count, cx));
                self.markdown.retain(rows.count);
            }
        }
        self.remeasure_rows(rows.changed, cx);
        self.schedule_tick(cx);
    }
    pub(super) fn advance_reveal(
        &mut self,
        binding: &ActiveListBinding,
        entries: &[Entry],
        reduced: bool,
        elapsed: Duration,
    ) -> Option<Vec<usize>> {
        if !self.current(binding) {
            return None;
        }
        self.tick = None;
        let changed = self.reveal.advance(entries, reduced, elapsed);
        (!changed.is_empty()).then_some(changed)
    }
    pub(super) fn apply_reveal(&mut self, changed: Vec<usize>, cx: &mut Context<AgentPanel>) {
        self.remeasure_rows(changed, cx);
        self.schedule_tick(cx);
    }
    fn schedule_tick(&mut self, cx: &mut Context<AgentPanel>) {
        if !self.reveal.pending() || self.tick.is_some() {
            return;
        }
        let Some(binding) = self.binding() else {
            return;
        };
        let executor = cx.background_executor().clone();
        let scheduled = executor.now();
        let timer = executor.timer(REVEAL_INTERVAL);
        self.tick = Some(cx.spawn(async move |panel, cx| {
            timer.await;
            let elapsed = executor.now().saturating_duration_since(scheduled);
            let _ = panel.update(cx, |panel, cx| panel.on_reveal_tick(binding, elapsed, cx));
        }));
    }
    fn remeasure_rows(&self, mut rows: Vec<usize>, cx: &mut Context<AgentPanel>) {
        if rows.is_empty() {
            return;
        }
        rows.sort_unstable();
        rows.dedup();
        self.scroller.update(cx, |list, cx| {
            let mut start = rows[0];
            let mut end = start + 1;
            for index in rows.into_iter().skip(1) {
                if index == end {
                    end += 1;
                } else {
                    list.remeasure_items(start..end, cx);
                    start = index;
                    end = index + 1;
                }
            }
            list.remeasure_items(start..end, cx);
        });
    }
    pub(super) fn toggle_expanded(
        &mut self,
        binding: &ActiveListBinding,
        row: usize,
        cx: &mut Context<AgentPanel>,
    ) -> bool {
        if !self.current(binding) {
            return false;
        }
        if !self.expanded.insert(row) {
            self.expanded.remove(&row);
        }
        self.remeasure_rows(vec![row], cx);
        true
    }
    pub(super) fn expanded(&self, row: usize) -> bool {
        self.expanded.contains(&row)
    }
    pub(super) fn revealed_text(&self, row: usize, text: &str) -> String {
        self.reveal.text(row, text)
    }
    pub(super) fn revealed_slice<'a>(&self, row: usize, text: &'a str) -> &'a str {
        self.reveal.slice(row, text)
    }
    pub(super) fn markdown_source_len(&self, row: usize) -> Option<usize> {
        self.markdown.source_len(row)
    }
    pub(super) fn revealing(&self) -> bool {
        self.reveal.pending()
    }
    /// Keeps the row's parsed Markdown current with what its entry draws now.
    pub(super) fn prepare_markdown(
        &mut self,
        row: usize,
        update: super::message_markdown::MarkdownUpdate,
        cx: &mut Context<AgentPanel>,
    ) {
        self.markdown.prepare(row, update, &self.menu, cx);
    }
    pub(super) fn markdown(&self, row: usize) -> Option<&Entity<TextViewState>> {
        self.markdown.state(row)
    }
    pub(super) fn preview_state(&self, key: &ImageKey) -> Option<&PreviewState> {
        self.pipeline.state(key)
    }
    pub(super) fn request_preview(
        &mut self,
        source: &PreviewSource,
        row: Option<usize>,
        cx: &mut App,
    ) -> Option<PreviewTicket> {
        self.pipeline.request(source, row, cx)
    }
    pub(super) fn clear_previews(&mut self, cx: &mut App) {
        self.pipeline.clear(cx);
    }
    pub(super) fn reusable_previews(
        &self,
    ) -> Vec<std::sync::Weak<super::image_pipeline::PreviewRender>> {
        self.pipeline.reusable_previews()
    }
    pub(super) fn install_preview_task(&mut self, ticket: PreviewTicket, task: Task<()>) {
        self.pipeline.install_task(ticket, task);
    }
    pub(super) fn accept_preview(
        &mut self,
        binding: &ActiveListBinding,
        ticket: PreviewTicket,
        image: Option<CompletedPreview>,
        cx: &mut Context<AgentPanel>,
    ) -> Option<PreviewRegions> {
        if !self.current(binding) {
            return None;
        }
        let (rows, regions) = self.pipeline.complete(ticket, image)?;
        // User chips have fixed dimensions. Only an agent's standalone image
        // changes its row height when the preview replaces the placeholder.
        if !rows.is_empty()
            && let Some(thread) = self.thread()
        {
            let entries = &thread.read(cx).transcript().entries;
            let resized = rows
                .into_iter()
                .filter(|&row| {
                    row < self.row_count && matches!(entries.get(row), Some(Entry::Content(_)))
                })
                .collect();
            self.remeasure_rows(resized, cx);
        }
        Some(regions)
    }
    pub(super) fn inspector(&self) -> Arc<dyn ImageInspector> {
        self.pipeline.inspector()
    }
    pub(super) fn image_deps(&self) -> crate::ImageDeps {
        self.pipeline.image_deps()
    }
    pub(super) fn scroller(&self, cx: &mut Context<AgentPanel>) -> MessageScroller {
        MessageScroller::new(
            "agent-transcript",
            self.scroller.clone(),
            cx.processor(|panel, index, _, cx| panel.render_entry(index, cx)),
        )
    }
    pub(super) fn menu(&self) -> &MessageMenu {
        &self.menu
    }
    pub(super) fn anchors(&self) -> &MessageNavigation {
        &self.navigation
    }
    pub(super) fn navigate(&self, first: bool, cx: &mut Context<AgentPanel>) {
        let top = self.scroller.read(cx).logical_scroll_top();
        let target = if first {
            self.navigation.first(top)
        } else {
            self.navigation.previous(top)
        };
        if let Some(index) = target {
            self.scroller
                .update(cx, |list, cx| list.scroll_to_item(index, cx));
        }
    }
    pub(super) fn navigation_targets(&self, cx: &App) -> Option<(Option<usize>, Option<usize>)> {
        let list = self.scroller.read(cx);
        if !list.is_scrolled_up() || !self.navigation.has_rows() {
            return None;
        }
        let top = list.logical_scroll_top();
        Some((self.navigation.first(top), self.navigation.previous(top)))
    }
}
