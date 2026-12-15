# 11: One bad message does not end the server

**What to build:** spec part 3 (B1/S3/X-1 with its duplicate B1/S8/X1;
B2/T6/b2-T6-11).

**X-1.** `wire::read` (`src/server/wire.rs` ~:86-95) reads with
lsp-server's `Message::read` and ends the reader thread on its first
error. A body that `serde_json` cannot decode is such an error, so one
message with a lone UTF-16 surrogate escape (`"\ud83d"`, which
`JSON.stringify` writes for a split emoji) ends the process with exit code
1.

The server reads its own frames in `wire.rs`: the header lines, then
exactly `Content-Length` bytes. The stream is then at the next frame
whatever the body holds. The body is decoded in three steps:

1. As today (`serde_json` into `Message`). The good path makes no extra
   pass over the bytes.
2. If that fails: replace each lone surrogate escape with `�` in
   place and decode again. The replacement has the same number of bytes,
   and U+FFFD is one UTF-16 unit, as the lone surrogate was, so every
   position after it is the position the editor has. An escaped backslash
   before `u` (`\\ud83d`) is text, not an escape, and a valid pair stays.
3. If that fails too (not JSON, not a message, not UTF-8): send an error
   response with a null id (`-32700`, or `-32600` for JSON that is no
   message) and read the next frame.

How that answer leaves: lsp-server's `Response` cannot hold a null id (its
`id` field is mandatory), and the reader thread has only the inbox sender
today (`stdio`, ~:121-138). `Out` (~:29-37) gets one variant for an error
with no id, which `Out::write` frames as JSON text with `"id":null`; the
reader gets a clone of the `Out` sender and sends it. The writer still
writes everything in the order sent. It now ends when the server and the
reader are both gone; `IoThreads::join` (~:104-115) already waits for the
reader first, and a session that ends while the reader still waits on the
pipe skips the join (`end_session`, `src/server.rs` ~:512), as today.

Replace, not reject, for step 2: a `didChange` that is dropped leaves the
server's text behind the editor's, and every later edit lands in the wrong
place. That is the fault class this PR closes.

A header block that cannot be read (no `Content-Length`, a length that is
no number) still ends the session: there is no next frame to find. The body
is read as it comes (`take(len)`), not into a buffer of `len` bytes made
first.

**b2-T6-11.** `initialize_finish` (~:195-206) takes exactly one message
after the `initialize` answer. It becomes a loop like `initialize_start`
(~:167-190): `initialized` ends it, `exit` ends the session, any other
notification (`$/cancelRequest`, `$/setTrace`) is dropped, and a request is
answered `ServerNotInitialized`.

Not in this ticket: guards around more phases of the main loop (O12 of the
plan has no audit row and no repro).

**Blocked by:** none. **Status:** todo. **Size:** M (about 120 source
lines: the frame reader 40, the repair 40, the two loops).

Files: **`src/server/wire.rs`**, `test/protocol-errors.test.mjs`.

- [ ] Red, X-1: `test/protocol-errors.test.mjs`, "a lone surrogate in a
  message does not end the session", with its `session()`
  (~:36): a `didOpen`, then a `didChange` whose text holds `\ud83d` alone,
  then `hover`: the hover is answered, the server's text has U+FFFD at
  that place (a second ranged `didChange` after it lands where the editor
  put it, read back through `documentSymbol` or formatting), and the
  session ends cleanly. Fails on `main`: exit code 1, `malformed LSP
  payload` on stderr.
- [ ] The three `todo: "protocol:undecodable-body"` cases (~:226-237:
  invalid JSON, JSON that is no message, a body that is not UTF-8) are
  promoted: `todo` removed, they pass. `npm run test:node` fails on a
  `todo` that passes, so this is not optional. If `todo:
  "protocol:content-length-limit"` (~:250) passes with the new reader,
  promote it too; if not, leave it.
- [ ] Red, b2-T6-11: in the same file, "notifications between the
  initialize answer and initialized are accepted", beside `requests before initialize
  get ServerNotInitialized; initialize then works` (~:164): after the
  `initialize` answer send `$/cancelRequest`, then `$/setTrace`, then
  `initialized` and `hover`: answered. Fails on `main`: `expected
  initialized notification`, exit code 1. And `exit` in that place ends
  the process with code 1 and no panic.
- [ ] Class test, `src/server/wire.rs` unit test (beside
  `a_raw_result_reads_back_as_the_value` ~:755): for generated JSON
  messages with strings that hold lone high and low surrogates, valid
  pairs, `\\u` text and a lone surrogate as the last escape, the reader
  gives a message; each string has the same number of UTF-16 units as the
  one sent; a frame with none of them comes out as lsp-server's
  `Message::read` gives it (differential, as `lsp_server_frame` ~:590
  does for writing).
- [ ] The process still ends in each way it ends today, with the reader
  holding a sender: `exit` after `shutdown` (code 0), `exit` alone (1),
  stdin closed (1), `shutdown` and no `exit` (the tests at ~:177-193 and
  `tests/server_lifecycle.rs` pass unchanged; `test/resources.test.mjs`
  finds no process left).
- [ ] The header rows of the `garbage` table (~:203-211) still end the
  session with code 0 or 1 and no signal.
- [ ] fmt, clippy, lib unit tests, `test/protocol-errors.test.mjs`, `test/protocol.test.mjs`, `test/resources.test.mjs`.
