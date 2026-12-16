//! The client's process. `initialize` names it (`processId`), and the
//! protocol asks the server to exit when that process is gone. An editor
//! that starts the server itself closes the server's pipe when it ends;
//! behind a bridge that keeps the pipe open (a remote shell, a container),
//! only the process says so.
//!
//! Unix only: elsewhere nothing is watched.

use crossbeam_channel::{Receiver, never};

/// How often the watcher asks whether the process is there.
#[cfg(unix)]
const EVERY: std::time::Duration = std::time::Duration::from_secs(3);

/// A channel that gets one message when process `pid` is gone, from a thread
/// that asks every three seconds. It never gets one where nothing is
/// watched: not on Unix, no `pid` (the client sent `null`), one that names no
/// single process, or one that names no process now. That last is a client
/// in another process namespace (the server runs in a container), not a
/// client that ended: it is not watched, so the server does not end as it
/// starts.
pub(super) fn watch(pid: Option<u64>) -> Receiver<()> {
    #[cfg(unix)]
    if let Some(pid) = pid
        .and_then(|p| libc::pid_t::try_from(p).ok())
        .filter(|&p| p > 0 && alive(p))
    {
        let (gone, rx) = crossbeam_channel::bounded(1);
        let watcher = std::thread::Builder::new().name("turtle-lsp-client-process".into());
        let started = watcher.spawn(move || {
            while alive(pid) {
                std::thread::sleep(EVERY);
            }
            let _ = gone.send(());
        });
        if started.is_ok() {
            return rx;
        }
    }
    let _ = pid;
    never()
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
            let gone = watch(none);
            assert!(gone.recv_timeout(Duration::from_millis(20)).is_err());
        }
        // This process is there, and stays.
        let here = watch(Some(std::process::id().into()));
        assert!(here.recv_timeout(Duration::from_millis(50)).is_err());

        // A process that is not there when the watch starts (ended, and
        // reaped) is not watched. That a watched one ends the server when it
        // goes is a test of the process: test/resources.test.mjs.
        let mut child = std::process::Command::new("true").spawn().unwrap();
        child.wait().unwrap();
        assert!(!alive(child.id() as libc::pid_t));
        let not_there = watch(Some(child.id().into()));
        assert!(not_there.recv_timeout(Duration::from_millis(50)).is_err());
    }
}
