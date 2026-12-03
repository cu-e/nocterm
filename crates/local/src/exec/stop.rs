//! Wakes command I/O when the leader exits or command startup fails.

use std::sync::atomic::{AtomicBool, Ordering};

#[cfg(unix)]
use nix::poll::{PollFd, PollFlags, poll};
#[cfg(unix)]
use std::os::fd::AsFd;
#[cfg(target_os = "linux")]
use std::{os::fd::OwnedFd, sync::Mutex};

pub(super) struct Stop {
    signalled: AtomicBool,
    #[cfg(target_os = "linux")]
    wake: Option<Wake>,
}

#[cfg(target_os = "linux")]
struct Wake {
    closed: OwnedFd,
    writer: Mutex<Option<OwnedFd>>,
}

impl Stop {
    pub(super) fn new() -> Self {
        #[cfg(target_os = "linux")]
        let wake = nix::unistd::pipe2(nix::fcntl::OFlag::O_CLOEXEC)
            .ok()
            .map(|(closed, writer)| Wake {
                closed,
                writer: Mutex::new(Some(writer)),
            });
        Self {
            signalled: AtomicBool::new(false),
            #[cfg(target_os = "linux")]
            wake,
        }
    }

    pub(super) fn signal(&self) {
        #[cfg(target_os = "linux")]
        if !self.signalled.swap(true, Ordering::AcqRel)
            && let Some(wake) = &self.wake
        {
            // Closing the write end wakes all pipe pollers without consuming a byte.
            drop(wake.writer.lock().unwrap().take());
        }
        #[cfg(not(target_os = "linux"))]
        self.signalled.store(true, Ordering::Release);
    }

    pub(super) fn is_signalled(&self) -> bool {
        self.signalled.load(Ordering::Acquire)
    }
}

#[cfg(unix)]
impl Stop {
    pub(super) fn wait_readable(&self, pipe: &impl AsFd) {
        self.wait(pipe, PollFlags::POLLIN);
    }

    pub(super) fn wait_writable(&self, pipe: &impl AsFd) {
        self.wait(pipe, PollFlags::POLLOUT);
    }

    fn wait(&self, pipe: &impl AsFd, events: PollFlags) {
        let pipe = PollFd::new(pipe.as_fd(), events);
        #[cfg(target_os = "linux")]
        if let Some(wake) = &self.wake {
            let mut fds = [pipe, PollFd::new(wake.closed.as_fd(), PollFlags::POLLIN)];
            let _ = poll(&mut fds, nix::poll::PollTimeout::NONE);
            return;
        }
        let _ = poll(&mut [pipe], 100u16);
    }
}

#[cfg(not(unix))]
impl Stop {
    pub(super) fn wait_readable<T>(&self, _: &T) {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }

    pub(super) fn wait_writable<T>(&self, _: &T) {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}
