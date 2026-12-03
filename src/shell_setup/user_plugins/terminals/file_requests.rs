//! Each window tracks outstanding replies and schedules their nearest deadline.

use std::{
    cell::RefCell,
    collections::BTreeMap,
    rc::Rc,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

use futures::channel::oneshot;
use gpui_kit::AsyncApp;
use nocterm_plugin_api::{
    HostError,
    capability::files::{FILE_TIMEOUT_MS, FileAnswer, FileFailure, FileReply, MAX_FILE_REQUESTS},
};
use nocterm_plugin_model::PluginId;

use super::Tab;

pub(super) type Waiting = Rc<RefCell<FileRequests>>;
const FILE_TIMEOUT: Duration = Duration::from_millis(FILE_TIMEOUT_MS as u64);
const TIMED_OUT: &str = "the plugin did not answer in time";

struct Pending {
    id: u32,
    expires: Instant,
    reply: oneshot::Sender<FileAnswer>,
}

struct TabRequests {
    alive: Arc<AtomicBool>,
    pending: Vec<Pending>,
}

impl TabRequests {
    fn take(&mut self, id: u32) -> Option<Pending> {
        let index = self.pending.iter().position(|request| request.id == id)?;
        Some(self.pending.swap_remove(index))
    }
}

#[derive(Default)]
pub(super) struct FileRequests {
    tabs: BTreeMap<PluginId, BTreeMap<String, TabRequests>>,
    next: u32,
    timer_running: bool,
    closed: bool,
}

impl FileRequests {
    pub(super) fn begin(
        &mut self,
        tab: &Tab,
        reply: oneshot::Sender<FileAnswer>,
        now: Instant,
    ) -> Option<u32> {
        if self.closed || !tab.alive.load(Ordering::Acquire) || reply.is_canceled() {
            return None;
        }
        let tabs = self.tabs.entry(tab.call.plugin.clone()).or_default();
        if !tabs
            .get(&tab.terminal)
            .is_some_and(|requests| Arc::ptr_eq(&requests.alive, &tab.alive))
        {
            tabs.insert(
                tab.terminal.clone(),
                TabRequests {
                    alive: tab.alive.clone(),
                    pending: Vec::new(),
                },
            );
        }
        let requests = tabs
            .get_mut(&tab.terminal)
            .expect("tab requests are registered");
        requests
            .pending
            .retain(|request| !request.reply.is_canceled());
        if requests.pending.len() >= MAX_FILE_REQUESTS {
            send_failure(
                reply,
                "too many plugin file requests are waiting for an answer",
            );
            return None;
        }
        let id = self.next;
        self.next = id.wrapping_add(1);
        requests.pending.push(Pending {
            id,
            expires: now + FILE_TIMEOUT,
            reply,
        });
        Some(id)
    }

    pub(super) fn complete(
        &mut self,
        plugin: &PluginId,
        reply: FileReply,
        now: Instant,
    ) -> Result<(), HostError> {
        let requests = self
            .tabs
            .get_mut(plugin)
            .and_then(|tabs| tabs.get_mut(&reply.terminal))
            .filter(|requests| requests.alive.load(Ordering::Acquire))
            .ok_or(HostError::Unavailable)?;
        let pending = requests.take(reply.request).ok_or(HostError::Unavailable)?;
        if pending.expires <= now {
            send_failure(pending.reply, TIMED_OUT);
            return Err(HostError::Unavailable);
        }
        pending
            .reply
            .send(reply.answer)
            .map_err(|_| HostError::Unavailable)
    }

    pub(super) fn fail(&mut self, tab: &Tab, id: u32, message: &str) {
        let request = self
            .tabs
            .get_mut(&tab.call.plugin)
            .and_then(|tabs| tabs.get_mut(&tab.terminal))
            .filter(|requests| Arc::ptr_eq(&requests.alive, &tab.alive))
            .and_then(|requests| requests.take(id));
        if let Some(request) = request {
            send_failure(request.reply, message);
        }
    }

    pub(super) fn close_tab(&mut self, tab: &Tab) {
        let Some(tabs) = self.tabs.get_mut(&tab.call.plugin) else {
            return;
        };
        if tabs
            .get(&tab.terminal)
            .is_some_and(|requests| Arc::ptr_eq(&requests.alive, &tab.alive))
        {
            tabs.remove(&tab.terminal);
        }
        if tabs.is_empty() {
            self.tabs.remove(&tab.call.plugin);
        }
    }

    pub(super) fn close(&mut self) {
        self.closed = true;
        self.tabs.clear();
    }

    fn arm(&mut self, now: Instant) -> Option<Duration> {
        if self.timer_running {
            return None;
        }
        let next = self
            .tabs
            .values()
            .flat_map(|tabs| tabs.values())
            .flat_map(|requests| &requests.pending)
            .map(|request| request.expires)
            .min()?;
        self.timer_running = true;
        Some(next.saturating_duration_since(now))
    }

    fn expire(&mut self, now: Instant) -> Option<Duration> {
        for requests in self.tabs.values_mut().flat_map(|tabs| tabs.values_mut()) {
            for request in requests
                .pending
                .extract_if(.., |request| request.expires <= now)
            {
                send_failure(request.reply, TIMED_OUT);
            }
        }
        self.timer_running = false;
        self.arm(now)
    }
}

/// At most one delayed wake per window, with a weak reference to its request state.
pub(super) fn schedule(waiting: &Waiting, cx: &mut AsyncApp) {
    let executor = cx.background_executor();
    let Some(duration) = waiting.borrow_mut().arm(executor.now()) else {
        return;
    };
    let executor = executor.clone();
    let waiting = Rc::downgrade(waiting);
    let mut timer = executor.timer(duration);
    cx.spawn(async move |_| {
        loop {
            timer.await;
            let Some(waiting) = waiting.upgrade() else {
                break;
            };
            let duration = waiting.borrow_mut().expire(executor.now());
            let Some(duration) = duration else {
                break;
            };
            timer = executor.timer(duration);
        }
    })
    .detach();
}

fn send_failure(reply: oneshot::Sender<FileAnswer>, message: &str) {
    let _ = reply.send(FileAnswer::Failed(FileFailure::Other(message.to_owned())));
}
