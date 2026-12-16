# 09: A cross-file request waits for the parses it depends on

**What to build:** `ensure_indexed` (`src/server.rs` ~:1451-1458) makes
every request wait once for the initial index. Two other states leave the
index behind the workspace, and a request that looks across files then
answers from stale closed files. `ensure_indexed` is not the place for
them: `handle` calls it for every request (~:984), and so do the held hover
(~:767), a fetched context (~:1283) and a settings change (~:1353, ~:1361).
Add `Server::settle_cross_file`, called only at the top of the request arms
that read other files (`Server::request`, ~:1640-1880: rename and prepare
rename, references, definition, type definition, implementation, workspace
symbol, type hierarchy).

- `A1/S9/S9-8` (dup `A1/A5/A5-7`): after a `prefixes.ttl` is saved, the
  stale files are parsed on a thread (`reindex_in_background`, ~:1215-1240)
  and merged later (`reindexed`, ~:1242-1255). A rename sent in that window
  leaves out the closed files that use the term. `server::index::Index`
  (`src/server/index.rs`) counts the reparses in flight;
  `settle_cross_file` receives from `reparsed_rx` and merges (through
  `reindexed`) until the count is zero.
- `B2/T1/b2-T1-12`: an unsaved edit of an open JSON-LD context file
  invalidates only its open users (`context_changed(uri, false)`,
  `src/workspace/contexts.rs` ~:217-235, called from `edited`,
  `src/workspace.rs` ~:556). A rename started in the context then skips the
  closed users, because term identity holds the key's byte span. The
  workspace remembers the open context files edited since their closed users
  were parsed; a new `Workspace::settle_contexts() -> Effects` parses those
  users again (the loader already reads the open text first:
  `DocContexts::file`, ~:88-95). `settle_cross_file` calls it and applies
  what it returns. A keystroke in a context file still parses no closed
  file.
- Plan item P6, no audit ID: `context_changed` returns at once when no
  document uses any context (`context_uses` is empty), so an edit in a
  workspace with no JSON-LD pays nothing for it (one line).

Requests that do not look across files (hover, completion, document
symbols, formatting, diagnostics) do not call it and do not wait.

**Blocked by:** 06 (`reindexed` and `merge_index` apply returned
`Effects`); `audit-fix-01/12-doc-key` (the keys of `self.open` are made by
`workspace::uri::normalize_uri`, which keeps the query and the fragment
after that ticket; a context file's key is made by
`workspace::uri::file_key`; no `DocKey` type lands). **Status:** done. **Size:** M (about 100 lines).

Files: `src/server/index.rs`, `src/server.rs` (`reindex_in_background` ~:1215-1240, the new `settle_cross_file` beside `ensure_indexed` ~:1451-1458, one call in each cross-file arm of `request` ~:1640-1880), `src/workspace/contexts.rs` (~:217-235 and the new method), `src/workspace.rs` (one field), `src/server/tests.rs`, `src/workspace/tests.rs`, `test/prefix-rename.test.mjs`, `test/jsonld.test.mjs`.

- [ ] Red first, `A1/S9/S9-8`: `test/prefix-rename.test.mjs`, "a rename sent with the save of prefixes.ttl edits every file that uses the term": 200 files below the `prefixes.ttl`, `didSave` and `textDocument/rename` written to the server together. Fails on `main` before the fix (only `b.ttl` is edited). Repro: `$SP/audit2/repro/fable-S9/e14b.mjs <tree> 200 wait`.
- [ ] `src/server/tests.rs` (`threaded()`), `references_and_definition_wait_for_a_prefix_reparse_too`, and `a_hover_during_a_prefix_reparse_does_not_wait`: with the reparse held back by the test, a hover, a completion and a document-symbol request are answered, and a rename is answered only after the reparse is let go.
- [ ] Class test at this seam: `src/server/tests.rs`, `every_request_that_reads_other_files_settles_first`: a table of every request method the server answers, marked "reads other files" or not by hand; with a reparse held, exactly the marked ones wait. A new cross-file request added without the call fails it.
- [ ] Red first, `B2/T1/b2-T1-12`: `test/jsonld.test.mjs`, "renaming a term in a context with an unsaved edit renames it in the closed files that use the context". Fails on `main` before the fix (`closed.jsonld` keeps `"name"`). Repro: `$SP/audit3/repro/b2-T1/live.mjs`.
- [ ] `src/workspace/tests.rs`, `an_edit_to_an_open_context_parses_no_closed_file_until_asked`: `INDEX_PASSES` (`src/workspace.rs` ~:266) does not move on `change_doc`; it moves once on `settle_contexts`, and a second call does nothing.
- [ ] The class test is the replay oracle of ticket 11 (requests after any event order equal a fresh workspace).
- [ ] fmt, clippy, lib unit tests, `timeout 120 cargo test --release --locked --test server_lifecycle`. The keystroke rows of `bench/perf.mjs`, with `jsonld-contexts-keystroke`, do not move.
