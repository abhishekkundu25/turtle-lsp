# 13: A workspace-diagnostics pass keeps its sweep

**What to build:** spec pattern 1 (A8-11, A8-5). In
`src/server/workspace_diagnostics.rs`: `Todo` keeps `all` and `accounted`
(files already received) through `stop_running` (~:199-217), skips them in
`wsdiag_start` (~:516), counts them in the cleanup (~:622-635), and resets
them in `invalidate_all`. `src/workspace/disk.rs` passes deleted folders and
SPARQL paths in `Effects.on_disk` (~:365-386); `wsdiag_disk_changed`
(~:471-485) clears `shown` below a deleted path. A plain `todo.all |= r.all`
is not enough (it restarts the pass per keystroke). A8-5: `reindex_disk_files`
(~:276-304) forgets each path whose read failed (`parse_files` ~:470-480), as
`src/workspace/sparql_files.rs` (~:169-178) does.

**Blocked by:** none. **Status:** ready-for-agent

Files: `src/server/workspace_diagnostics.rs`, **`src/workspace/disk.rs`** (~:276-304, ~:365-386, ~:470-480 only; not the scan), `src/server/review_tests.rs`, **`src/workspace/tests.rs`** (one new test near ~:1897 only).

- [ ] `src/server/review_tests.rs` (drives `wsdiag_start`/`wsdiag_chunk` directly): a pass with all and SPARQL, a `didChange` mid-pass, the pass resumes: a deleted file's and a deleted folder's diagnostics are cleared and the received files are not checked twice.
- [ ] `src/workspace/tests.rs`: a file made unreadable stops contributing its triples after reindex.
- [ ] fmt, clippy, lib unit tests, `test/workspace-diagnostics*.test.mjs` (the protocol file that covers the pull pass).
