//! Native PTY readiness, with separate wakeups for owner close and leader exit.
//!
//! Linux pidfds let an idle terminal sleep without missing a shell that exits
//! while a detached descendant retains its slave. Older kernels and sandboxes
//! denying pidfds retain the bounded process-status fallback.
use crate::LaunchError;
use filedescriptor::FileDescriptor;
use nix::{
    errno::Errno,
    fcntl::OFlag,
    poll::{PollFd, PollFlags, PollTimeout, poll},
    unistd::pipe2,
};
use std::{
    io,
    os::fd::{AsFd as _, AsRawFd, OwnedFd},
};

pub(super) struct Readiness {
    pty: FileDescriptor,
    closing: OwnedFd,
    leader: Option<OwnedFd>,
}

/// The borrow keeps the native master alive through safe descriptor duplication.
struct Master<'a>(&'a dyn portable_pty::MasterPty);
impl AsRawFd for Master<'_> {
    fn as_raw_fd(&self) -> std::os::fd::RawFd {
        self.0.as_raw_fd().unwrap_or(-1)
    }
}

impl Readiness {
    pub(super) fn new(
        master: &dyn portable_pty::MasterPty,
    ) -> Result<(Self, OwnedFd), LaunchError> {
        let pty = FileDescriptor::dup(&Master(master))?;
        let (closing, wake) = pipe2(OFlag::O_CLOEXEC).map_err(io::Error::from)?;
        Ok((
            Self {
                pty,
                closing,
                leader: None,
            },
            wake,
        ))
    }

    pub(super) fn observe_exit(&mut self, pid: Option<u32>) -> io::Result<()> {
        use rustix::{
            io::Errno,
            process::{Pid, PidfdFlags, pidfd_open},
        };
        let Some(pid) = pid
            .and_then(|pid| i32::try_from(pid).ok())
            .and_then(Pid::from_raw)
        else {
            return Ok(());
        };
        self.leader = match pidfd_open(pid, PidfdFlags::empty()) {
            Ok(fd) => Some(fd),
            Err(Errno::NOSYS | Errno::PERM | Errno::ACCESS) => None,
            Err(error) => return Err(error.into()),
        };
        Ok(())
    }

    pub(super) fn wait_readable(&self) -> io::Result<()> {
        self.wait(PollFlags::POLLIN, false).map(|_| ())
    }

    pub(super) fn wait_writable(&self, restricted: bool) -> io::Result<()> {
        if self.wait(PollFlags::POLLOUT, restricted)? {
            return Err(io::Error::new(io::ErrorKind::Interrupted, "PTY closed"));
        }
        Ok(())
    }

    fn wait(&self, interest: PollFlags, restricted: bool) -> io::Result<bool> {
        let pty = PollFd::new(self.pty.as_fd(), interest);
        let closing = PollFd::new(self.closing.as_fd(), PollFlags::POLLIN);
        // Authority revocation has no descriptor, so restricted writes still recheck it.
        let timeout = if self.leader.is_some() && !restricted {
            PollTimeout::NONE
        } else {
            PollTimeout::from(10u16)
        };
        if let Some(leader) = &self.leader {
            let leader = PollFd::new(leader.as_fd(), PollFlags::POLLIN);
            return wait(&mut [pty, closing, leader], timeout);
        }
        wait(&mut [pty, closing], timeout)
    }
}

fn wait(descriptors: &mut [PollFd<'_>], timeout: PollTimeout) -> io::Result<bool> {
    match poll(descriptors, timeout) {
        Ok(_) => Ok(descriptors[1..]
            .iter()
            .any(|fd| fd.revents().is_some_and(|events| !events.is_empty()))),
        Err(Errno::EINTR) => Ok(false),
        Err(error) => Err(error.into()),
    }
}
