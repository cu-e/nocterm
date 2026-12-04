//! The panel's regions as views, so a change redraws only the regions it touches.
//!
//! Cached regions are reused unless they are notified. Any notify of the panel
//! invalidates all of them, so state the panel changes stays correct by default;
//! thread changes, typing and queue disclosure can target a single region.
//! Approvals and animated status are independent siblings of the footer.
//! The footer (queue, commands and composer) is cached to its
//! content while its pickers are closed. Open pickers keep their interaction state
//! live instead of reusing a content-sized cache's deferred popup.
use super::{AgentPanel, history::HistoryViewport};
use gpui_kit::{
    App, AppContext as _, Context, Entity, IntoElement, Render, StyleRefinement, Styled,
    Subscription, WeakEntity, Window, div,
};
use std::hash::{Hash, Hasher};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum PartKind {
    Transcript,
    Approvals,
    Status,
    Footer,
    Queue,
}

pub(super) struct PanelPart {
    panel: WeakEntity<AgentPanel>,
    kind: PartKind,
}
impl Render for PanelPart {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kind = self.kind;
        self.panel
            .update(cx, |panel, cx| panel.render_part(kind, window, cx))
            .unwrap_or_else(|_| div().into_any_element())
    }
}

struct HistoryPart {
    panel: WeakEntity<AgentPanel>,
    viewport: HistoryViewport,
}
impl Render for HistoryPart {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.panel
            .update(cx, |panel, cx| panel.render_history(&mut self.viewport, cx))
            .unwrap_or_else(|_| div().into_any_element())
    }
}

pub(super) struct PanelParts {
    transcript: Entity<PanelPart>,
    history: Entity<HistoryPart>,
    approvals: Entity<PanelPart>,
    status: Entity<PanelPart>,
    footer: Entity<PanelPart>,
    queue: Entity<PanelPart>,
    transcript_seen: Option<u64>,
    history_seen: Option<u64>,
}
impl PanelParts {
    pub(super) fn new(cx: &mut Context<AgentPanel>) -> Self {
        let panel = cx.weak_entity();
        let mut part = |kind| {
            let panel = panel.clone();
            cx.new(|_| PanelPart { panel, kind })
        };
        let transcript = part(PartKind::Transcript);
        let approvals = part(PartKind::Approvals);
        let status = part(PartKind::Status);
        let footer = part(PartKind::Footer);
        let queue = part(PartKind::Queue);
        let history = cx.new(|_| HistoryPart {
            panel,
            viewport: HistoryViewport::default(),
        });
        Self {
            transcript,
            history,
            approvals,
            status,
            footer,
            queue,
            transcript_seen: None,
            history_seen: None,
        }
    }
    /// The transcript fills the chat column above the footer.
    pub(super) fn transcript(&self) -> impl IntoElement + use<> {
        self.transcript.clone().cached(
            StyleRefinement::default()
                .w_full()
                .flex_1()
                .min_h_0()
                .min_w_0(),
        )
    }
    /// The history fills its column, or the panel body when no chat is open.
    pub(super) fn history(&self) -> impl IntoElement + use<> {
        self.history.clone().cached(
            StyleRefinement::default()
                .w_full()
                .flex_1()
                .min_h_0()
                .min_w_0(),
        )
    }
    /// Approvals stay above the status and composer without being rebuilt by animation.
    pub(super) fn approvals(&self) -> impl IntoElement + use<> {
        self.approvals
            .clone()
            .cached_to_content(StyleRefinement::default().w_full())
    }
    /// The animation owns layout-time element state (including its paced wake).
    /// Do not use a content-sized replay cache here: its replay only preserves
    /// prepaint/paint state, not an animation's layout-time state. The surrounding
    /// panel remains cached and the expensive sibling regions are independent.
    pub(super) fn status(&self) -> impl IntoElement + use<> {
        self.status.clone()
    }
    /// Visibility is not focus. Repaint the status when a hidden window is
    /// presented again, even if its cached last draw had no animation wake.
    pub(super) fn observe_status_visibility(&self, window: &Window) -> Subscription {
        let status = self.status.downgrade();
        window.observe_window_visibility(move |_, _, cx| {
            let _ = status.update(cx, |_, cx| cx.notify());
        })
    }
    /// Open pickers must retain their keyed popup, hover and scroll state across frames.
    pub(super) fn footer(&self, picker_open: bool) -> impl IntoElement + use<> {
        if picker_open {
            self.footer.clone().into_any_element()
        } else {
            self.footer
                .clone()
                .cached_to_content(StyleRefinement::default().w_full())
                .into_any_element()
        }
    }
    /// Keep a static queue available to composer redraws.
    pub(super) fn queue(&self) -> impl IntoElement + use<> {
        self.queue
            .clone()
            .cached_to_content(StyleRefinement::default().w_full())
    }
    /// Redraws the cached regions: the panel's state changed in a way only it knows.
    pub(super) fn invalidate(&self, cx: &mut App) {
        self.transcript.update(cx, |_, cx| cx.notify());
        self.invalidate_history(cx);
        self.notify_chat_footer(cx);
    }
    /// A chat semantic update may change all of its lower regions.
    pub(super) fn notify_chat_footer(&self, cx: &mut App) {
        self.notify(PartKind::Approvals, cx);
        self.notify(PartKind::Status, cx);
        self.notify(PartKind::Footer, cx);
    }
    pub(super) fn notify(&self, kind: PartKind, cx: &mut App) {
        let part = match kind {
            PartKind::Transcript => &self.transcript,
            PartKind::Approvals => &self.approvals,
            PartKind::Status => &self.status,
            PartKind::Footer => {
                self.queue.update(cx, |_, cx| cx.notify());
                &self.footer
            }
            PartKind::Queue => &self.queue,
        };
        part.update(cx, |_, cx| cx.notify());
    }
    /// Redraws the transcript when its rows or what they show differ from its last
    /// drawing: a draft or a configuration change of the chat leaves it as it is.
    pub(super) fn transcript_changed(&self, rows: bool, stamp: u64, cx: &mut App) {
        if rows || self.transcript_seen != Some(stamp) {
            self.notify(PartKind::Transcript, cx);
        }
    }
    pub(super) fn drew_transcript(&mut self, stamp: Option<u64>) {
        self.transcript_seen = stamp;
    }
    /// Redraws the history when the rows it lists differ from its last drawing; without
    /// a stamp (a search matches transcripts) it always redraws.
    pub(super) fn history_changed(&self, stamp: Option<u64>, cx: &mut App) {
        if stamp.is_none() || self.history_seen != stamp {
            self.invalidate_history(cx);
        }
    }
    pub(super) fn invalidate_history(&self, cx: &mut App) {
        self.history.update(cx, |history, cx| {
            history.viewport.invalidate();
            cx.notify();
        });
    }
    pub(super) fn drew_history(&mut self, stamp: Option<u64>) {
        self.history_seen = stamp;
    }
}

/// What the transcript draws besides its changed rows: the rows' count and liveness, and the
/// plan.
pub(super) fn transcript_stamp(thread: &crate::thread::AgentThread) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    let transcript = thread.transcript();
    (
        thread.document().transcript_generation(),
        transcript.entries.len(),
        thread.session_generating(),
        thread.session_accepts_updates(),
    )
        .hash(&mut hasher);
    if let Some(plan) = &transcript.plan {
        for entry in &plan.entries {
            entry.content.hash(&mut hasher);
            std::mem::discriminant(&entry.priority).hash(&mut hasher);
            std::mem::discriminant(&entry.status).hash(&mut hasher);
        }
    }
    hasher.finish()
}
