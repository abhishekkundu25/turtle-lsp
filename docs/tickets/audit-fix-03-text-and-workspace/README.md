# Tickets: audit fix PR 03, text and workspace

Spec: [docs/specs/audit-fix-03-text-and-workspace.md](../../specs/audit-fix-03-text-and-workspace.md).
Findings: [all-bugs.tsv](../../audits/2026-12-15/all-bugs.tsv), by `audit/report/id`;
plan: [ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md) (old PRs 6, 7 and 8: F1b, F2b, F2c).
Lock files in **bold**. Integration branch: `fix/audit-03-text-and-workspace`.
PR wave B (built at the same time as PRs 04 and 05, after PRs 01 and 02).

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [The test client reads a large response in linear time](01-lsp-client-framer.md) | — (CI gap 1) | done (a0255a83) | — | `test/lsp-client.mjs`, `test/harness.test.mjs` |
| 02 | [One line-break rule for the readers](02-line-ends-seam.md) | `A1/S1/S1-2` (+dup `A1/A1/A1-02`), `B2/T4/b2-T4-8`, `A1/A1/A1-09` | done (2d8e8f52) | — | `src/syntax/lines.rs` (new), `src/syntax/mod.rs`, `src/syntax/parser.rs`, `src/syntax/sniff.rs`, `src/syntax/names.rs`, `src/query/mod.rs`, **`src/analysis.rs`** (`starts_line` deleted), `src/features/refactor.rs`, `src/features/quickfix.rs`, `src/imports/ntriples.rs`, `src/syntax/parser/tests.rs`, `src/query/tests.rs`, **`tests/line_ends.rs`** (new) |
| 03 | [The formatter and the folds use the same line breaks](03-layout-and-folds.md) | `A1/A1/A1-10`, `A1/S1/S1-3` (+dup `B1/S2/S2b-7`), `A1/S2/S2-4`, `B2/T4/b2-T4-4`, `B2/T4/b2-T4-7` | done (585ff02a) | 02 | `src/layout/doc.rs`, `src/layout/printer.rs`, `src/features/symbols.rs`, `src/sparql/features/outline.rs`, `tests/format.rs`, **`tests/line_ends.rs`** |
| 04 | [Every ranged change applies, in linear time](04-positions-and-versions.md) | `A1/S9/S9-3`, `B2/T4/b2-T4-1`, `B2/T4/b2-T4-2`, `B2/T6/b2-T6-8` | done (04c03c05) | — | **`src/analysis.rs`** (~:904-980), **`src/workspace.rs`** (`change_doc`), `src/workspace/document.rs`, **`src/server.rs`** (~:1538), **`src/workspace/tests.rs`**, **`test/protocol.test.mjs`** |
| 05 | [The browser host and the Toolbox place an edit where the engine does](05-browser-positions.md) | `B2/T10/b2-T10-14`, `B2/T10/b2-T10-6` | done (29ddb321) | `audit-fix-02/08-host-recovery` (and `13-worker-host`, if it was built) | `web/app/text.js`, `web/app/lsp-host.js`, **`web/app/app.js`** (~:576), `web/test/host.test.mjs`, **`web/test/toolbox.test.mjs`** |
| 06 | [Merging an index says what must be parsed again](06-index-merges-return-effects.md) | `A1/S9/S9-9`, `B1/S9/B1-S9-7` | done (b3b77de5) | — | **`src/workspace/disk.rs`** (~:168-270), **`src/server.rs`** (`reindexed`, `merge_index`), **`src/workspace/tests.rs`**, `src/server/review_tests.rs` |
| 07 | [A deleted folder takes everything it held](07-folder-deletes.md) | `B2/T6/b2-T6-12`, `A1/S9/S9-5`, `A1/S9/S9-6`, `B2/T7/b2-T7-11` | done (fa4ce41c) | 08 (lock only) | **`src/workspace/disk.rs`** (~:339-387), **`src/server.rs`** (`watched_files_changed`), **`src/workspace/tests.rs`**, `test/imports.test.mjs` |
| 08 | [A prefixes.ttl has a saved state and a live state](08-prefix-file-state.md) | `B1/S9/B1-S9-5`, `B1/S9/B1-S9-6`, `A1/S9/S9-7`, `A1/A5/A5-6`, `A1/A5/A5-2` | done (0c3a59fe) | — (`audit-fix-01/12-doc-key`) | **`src/workspace/prefixes.rs`**, **`src/workspace/disk.rs`** (~:394-409), **`src/workspace.rs`** (`open_doc_from`, `edited`), **`src/workspace/tests.rs`**, `test/query-cli.test.mjs` |
| 09 | [A cross-file request waits for the parses it depends on](09-cross-file-barrier.md) | `A1/S9/S9-8` (+dup `A1/A5/A5-7`), `B2/T1/b2-T1-12` | done (c667772a, 30b83b36) | 06; `audit-fix-01/12-doc-key` | `src/server/index.rs`, **`src/server.rs`** (`reindex_in_background`, `settle_cross_file`, the cross-file arms of `request`), **`src/workspace/contexts.rs`**, **`src/workspace.rs`** (one field), `src/server/tests.rs`, **`src/workspace/tests.rs`**, `test/prefix-rename.test.mjs`, `test/jsonld.test.mjs` |
| 10 | [A clean check does not scan every file once per file](10-clean-batch.md) | `B2/T5/b2-T5-9` | done (e41b6b2b) | 04, 08, 09 (lock only) | **`src/workspace.rs`** (`knowledge`), **`src/workspace/prefixes.rs`** (two lines), **`src/workspace/contexts.rs`**, `src/batch.rs`, **`src/workspace/tests.rs`** |
| 11 | [Workspace replay oracle](11-workspace-replay-oracle.md) | — (class test of 06 to 09) | done (08fee961) | 06, 07, 08, 09 | `src/workspace/replay_tests.rs` (new), **`src/workspace.rs`** (one `mod` line) |
| 12 | [The file-kind table, as a fixture every client can read](12-file-kinds-fixture.md) | `B1/S9/B1-S9-8` | done (be2937b0) | — | `data/file-kinds.json` (new), `src/workspace/kinds.rs`, **`src/server.rs`** (~:98-102, ~:1588), **`test/protocol.test.mjs`** |
| 13 | [A prefix file has one name rule](13-prefix-file-name.md) | `B1/S9/B1-S9-1` | done (8ceca52b) | 08 | **`src/workspace/prefixes.rs`**, **`src/workspace/tests.rs`**, `test/cli.test.mjs` |
| 14 | [A closed query has one answer, whoever asks](14-closed-query-diagnostics.md) | `B2/T5/b2-T5-4`, `B2/T6/b2-T6-13` (+dup `B2/T5/b2-T5-5`) | done (7fd4af95, c2a6af90, ef2c105d) | — (`audit-fix-01/12-doc-key`) | `src/workspace/sparql_files.rs`, **`src/workspace/disk.rs`** (~:84, visibility), `src/server/workspace_diagnostics.rs`, `src/ide/mod.rs`, **`src/server.rs`** (~:1543), `test/workspace-diagnostics.test.mjs`, `tests/diagnostics_agree.rs` |
| 15 | [The VS Code and JetBrains manifests follow the table](15-client-manifests.md) | `B2/T8/b2-T8-18` | done (551f6a0c) | 12 | `editors/vscode/package.json` (~:433, ~:440), `editors/vscode/test/manifest.test.mjs`, `test/file-kinds.test.mjs` (new) |
| 16 | [VS Code for the Web sends the JSON contexts its documents name](16-web-json-contexts.md) | `B2/T8/b2-T8-10` | done (6c1f43ed, fd404852) | — | `editors/vscode/src/web/contexts.ts` (new), `editors/vscode/src/web/files.ts`, `editors/vscode/src/web/layers.ts`, `editors/vscode/src/web/handler.ts`, `editors/vscode/test/web-files.test.mjs`, `editors/vscode/test/web-layers.test.mjs`, `editors/vscode/test/web/suite.mjs` |
| 17 | [Neovim attaches and reads no modeline for every row](17-neovim-kinds.md) | `B2/T9/b2-T9-2`, `B2/T9/b2-T9-3` | done (40ddbf03, bd84b2b6) | 12 | `plugin/turtle_lsp.lua` (~:1-22), `test/nvim/spec.lua`, `test/nvim.test.mjs` (run only) |
| 18 | [The Toolbox and the browser Editor give a file one kind](18-browser-kinds.md) | `B2/T10/b2-T10-15` | done (e618fc30) | 12 | `web/app/files.js`, `web/app/editor-lsp.js`, **`web/app/app.js`** (~:41), `web/test/app-modules.test.mjs`, **`web/test/toolbox.test.mjs`**, `web/test/editor.test.mjs` |
| 19 | [Close-out, PR 03](19-close-out.md) | — | done (this close-out) | 01-18 | `CHANGELOG.md`, `ARCHITECTURE.md`, `AGENTS.md`, `docs/specs/web-extension.md`, the spec, this README |

Sizes (source lines only; tests may be larger): S: 01, 03, 05, 06, 12, 13,
15, 17, 18. S to M: 04, 07, 10, 14. M: 02 (mostly moved code), 08, 09, 16.
No ticket is L. 11 is test code only (about 400 lines).

## How the lock files stay apart

- **`src/analysis.rs`**: 02 deletes `starts_line` (~:782) and adds one
  `use` line at the top; its call sites (~:944, ~:978) do not change. 04
  edits `utf16_to_bytes`, `LineStarts::offset` and `replace` (~:904-980) and
  adds tests near ~:1373 and ~:1660. Separate hunks.
- **`src/workspace.rs`**: 04 edits `change_doc` (~:487-541) and the
  accessors (~:355-365); 08 edits the prefix-file branch of `open_doc_from`
  (~:438-480) and of `edited` (~:544-560); 09 adds one field; 11 adds one
  `mod` line at the end. 10 comes after 04, 08 and 09, because its helper
  replaces the lines that outdate an analysis inside their hunks.
- **`src/workspace/disk.rs`**: 06 edits `merge_initial_index` and
  `add_reparsed` (~:168-186, ~:237-270); 08 edits the two `open` guards of
  `files_changed` (~:394, ~:406-409); 07, after 08, edits `remove_under_any`
  (~:339-372) and the deleted-path test (~:379-387); 14 changes the
  visibility of `scan_reaches` (~:84).
- **`src/workspace/prefixes.rs`**: 08, then 13 (the name test) and 10 (two
  lines in `reset_open_below`).
- **`src/workspace/contexts.rs`**: 09 edits `context_changed` (~:217-235)
  and adds `settle_contexts`; 10, after it, routes the lines that outdate.
- **`src/server.rs`**: 04 edits one line of `pull_diagnostics` (~:1538);
  06 edits `reindexed` (~:1242-1255) and `merge_index` (~:1418-1446); 12
  deletes `WATCHED_FILES` (~:98-102) and changes one line of
  `register_watchers` (~:1588); 14 adds one line to `pull_diagnostics`
  (~:1543), five lines below 04's; 07 edits `watched_files_changed`
  (~:1184-1210); 09 edits `reindex_in_background` (~:1215-1240), adds
  `settle_cross_file` after `ensure_indexed` (~:1458) and one call in each
  cross-file arm of `request` (~:1640-1880). 07 and 09 are in adjacent
  functions: 07 lands first, and 09 rebases.
- **`src/workspace/tests.rs`**: every ticket adds its tests beside the
  named neighbour; no ticket edits an existing test except 06 (two tests
  gain the returned `Effects`).
- **`tests/line_ends.rs`**: 02 creates it; 03 adds the second test.
- **`test/protocol.test.mjs`**: 04 adds its test beside "a pull returns
  the diagnostics, then unchanged" (~:40); 12 beside "didChangeConfiguration
  without settings asks for the turtle section" (~:80).
- **`web/app/app.js`** and **`web/test/toolbox.test.mjs`**: 05 edits
  `showLocation` (~:576-582); 18 edits `isSparql` (~:41). New tests at
  separate places.

## Files that other PRs of wave B also edit

Made from the Files columns and the tickets' Files lines of the three
READMEs (`$SP/waveb/check2.py`). The numbers are ticket numbers.

| File | This PR | PR 04 | PR 05 |
|---|---|---|---|
| `src/server.rs` | 04: the version part of the result ID in `pull_diagnostics` (~:1538-1539); 14: one line there (~:1543); 12: `WATCHED_FILES` (~:98-102) and the glob line of `register_watchers` (~:1588); 06: `reindexed`, `merge_index`; 07: `watched_files_changed`; 09: `reindex_in_background`, `settle_cross_file`, one call in each cross-file arm of `request` | 16: the `disk` arm of `pull_diagnostics` (~:1540, between ticket 04's and ticket 14's lines); 11: `register_watchers` (~:1606) and the `Response` arm; 14: one call in `watched_files_changed`; 09 and 08: the symbol and code-action arms of `request` (ticket 09 here adds one call to the rename, references, definition, type-definition, implementation, workspace-symbol and type-hierarchy arms; PR 04 edits none of those); 02, 03, 06, 08, 10, 12, 13, 17, 20: other functions | — |
| `src/server/workspace_diagnostics.rs` | 14: `wsdiag_closed` (~:475-505) | 21: `Mirror` (~:285, ~:299-333); 19: the worker loop and `State` (~:70-84, ~:208-297) | — |
| `src/ide/mod.rs` | 14: `Session::find` (~:118-125) | 10: one builder flag on `Session` | — |
| `src/workspace.rs` | 04: `change_doc`, the revision; 08: `open_doc_from`, `edited`; 09: one field; 10: `knowledge`; 11: one `mod` line | 17: one accessor for the edit of a batch (beside `change_doc`) | — |
| `src/workspace/document.rs` | 04: the revision field | 17: the composed edit kept for the accessor | — |
| `src/server/tests.rs`, `src/server/review_tests.rs` | 09 and 06: new tests | 01, 02, 08, 09, 10, 11, 16, 17, 20: new tests | — |
| `editors/vscode/package.json` | 15: the two graph menu `when` clauses (~:433, ~:440) | 07: ~:84; 04: ~:279; 05: the 13 `scope` lines (~:238 to ~:343) | — |
| `editors/vscode/test/manifest.test.mjs` | 15: new tests at the end | 05: ~:75-91 and a test near ~:235; 07: ~:210-220 | — |
| `editors/vscode/test/web/suite.mjs` | 16: two new checks and fixture files | 07: the Run query check (~:225-233) | — |
| `editors/vscode/src/web/handler.ts` | 16: the `diagnostics` event (~:117) | 06: one new notification (PR 02 lands before both, with or without its optional `WorkerHost`) | — |
| `editors/vscode/src/web/files.ts` | 16: two call sites (~:74-79, ~:101-104) and one watcher (~:120-126) | — | 06: `sendAll` (~:68-97), `changed` (~:99-111), the delivery event |
| `plugin/turtle_lsp.lua` | 17: the two extension lists (~:1-22) | — | 08, 09: `start_xml` (~:35-70) and new code after ~:96 |
| `test/nvim/spec.lua` | 17: new checks | — | 08, 09: new checks |
| `docs/specs/web-extension.md` | 19 | — | 17 |
| `CHANGELOG.md`, `ARCHITECTURE.md`, `AGENTS.md` | 19 | 23 | 17 |

Where hunks touch, and who rebases: `pull_diagnostics` (three single-line
edits within six lines: tickets 04 and 14 here, ticket 16 of PR 04);
`src/workspace.rs` and `document.rs` near `change_doc` (ticket 04 here,
ticket 17 of PR 04); `files.ts` (`sendAll` and `changed`: ticket 16 here
keeps its logic in the new `contexts.ts` and adds two call lines; ticket 06
of PR 05 rewrites parts of both functions). The PR that merges second
rebases those hunks. Everything else in the table is in separate functions
or is new tests.

## Waves

The machine has 12 cores; each wave runs at most 8 slices.

1. **A:** 01, 02, 04, 06, 08, 12, 14, 16 (the three seams: `syntax::lines`,
   `Effects` from merges, the fixture; and the largest).
2. **B:** 03, 05, 07, 09, 13, 15, 17, 18 (05 also waits for PR 02).
3. **C:** 10, 11.
4. **D:** 19, after the full validation.

## Open choices in the tickets

The maintainer decided all four as recommended, and the tickets were built
so.

None is one of the eight decisions of ROOT-CAUSE-PLAN.md section 6. Each
has a recommendation the ticket is written for, and says what changes
otherwise.

- **03-A (ticket 04):** a `didChange` with a lower version is refused; the
  result ID counts accepted changes.
- **03-B (tickets 12, 18):** the SPARQL extensions are read in any letter
  case, like every other extension.
- **03-C (ticket 13):** the name `prefixes.ttl` is exact on every volume.
- **03-D (ticket 16):** the extension finds the JSON contexts; no protocol
  change.

## Departures

The maintainer accepts no performance regression against `main`: a
changed hot path is no slower than `main` within the run-to-run spread.
The scaling budgets of the spec (double the input, at most 2.2 times the
time) stay, as tests named `timing_`, but a fixed path that takes a few
milliseconds gives a ratio that is mostly cache noise. So those tests
allow 2.2 times plus a constant: 20 ms for the frame reader (01), 1 ms and
5 ms for the two batches of 04.

Lane 03a (tickets 01 to 05 and 18):

- **01.** The fixed reader takes 1 to 3 ms for the test's responses, so the
  test allows 2.2 times + 20 ms. On `main`: 146.7 ms for 16 MiB, 579.8 ms
  for 32 MiB (3.95 times).
- **02.** `syntax::names::newline` and `features::refactor::line_content_end`
  stay as `pub(crate) use` aliases of `lines::eol` and `lines::line_end`:
  their callers are in files the ticket does not name. `lines::has_break`
  reads a word at a time: two `memchr` passes cost 3% on an N-Triples
  parse, the word-at-a-time scan takes 7.0 ns per statement (`main`:
  7.9 ns).
- **04.** `LineIndex::utf8_col` saturates too (one line outside the
  ticket's hunk), so `offset_in` no longer returns `None` for a column near
  `u32::MAX` on a wide line; the test's reference wrapper maps its `None`
  to `u32::MAX`. `clamped` adds with `saturating_add` (on `wasm32`,
  `start + u32::MAX` wrapped). A refused `didChange` writes no log line:
  the workspace has no log channel, and the ticket's part of `server.rs`
  is one line. The two timing tests allow 2.2 times + 1 ms and + 5 ms: the
  fixed batches take 0.25 ms and 2.3 ms, and the ratio alone is 2.25 to 2.3
  from cache effects. On `main`: 265 ms to 1.076 s, and 126.5 ms to 494 ms.
- **03.** The existing test
  `a_lone_carriage_return_ends_a_line_only_for_sparql` held the old rule:
  it is now `a_line_ends_at_lf_crlf_and_a_lone_cr_for_both_languages`. Not
  changed, as no effect was found: `Printer::new` picks `\r\n` or `\n`
  (CR-only text is formatted with `\n`), and `Printer::write` counts the
  column after a `\n` only.
- **05.** Beyond the ticket: `offsetOf` also moves a column inside a
  surrogate pair to the pair's start, and `change` in `web/app/lsp-host.js`
  takes a range that ends before it starts as the range between its ends,
  as the engine does (the class test found it at seed 3: the host
  duplicated text). The reference `spliced` in `web/test/host.test.mjs` and
  one round-trip assertion in `web/test/app-modules.test.mjs` follow the
  engine's clamp.
- **18.** Written on the lane's branch against ticket 12's table, which
  another lane built. Its tests "a query file is a query whatever the case
  of its extension" (`web/test/toolbox.test.mjs`) and "the browser's file
  kinds are the table's" (`web/test/app-modules.test.mjs`) were red there
  until 12 was merged; they pass here (Validation).

Lane 03c (tickets 12, 15, 16 and 17):

- **12.** The existing watcher test in `test/protocol.test.mjs` compared
  substrings of the glob (`*.ttl`), which a character class does not hold:
  its loop now asks whether a name is watched. The new test is in the
  file-watchers block (it needs the watch capability), not beside ~:80.
- **16.** The contexts are read after the walk of the RDF files, within
  the budget that is left; the batch mapping only collects the references.
  The `.json` watcher reads again any context a document names, also one
  made after the start, not only one already sent. "A context file is
  opened as JSON-LD and its diagnostics stay in the worker" runs the real
  engine through `createHandler` (`editors/vscode/test/web-layers.test.mjs`).
  `contextRefs` costs about 56 ms on a 19 MB JSON-LD text (`JSON.parse`
  about 29 ms, the walk about 3 ms; `check` of that file natively takes
  0.71 s), in the browser entry only. `fd404852` makes the walk a loop: a
  document nested past the call stack threw out of the batch and stopped
  every later batch of the workspace.
- **17.** `bd84b2b6`: the any-case patterns have a negative priority, so a
  user's own file type for a lower-case extension still wins.

Sizes over the estimate (source lines, tests not counted): 08 added 211
and deleted 90 (estimate about 150; most of it `src/workspace/prefixes.rs`,
which holds both states); 16 added 145 and deleted 11 with its loop fix
(about 120); 17 added 35 and deleted 15 (about 25); 18 added 55 and
deleted 7 (about 25; `kindOf` is the table written out).

Lane 03b (tickets 06 to 11, 13 and 14):

- **08, the live state.** It is `Workspace::live_prefixes` (by directory)
  beside `PrefixEntry` (the saved state), not a field of it. An open
  `prefixes.ttl` that is not on disk must not hide the saved one above it
  from the closed files. So the closed files look up the file on disk
  (cached by directory, as before) and the open documents the nearest of
  the open one and the one on disk. No cache is cleared when a
  `prefixes.ttl` is opened or closed.
- **08, the saved state is the file's.** A save reads the file, not the
  buffer. Two existing tests follow the model:
  `an_edit_to_an_open_prefix_file_reaches_open_documents_now_and_indexed_files_on_save`
  writes the file before `save_doc`, and
  `analyses_after_edits_match_a_fresh_open` opens a `prefixes.ttl` whose
  prefix its text does not use (an unsaved one now supplies its prefixes).
- **08, what is outdated.** `reset_open_below` outdates only the open
  documents whose prefixes differ now from those of their analysis, on
  every path (an edit, a save, a close, a disk event).
- **07.** A deleted path that was an indexed file is not tried as a folder.
  The server resolves the imports again for every `Deleted` event, not only
  for a folder: it cannot tell the two apart.
- **09.** The table test reads the arms of `Server::request` from the source
  text to hold the table complete. The requests of `src/extensions/` are
  not in it and do not settle. A disk event for an open context file reads
  the file only while the context is unsettled (the echo of a save parses
  nothing twice). Commit `30b83b36`, found by the oracle: a closed user that
  the index thread or a reparse parsed while its context file was open is
  marked for `settle_contexts`.
- **13.** A link named `prefixes.ttl` is still a prefix file: for a link
  the directory is listed for the exact name.
- **14.** `Session::find` gives a closed query to every request, not only
  to the pull. `scan_reaches` needed no change of visibility.
  `closed_files_agree` drives the stdio binary (`Embedded` has no
  workspace-diagnostics pass); `TURTLE_LSP_BIN` names another binary.
- **10.** `Workspace::stale` is the one writer of the set; `edited` calls it
  after an open or a change (no line inside `change_doc`).
  The ticket's timing test (double the files, at most 2.2 times the time)
  gave 3.66 on the macOS job of CI for work that is linear: by count, and
  by processor time from 8,000 to 64,000 files (1.8 to 2.3 per doubling).
  It is now `a_clean_check_looks_at_each_file_once`, which counts the
  documents that `knowledge()` looks at (`KNOWLEDGE_LOOKS`; 251,000 for
  500 files with the old scan, 500 now), and
  `timing_a_clean_check_of_40000_files_is_quick`, a wide budget by the
  clock for any other quadratic part.
- **11, controls.** One fix disabled in the working tree at a time, default
  run (`REPLAY_SEED=1592591121 REPLAY_ITERS=2000`): the random test fails
  at the sequence named (`REPLAY_ONLY`), and the fixed case of the finding
  fails too.
  The numbers are those of the generator after the review of the PR (it
  publishes diagnostics between events, works in `sub/` in half of the
  sequences, and asks at the end what a new file in each folder would
  read) and after the failure of the Windows job of CI (its clock does not
  move: every write has one modification time, and the texts are no
  longer padded to lengths that differ, so a file's stamp says nothing of
  what it holds).
  - 07: a folder named as a file, 21; its prefix file, 954; its context
    file, 81.
  - 08: closed files read the live prefixes, 82; an entry that a lookup
    read counts as announced, 122; the disk event of an open `prefixes.ttl`
    is skipped, 43.
  - 06: the merge does not compare prefixes, 158; nor contexts, 231.
  - 09: an edit does not mark its context, 95; a user parsed off the main
    loop is not marked, 15.
  - Review finding 3 (a deleted folder keeps the directory cache of an
    open `prefixes.ttl` whose saved state was never read): the default run
    does not reach it. The generator does, about once in 15,000 sequences
    (`REPLAY_SEED=5 REPLAY_ITERS=20000 REPLAY_ONLY=6653`,
    `REPLAY_SEED=6 REPLAY_ITERS=20000 REPLAY_ONLY=16783`); the fixed case
    `a_deleted_folder_forgets_which_prefix_file_served_it` holds it in
    every run.
  - The Windows job of CI, sequence 186 of the default run (a
    `prefixes.ttl` saved, then written again with other text of the same
    length within one tick of the clock; `prefix_file_announced` compared
    the modification time and the length): with an announced state trusted
    without reading the file, the default run fails at sequence 2. On
    macOS, whose clock counts nanoseconds, the sequence of CI passed
    before the fix.
  - Found by the still clock: a `prefixes.ttl` deleted and made again as
    it was, with a document below analyzed in between
    (`search_prefix_file` voids the announced state of a file it walks
    past). With that disabled the default run passes; the generator
    reaches it about once in 10,000 sequences
    (`REPLAY_SEED=3 REPLAY_ITERS=40000 REPLAY_ONLY=2572`), and the fixed
    case `a_prefix_file_gone_and_back_as_it_was_reaches_what_was_read_meanwhile`
    fails.
  - `A1/A5/A5-2` and `A1/A5/A5-6` are rules that a fresh workspace shares,
    so the random test cannot see them: their fixed cases assert the rule
    itself and fail with the fix disabled.
  - `A1/S9/S9-8` is the server's barrier (class test:
    `every_request_that_reads_other_files_settles_first`); the oracle's
    driver settles as the server does. `B2/T7/b2-T7-11` is the server's
    too: the generator writes and deletes the catalog and its folder, and
    the workspace has nothing to compare for it.

## Follow-ups

- The server asks the browser host for a context it lacks (choice 03-D's
  other option), if the walk misses a case.
- The JetBrains `plugin.xml` patterns are lower-case (plus `*.TTL`); whether
  the IDE matches them in any case was not audited. Ticket 15 checks the
  set of extensions, not the case.
- `Workspace::set_context_loader` and `set_network`
  (`src/workspace/contexts.rs` ~:132-160) parse indexed files inline and
  return nothing. The plan lists them with the mutators that should return
  `Effects`; no finding needs it, so it is not in scope.
- A `workspace::deps` module (the plan's name) was not made: the two new
  facts (reparses in flight, open contexts not yet settled) are one counter
  and one set. Make the module if a third dependency kind comes.
- UTF-8 positions in the browser host (ticket 05 pins UTF-16).

From lane 03a (01 to 05, 18):

- The callers of the aliases `syntax::names::newline` and
  `features::refactor::line_content_end` (02) can call `syntax::lines`
  directly; then the aliases go.
- `isQuery` in `web/app/query-pane.js` is a fourth list of extensions
  (`.rq` and `.sparql`, not `.ru`): the Run Query command of the browser
  Editor does not follow `kindOf` (18).

From lane 03b (06 to 11, 13, 14):

- The requests of `src/extensions/` (`turtle/graph`, `turtle/query`) are
  not in the table of `every_request_that_reads_other_files_settles_first`
  and do not call `settle_cross_file` (09). A graph or a query sent while a
  prefix reparse is in flight reads the closed files as they were.
- A JSON-LD context file counts wherever it is, also in a hidden or a
  skipped folder (`.ctx/`, `node_modules/`). `files_changed`
  (`src/workspace/disk.rs` ~:465) tries a deleted path as a folder only in
  the watched area, so one `Deleted` event for such a folder does not
  reach the documents that use a context below it (07 handles the folders
  the scan looks into).
- The replay oracle reaches review finding 3 about once in 15,000
  sequences; its default run has 2,000. The nightly run of `ci.yml` could
  set `REPLAY_ITERS`, as it sets `CHAOS_ITERS`.

From lane 03c (12, 15 to 17):

- `xml_patterns` in `plugin/turtle_lsp.lua` (~:93) still lists `.owl`,
  `.rdf` and `.owx` by hand (PR 05 edits that hunk); it can come from the
  `served` table.
- In `editors/vscode/src/web/contexts.ts`, a context is keyed by the URI
  that `new URL(ref, uri).href` gives, and `files.ts` keys a sent file by
  `Uri.toString()`. For a name with `@`, `[`, `]`, `+` or `!` the two
  differ (checked with `vscode-uri`: `a@b.json` against `a%40b.json`), so
  such a context is not found among the files sent. Whether it is then
  sent twice, or under a URI the server does not ask for, is open: no test
  has such a name.
- The JetBrains Gradle tests were not run in the lane (`--offline` fails
  without the cached IDE); the lane changed no JetBrains source, and
  `test/file-kinds.test.mjs` reads `plugin.xml`.

## Validation (16 December 2026)

The checks ran on `ef2c105d`, the last code commit (this close-out changes
documents only), one at a time, each test run under `timeout 120`. Native
builds were release builds without LTO, as in CI's test jobs. No other
run of this worktree was active; the machine's load average was 2.0 to
5.2.

| Check | Result |
|---|---|
| `cargo fmt --check`, Clippy on all targets with warnings denied | Passed |
| Library unit tests (`--skip timing_`) | 1,753 passed, the replay oracle's random run (`the_workspace_after_any_event_order_is_a_fresh_workspace`, default seed) and its fixed cases among them |
| `timing_` tests, one thread | 69 passed |
| Public interface (`--doc`) | 1 passed |
| `tests/chaos.rs` | 71 passed |
| `tests/line_ends.rs`, `format`, `diagnostics_agree`, `server_lifecycle` | 3, 19, 3 and 7 passed |
| `tests/corpus_edits.rs`, with the public corpus | 4 passed |
| `node web/build.mjs` | Passed: engine 3.8 MB gzipped of 3.9 MB |
| The 23 files of `web/test`, one at a time; `editor.test.mjs` in four parts by `--test-name-pattern` (12, 12, 12 and 9 of its 45 tests) | 366 passed, 0 failed. Lane 03a's two tests that were red on its branch until ticket 12 came pass: "a query file is a query whatever the case of its extension" (`toolbox.test.mjs` and `editor.test.mjs`) and "the browser's file kinds are the table's" (`app-modules.test.mjs`) |
| The Node files the tickets touched: `cli`, `file-kinds`, `harness`, `imports`, `jsonld`, `prefix-rename`, `protocol`, `query-cli`, `workspace-diagnostics` | 230 passed |
| Neovim: `nvim`, `nvim-plugin`, `nvim-build-handles` | 47, 11 and 1 passed |
| `editors/vscode`: its Node test files | 164 passed |
| `editors/vscode`: `npm run build`, `npm run test:web` (VS Code for the Web in Chrome) | 15 of 15 checks passed, the two JSON-context checks of ticket 16 among them; no Chrome process left |
| Processes, temporary files and tracked files after the runs | No server of this tree left running; the Node, browser and VS Code runs added no folder to the system temp folder; no tracked file changed |
| `python3 -I docs/audits/2026-12-15/coverage.py`, the Coverage script below | Both passed: 37 bugs, 0 critical, 3 high, 25 medium, 9 low, in 19 tickets. Each of the 37 IDs and each of the 4 duplicates is under Unreleased in `CHANGELOG.md` once, each duplicate beside its primary |
| The tests that read these documents, run on the close-out commit: `test/versions.test.mjs`, `editors/vscode/test/settings-schema.test.mjs` | 11 passed and 1 skipped (`RELEASE_TAG` not set); 5 passed |
| `bench/perf.mjs` against `main` | Not run here: the maintainer runs it |
| The other Node files of `npm run test:node`, `npm run test:latency`, the other integration files of `tests/`, the VS Code suite inside desktop VS Code, the JetBrains Gradle tests | Not run (CI runs them) |

Performance measured in the lanes (alternate runs of `main` and the
branch, loaded machine; the bench is the maintainer's):

- 04, keystroke rows `big-file`, `big-labels`, `big-trig`, 10 alternated
  runs at load 24: p50 14.5 / 12.1, 17.9 / 17.8, 13.1 / 14.6 ms (`main` /
  branch), spread 6 to 19 ms. `change_doc` alone, 8 rounds of 300 keys:
  p50 39 µs / 41 µs, range 32 to 46 µs for both.
- 03, at load 25: format of 5 MB of Turtle, minimum 66 to 87 ms / 64 to
  94 ms (noise); folds 11 to 15 ms / 4.4 to 5.0 ms.
- 09, shipped profile, load 11 to 20, 12 alternated runs (median of the
  p50s): keystroke 1.9 / 1.9 ms; JSON-LD keystroke and definition 0.1 /
  0.1 ms; index merged 25.8 / 26.3 ms.
- 10, shipped profile, load 10 to 12: keystroke median 1.8 / 1.9 ms (first
  quartile 1.7 / 1.7, minimum 1.6 / 1.6) over 30 runs; index merged 24.4 /
  23.8 ms; `didOpen` 8.7 / 8.9 ms; `check-cli` 55.7 / 55.4 ms over 12 runs.

## Coverage

37 distinct bugs: 0 critical, 3 high, 25 medium, 9 low (with the accepted
correction: `A1/S9/S9-3` is medium), and 4 merged duplicate rows that go
with their primaries (`A1/A1/A1-02`, `B1/S2/S2b-7`, `A1/A5/A5-7`,
`B2/T5/b2-T5-5`). They are the 14, 14 and 9 bugs of old PRs 6, 7 and 8; the
split from PR 01 follows the order of the plan's ID lists, and PR 01's
README holds the other side (`B1/S3/X-2` is there, `B1/S9/B1-S9-5` is
here).

Checked with the script below (run from the repository root): each ledger
ID is in exactly one Findings cell of this table, and no other ID is.

<details><summary>Coverage script</summary>

```python
import csv, re
from collections import Counter
LEDGER = """A1/S9/S9-3 A1/S1/S1-2 B2/T4/b2-T4-1 B2/T4/b2-T4-2 B2/T4/b2-T4-8 B2/T6/b2-T6-8 B2/T10/b2-T10-6
B2/T10/b2-T10-14 A1/S1/S1-3 A1/S2/S2-4 A1/A1/A1-09 A1/A1/A1-10 B2/T4/b2-T4-4 B2/T4/b2-T4-7
A1/S9/S9-8 B2/T1/b2-T1-12 A1/S9/S9-5 A1/S9/S9-6 A1/S9/S9-7 A1/S9/S9-9 A1/A5/A5-2 A1/A5/A5-6 B1/S9/B1-S9-6
B1/S9/B1-S9-7 B2/T6/b2-T6-12 B2/T7/b2-T7-11 B2/T5/b2-T5-9 B1/S9/B1-S9-5
B2/T8/b2-T8-10 B1/S9/B1-S9-1 B2/T5/b2-T5-4 B2/T6/b2-T6-13 B2/T9/b2-T9-2 B2/T9/b2-T9-3 B2/T10/b2-T10-15
B1/S9/B1-S9-8 B2/T8/b2-T8-18""".split()
rows = {f"{r['audit']}/{r['report']}/{r['id']}": r for r in csv.DictReader(
    open("docs/audits/2026-12-15/all-bugs.tsv"), delimiter="\t", quoting=csv.QUOTE_NONE)}
seen = Counter()
for line in open("docs/tickets/audit-fix-03-text-and-workspace/README.md"):
    if re.match(r"^\| \d\d \|", line):
        cell = re.sub(r"\(\+dups? [^)]*\)", "", line.split("|")[3])
        seen.update(re.findall(r"`((?:A1|B1|B2)/[^/`]+/[^/`]+)`", cell))
assert len(LEDGER) == 37 and all(k in rows for k in LEDGER)
assert set(seen) == set(LEDGER) and set(seen.values()) == {1}, (set(LEDGER) ^ set(seen), seen.most_common(3))
sev = Counter("medium" if k == "A1/S9/S9-3" else rows[k]["severity"] for k in LEDGER)
print(len(LEDGER), dict(sev))   # 37 {'medium': 25, 'high': 3, 'low': 9}
```
</details>

The whole plan (all 12 PRs, each open bug in exactly one ticket) is checked by
`python3 -I docs/audits/2026-12-15/coverage.py`; its last output, the PR waves
and the files shared between PRs are in [the map](../audit-fix/README.md).
