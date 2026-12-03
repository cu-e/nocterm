//! Holds input behind pending clipboard reads for one connection.

use super::PreparedInput;
use gpui_kit::{ClipboardEntry, ClipboardItem, ClipboardReadError, Task};
use std::{
    borrow::Cow,
    collections::VecDeque,
    future::Future as _,
    pin::Pin,
    task::{Context, Poll, Waker},
};

pub(super) type ClipboardRead = Result<Option<ClipboardItem>, ClipboardReadError>;

pub(super) fn take_ready_read(read: &mut Task<ClipboardRead>) -> Option<ClipboardRead> {
    if read.is_ready()
        && let Poll::Ready(result) = Pin::new(read).poll(&mut Context::from_waker(Waker::noop()))
    {
        return Some(result);
    }
    None
}

pub(super) fn clipboard_text(item: &ClipboardItem) -> Option<Cow<'_, str>> {
    match item.entries() {
        [ClipboardEntry::String(entry)] if !entry.text.is_empty() => {
            Some(Cow::Borrowed(&entry.text))
        }
        _ => item.text().map(Cow::Owned),
    }
}

const MAX_ENTRIES: usize = 64;
const MAX_BYTES: usize = 4 * 1024 * 1024;

enum Input {
    Reading(u64, Task<()>),
    Ready(Option<PreparedInput>),
}

#[derive(Default)]
pub(super) struct ClipboardQueue {
    entries: VecDeque<Input>,
    bytes: usize,
    next_read: u64,
}

impl ClipboardQueue {
    pub(super) fn pending(&self) -> bool {
        !self.entries.is_empty()
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
        self.bytes = 0;
    }

    pub(super) fn begin(&mut self, spawn: impl FnOnce(u64) -> Task<()>) -> bool {
        if self.entries.len() == MAX_ENTRIES {
            return false;
        }
        self.next_read = self.next_read.wrapping_add(1);
        self.entries
            .push_back(Input::Reading(self.next_read, spawn(self.next_read)));
        true
    }

    pub(super) fn enqueue(&mut self, input: PreparedInput) -> bool {
        if self.entries.len() == MAX_ENTRIES || !self.reserve(input.bytes.len()) {
            return false;
        }
        self.entries.push_back(Input::Ready(Some(input)));
        true
    }

    pub(super) fn contains(&self, id: u64) -> bool {
        self.entries
            .iter()
            .any(|entry| matches!(entry, Input::Reading(pending, _) if *pending == id))
    }

    pub(super) fn resolve(&mut self, id: u64, mut input: Option<PreparedInput>) -> bool {
        let Some(index) = self
            .entries
            .iter()
            .position(|entry| matches!(entry, Input::Reading(pending, _) if *pending == id))
        else {
            return true;
        };
        let accepted = input
            .as_ref()
            .is_none_or(|input| self.reserve(input.bytes.len()));
        if !accepted {
            input = None;
        }
        if let Input::Reading(_, task) =
            std::mem::replace(&mut self.entries[index], Input::Ready(input))
        {
            task.detach();
        }
        accepted
    }

    pub(super) fn pop_ready(&mut self) -> Option<PreparedInput> {
        while matches!(self.entries.front(), Some(Input::Ready(_))) {
            if let Some(Input::Ready(Some(input))) = self.entries.pop_front() {
                self.bytes -= input.bytes.len();
                return Some(input);
            }
        }
        None
    }

    fn reserve(&mut self, bytes: usize) -> bool {
        if bytes > MAX_BYTES - self.bytes {
            return false;
        }
        self.bytes += bytes;
        true
    }
}
