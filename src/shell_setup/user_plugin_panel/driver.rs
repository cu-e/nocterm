//! One nearest-deadline timer for the visible contributions of one physical window.
use super::content::Content;
use gpui_kit::{App, AppContext as _, Context, Entity, Subscription, Task, WeakEntity, WindowId};
use nocterm_plugin_host::{GuestChanged, PluginHost};
use nocterm_plugin_model::PluginId;
use std::time::{Duration, Instant};

// An admitted WASM call can occupy several milliseconds. Give input and paint
// a turn between batches of simultaneously due contributions.
const MAX_REFRESHES_PER_PASS: usize = 2;
const REFRESH_YIELD: Duration = Duration::from_millis(1);

pub(in crate::shell_setup) struct RefreshDriver {
    contents: Vec<WeakEntity<Content>>,
    timer: Option<Task<()>>,
    resume_at: Option<Instant>,
    host: Entity<PluginHost>,
    window: WindowId,
    visible: bool,
    closed: bool,
    scheduled: bool,
    _subscriptions: [Subscription; 2],
}
impl RefreshDriver {
    pub(in crate::shell_setup) fn new(
        host: Entity<PluginHost>,
        window: WindowId,
        cx: &mut App,
    ) -> Entity<Self> {
        cx.new(|cx| {
            let managed = cx.observe(&host, |this: &mut Self, _, cx| this.wake(cx));
            let guest = cx.subscribe(&host, |this: &mut Self, _, event: &GuestChanged, cx| {
                this.invalidate(event.plugin(), cx);
            });
            cx.on_release(|this: &mut Self, cx| this.close(cx)).detach();
            Self {
                contents: Vec::new(),
                timer: None,
                resume_at: None,
                host,
                window,
                visible: true,
                closed: false,
                scheduled: false,
                _subscriptions: [managed, guest],
            }
        })
    }
    pub(super) fn add(&mut self, content: WeakEntity<Content>, cx: &mut Context<Self>) {
        self.contents.push(content);
        self.defer_wake(cx);
    }
    fn invalidate(&mut self, plugin: &PluginId, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let mut refresh = false;
        for content in self.contents.iter().filter_map(WeakEntity::upgrade) {
            if content.read(cx).is_of(plugin) {
                content.update(cx, |content, _| content.invalidate(now));
                refresh = true;
            }
        }
        if refresh && self.visible {
            self.defer_wake(cx);
        }
    }
    pub(super) fn defer_wake(&mut self, cx: &mut Context<Self>) {
        if self.scheduled || self.closed {
            return;
        }
        self.scheduled = true;
        let driver = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = driver.update(cx, |this, cx| {
                this.scheduled = false;
                this.wake(cx);
            });
        });
    }
    pub(super) fn visibility(&mut self, visible: bool, cx: &mut Context<Self>) {
        if self.visible != visible {
            self.visible = visible;
            self.wake(cx);
        }
    }
    pub(super) fn close(&mut self, cx: &mut App) {
        if self.closed {
            return;
        }
        self.closed = true;
        self.timer.take();
        self.resume_at = None;
        self.contents.clear();
        self.host
            .update(cx, |host, _| host.release_window(self.window));
    }
    fn wake(&mut self, cx: &mut Context<Self>) {
        if self.closed || !self.visible {
            self.timer.take();
            self.resume_at = None;
            return;
        }
        let now = cx.background_executor().now();
        if self.resume_at.is_some_and(|resume| now < resume) {
            return;
        }
        self.timer.take();
        self.resume_at = None;
        let mut deadline: Option<Instant> = None;
        let mut remaining = MAX_REFRESHES_PER_PASS;
        let mut deferred = false;
        self.contents.retain(|content| {
            let Some(content) = content.upgrade() else {
                return false;
            };
            let next = content.update(cx, |content, cx| {
                let next = content.deadline(now, cx)?;
                if next > now {
                    return Some(next);
                }
                if remaining == 0 {
                    deferred = true;
                    return None;
                }
                remaining -= 1;
                Some(content.refresh(now, cx))
            });
            if let Some(next) = next {
                deadline = Some(deadline.map_or(next, |current| current.min(next)));
            }
            true
        });
        let now = cx.background_executor().now();
        let wake_at = if deferred {
            let resume = now + REFRESH_YIELD;
            self.resume_at = Some(resume);
            Some(resume)
        } else {
            deadline
        };
        if let Some(wake_at) = wake_at {
            let wait = wake_at.saturating_duration_since(now);
            self.timer = Some(cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let _ = this.update(cx, |this, cx| this.wake(cx));
            }));
        }
    }
}
