//! The client's process. `initialize` names it (`processId`), and the
//! protocol asks the server to exit when that process is gone. An editor
//! that starts the server itself closes the server's pipe when it ends;
//! behind a bridge that keeps the pipe open (a remote shell, a container),
//! only the process says so.
//!
//! The main loop asks, on a tick: no thread of its own. A thread that
//! allocates gets a heap of its own in the allocator, and one more thread
//! heap moves where the pages of the job threads started after it go: the
//! memory the server holds after an edit then moves by a few megabytes, up
//! for some work and down for other.
//!
//! Unix only: elsewhere nothing is watched.

use crossbeam_channel::{Receiver, never};
use std::time::Instant;

/// How often the main loop asks whether the process is there.
#[cfg(unix)]
const EVERY: std::time::Duration = std::time::Duration::from_secs(3);

/// The client's process, as the main loop watches it.
pub(super) struct ClientProcess {
    /// The process, when it is watched.
    #[cfg(unix)]
    pid: Option<libc::pid_t>,
    /// Ticks every three seconds while a process is watched; never otherwise.
    ticks: Receiver<Instant>,
}

impl ClientProcess {
    /// Nothing watched.
    pub(super) fn none() -> ClientProcess {
        ClientProcess {
            #[cfg(unix)]
            pid: None,
            ticks: never(),
        }
    }

    /// Watch process `pid`. Nothing is watched where there is nothing to
    /// ask: not on Unix, no `pid` (the client sent `null`), one that names no
    /// single process, or one that names no process now. That last is a
    /// client in another process namespace (the server runs in a container),
    /// not a client that ended: it is not watched, so the server does not end
    /// as it starts.
    pub(super) fn watch(pid: Option<u64>) -> ClientProcess {
        #[cfg(unix)]
        if let Some(pid) = pid
            .and_then(|p| libc::pid_t::try_from(p).ok())
            .filter(|&p| p > 0 && alive(p))
        {
            return ClientProcess {
                pid: Some(pid),
                ticks: crossbeam_channel::tick(EVERY),
            };
        }
        let _ = pid;
        ClientProcess::none()
    }

    /// When to ask [`ClientProcess::gone`] again.
    pub(super) fn ticks(&self) -> &Receiver<Instant> {
        &self.ticks
    }

    /// Whether the watched process is gone.
    pub(super) fn gone(&self) -> bool {
        #[cfg(unix)]
        if let Some(pid) = self.pid {
            return !alive(pid);
        }
        false
    }
}

/// Whether process `pid` exists. Signal 0 sends nothing and checks only
/// that it could be sent; the one answer that means "gone" is "no such
/// process" (a process of another user is refused, and is alive).
#[cfg(unix)]
#[allow(unsafe_code)]
fn alive(pid: libc::pid_t) -> bool {
    // SAFETY: `kill` takes two integers and reads no memory of ours.
    let sent = unsafe { libc::kill(pid, 0) } == 0;
    sent || std::io::Error::last_os_error().raw_os_error() != Some(libc::ESRCH)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn only_a_process_that_is_there_is_watched() {
        // No pid, pids that name no single process, and one past `pid_t`.
        for none in [None, Some(0), Some(u64::MAX), Some(1 << 40)] {
            let watched = ClientProcess::watch(none);
            assert!(watched.pid.is_none() && !watched.gone());
        }
        // This process is there, and stays.
        let here = ClientProcess::watch(Some(std::process::id().into()));
        assert!(here.pid.is_some() && !here.gone());

        // A process that is not there when the watch starts (ended, and
        // reaped) is not watched.
        let mut child = std::process::Command::new("true").spawn().unwrap();
        child.wait().unwrap();
        assert!(!alive(child.id() as libc::pid_t));
        let not_there = ClientProcess::watch(Some(child.id().into()));
        assert!(not_there.pid.is_none() && !not_there.gone());
    }

    #[test]
    fn a_watched_process_that_ends_is_gone() {
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .spawn()
            .unwrap();
        let watched = ClientProcess::watch(Some(child.id().into()));
        assert!(!watched.gone());
        child.kill().unwrap();
        child.wait().unwrap();
        assert!(watched.gone());
    }

    #[test]
    fn nothing_watched_never_ticks() {
        let none = ClientProcess::watch(None);
        assert!(
            none.ticks()
                .recv_timeout(Duration::from_millis(20))
                .is_err()
        );
    }
}
