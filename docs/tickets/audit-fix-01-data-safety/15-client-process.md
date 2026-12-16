# 15: The server ends when the client process is gone

**What to build:** spec part 3 (B2/T6/b2-T6-16). The `initialize` request
names the client's process (`processId`), and the protocol asks the server
to exit when that process is gone. `Server::configure` parses the field
and never reads it (`src/server.rs` ~:244). When the editor is gone and a
bridge keeps the pipe open, the server stays: an orphan process (the
repository's resource rule: no orphaned servers).

A watcher thread (named, started in `run` ~:463-505 through
`std::thread::Builder`) asks every 3 seconds whether the process is alive
and, when it is not, sends on a channel that `main_loop` selects on
(~:667-674, one new arm). The session ends as `Ended::ClientGone` (exit
code 1), and `end_session` (~:507-520) does not join the reader, which
still waits on the pipe, as for `Ended::ShutdownTimedOut`. A `processId`
of `null`, or the browser build, starts no watcher.

**Decision N1 (new; needs the maintainer's yes).** How to ask whether a
process is alive. The crate has `#![deny(unsafe_code)]` (`src/lib.rs`
~:186) and no direct dependency for it.

- Recommended: `libc::kill(pid, 0)` on Unix, in one function with
  `#[allow(unsafe_code)]`, as `src/clock.rs` (~:19) does for its one
  import. `libc` becomes a direct `cfg(unix)` dependency; 0.2.190 is in
  `Cargo.lock` already, so no crate is added to the tree. Windows gets no
  watcher in this PR (follow-up: `OpenProcess` and `WaitForSingleObject`
  through `windows-sys`, also in the lock file).
- If no: `std::os::unix::process::parent_id()` only, with no unsafe code
  and no dependency. It ends the server when its parent is gone, which
  covers an editor that starts the server itself and not the audit's
  bridge case. The finding then stays open, narrowed, in the follow-ups.

**Blocked by:** 11 (lane order; both touch the session's start and end).
**Status:** todo. **Size:** M (about 70 source lines).

Files: **`src/server.rs`** (`configure`, `run`, `end_session`, one `select!` arm), `src/server/client_process.rs` (new, with its `mod` line), `Cargo.toml`, `Cargo.lock`, `web/engine/Cargo.lock` (the dependency list of its `turtle-lsp` entry gains `libc`, as it has `mimalloc` and `ureq`; builds use `--locked`), `test/resources.test.mjs`.

- [ ] Red: `test/resources.test.mjs`, "the server exits when the client
  process named in initialize is gone" (raw server and `test/procs.mjs`
  `leftRunning`, as its other tests): start a child process that only
  sleeps; `initialize` with its pid; end the child; keep the server's
  stdin open. Expected: the server exits with code 1 within 10 seconds
  and nothing of it is left running. Fails on `main` (the repro
  `$SP/audit3/repro/b2-T6/parent.mjs`: still answering after 6 seconds).
  Skipped on Windows under the recommended answer.
- [ ] `processId: null` and a `processId` of a live process (the test
  runner, as `test/lsp-client.mjs` ~:207 sends) keep the server running:
  the existing suites are that test.
- [ ] An idle server stays idle: the idle-CPU test of
  `test/resources.test.mjs` passes unchanged (one `kill(pid, 0)` every 3
  seconds).
- [ ] `cargo build --release --locked` and `node web/build.mjs` (which
  builds `web/engine` with its own lock file) both pass;
  `test/versions.test.mjs` passes.
- [ ] The watcher module names no `lsp_types` and nothing of `server`
  but the channel it is given; the `boundaries` test passes.
- [ ] fmt, clippy, lib unit tests, `cargo test --test server_lifecycle`, `test/resources.test.mjs`, `test/protocol-errors.test.mjs`.
