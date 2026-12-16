# Tickets: audit fix PR 04, protocol

Spec: [docs/specs/audit-fix-04-protocol.md](../../specs/audit-fix-04-protocol.md).
Findings: [all-bugs.tsv](../../audits/2026-12-15/all-bugs.tsv), by `audit/report/id`;
plan: [ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md) (old PRs 9 and 10: F3b, F3c).
Lock files in **bold**. Integration branch: `fix/audit-04-protocol`.
PR wave B (built at the same time as PRs 03 and 05, after PRs 01 and 02).

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [A query run publishes its file only when the server accepts it](01-run-query-publish.md) | `A1/A1/A1-14`, `A1/A1/A1-17` | done (c443caba) | — | **`src/extensions/run_query.rs`**, **`src/server/tests.rs`** |
| 02 | [A cancel stops the request before it, and shutdown answers every run](02-cancel-order-and-shutdown.md) | `B2/T6/b2-T6-9`, `B2/T6/b2-T6-10` | done (ac311884) | 01 (lock) | **`src/server.rs`** (`cancelled`, `step`, `shutdown`), **`src/extensions/run_query.rs`**, **`src/server/tests.rs`**, **`test/query-lsp.test.mjs`** |
| 03 | [The newest thing the client said about its settings wins](03-config-answers.md) | `A1/S10/S10-3` (+dup `A1/A5/A5-3`), `B1/S10/S10b-7` | done (5119d944) | — | **`src/server/layers.rs`**, **`src/server.rs`** (the `Response` arm), **`tests/server_lifecycle.rs`** |
| 04 | [`maxTriples: 0` means no limit](04-zero-is-no-limit.md) | `B1/S9/B1-S9-2` | done (3703d6b7) | — (decision D4) | `src/settings.rs`, **`editors/vscode/package.json`** (~:279), `test/settings-file.test.mjs`, **`test/shacl-validate.test.mjs`** |
| 05 | [The manifest offers a setting only where the server reads it](05-settings-scope-window.md) | `B2/T8/b2-T8-9` | done (43bc0169) | 04 (lock); decision D5 | **`editors/vscode/package.json`** (13 `scope` lines), **`editors/vscode/test/manifest.test.mjs`** |
| 06 | [The browser reads turtle-lsp.json with the server's own reader](06-browser-settings-file.md) | `B2/T8/b2-T8-11`, `B2/T8/b2-T8-6` | done (e9a5998f, c468c675) | 03 (lock), 04; `audit-fix-02/08-host-recovery` (and `13-worker-host`, if it was built) | **`src/server/layers.rs`**, `src/server/embedded.rs`, **`src/server.rs`** (`reload_settings_file`), `src/lib.rs`, `web/engine/src/api.rs`, `editors/vscode/src/web/handler.ts`, **`editors/vscode/src/web/extension.ts`** (`settingsFileLayer`), `editors/vscode/src/client.ts`, `editors/vscode/src/activate.ts`, `editors/vscode/test/configuration.test.mjs`, `web/test/engine.test.mjs`, **`tests/server_lifecycle.rs`** |
| 07 | [VS Code for the Web shows Run query](07-web-run-query.md) | `B2/T8/b2-T8-1` | done (f0df0f16) | — | **`editors/vscode/src/web/extension.ts`** (~:1-19, ~:164-171), **`editors/vscode/package.json`** (~:84), **`editors/vscode/test/manifest.test.mjs`**, `editors/vscode/test/web/suite.mjs` |
| 08 | [The client's capabilities are read once, into one value](08-client-caps.md) | `B2/T6/b2-T6-5`, `B2/T6/b2-T6-4` | done (f8cd0ffd, 99fa67c7, 39729658) | — | **`src/server/caps.rs`** (new), **`src/server.rs`** (`configure`, `capabilities`, `session`, the code-action arm), `src/server/registrations.rs`, **`src/server/tests.rs`** |
| 09 | [A client that takes flat document symbols gets them](09-flat-symbols.md) | `B2/T6/b2-T6-3` | done (1c1aaf38) | 08 | **`src/server/caps.rs`**, **`src/server.rs`** (the symbol arm), **`src/ide/display.rs`**, **`src/server/tests.rs`** |
| 10 | [Hover and completion documentation in the format the client reads](10-plaintext-docs.md) | `B2/T6/b2-T6-6` | done (22d521db, 17a7e2a1) | 08, 09 (lock) | **`src/server/caps.rs`**, **`src/server.rs`** (`session`), `src/ide/mod.rs`, **`src/ide/display.rs`**, `src/ide/edit.rs`, **`src/server/tests.rs`** |
| 11 | [The server rescans for queries until the client confirms its watchers](11-watcher-registration.md) | `B2/T6/b2-T6-1` | done (084efd96, 31103809) | 08, 03 (lock), 10 (lock) | **`src/server/caps.rs`**, **`src/server.rs`** (~:384, the `Response` arm, `register_watchers`), `test/sparql-navigation.test.mjs`, `src/server/review_tests.rs` |
| 12 | [Unrelated requests do not postpone a cross-file refresh](12-debounce-on-transition.md) | `B2/T6/b2-T6-14` | done (a639827e, bc515d6b) | — | **`src/server/refresh.rs`**, **`src/server.rs`** (`check_described`), **`tests/server_lifecycle.rs`** |
| 13 | [What other documents display has its own change channel](13-display-channel.md) | `A1/A5/A5-4`, `B2/T4/b2-T4-K1` | done (86250ae1, 1f6aa3bb) | 12 | **`src/knowledge.rs`**, **`src/knowledge/update.rs`**, **`src/server/refresh.rs`**, **`src/server.rs`** (~:910-932), **`src/knowledge/tests.rs`**, `test/display.test.mjs` |
| 14 | [A changed query refreshes the reference lenses it changes](14-lens-channel.md) | `B2/T6/b2-T6-2` | done (361142dd) | 13, 17 (lock) | **`src/server/refresh.rs`**, **`src/server.rs`** (open, change, close, watched files), `test/lens.test.mjs` |
| 15 | [The lint channel lists every fact a cross-file lint reads](15-lint-channel.md) | `B2/T5/b2-T5-1`, `B2/T5/b2-T5-3` | done (b08c9daa, 24f6c2f8) | 13 (lock) | `src/knowledge/facts.rs`, **`src/knowledge/update.rs`**, **`src/knowledge/tests.rs`**, `test/shacl-lint.test.mjs`, `test/lint.test.mjs`, `test/knowledge.test.mjs` |
| 16 | [A result ID of a closed file names the text on disk](16-result-ids.md) | `A1/A5/A5-11` | done (c20201f8) | — | **`src/server.rs`** (~:1540), **`src/server/tests.rs`** |
| 17 | [SHACL and reasoning results stay on the text they were computed for](17-async-results-follow-edits.md) | `B1/S10/S10b-5` (+dup `B1/S7/B1-S7-10`) | done (5b3a1303) | 20 (lock) | **`src/server/shacl.rs`**, **`src/server/reasoning.rs`**, **`src/features/shacl_validate.rs`**, **`src/reasoning/worker.rs`**, `src/workspace/document.rs`, `src/workspace.rs`, **`src/server.rs`** (`diagnostics_for`, the `DidChange` arm), **`test/shacl-validate.test.mjs`**, `test/reasoning.test.mjs`, **`src/server/tests.rs`** |
| 18 | [Refresh oracle](18-refresh-oracle.md) | — (class test of 12 to 17) | done (c32f279e, 183e3ddb, 524a9993) | 12-17 | `tests/refresh_oracle.rs` (new) |
| 19 | [One "newest job wins" worker](19-worker-latest.md) | — (plan items O2, O7) | moved to PR 12 (decision 04-D) | 17, 21 (lock) | `src/worker.rs`, **`src/features/shacl_validate.rs`**, **`src/server/shacl.rs`**, **`src/reasoning/worker.rs`**, `src/reasoning/diagnostics.rs`, **`src/server/reasoning.rs`**, **`src/server/workspace_diagnostics.rs`** |
| 20 | [The main loop does not wait for a proof, or validate after a query edit](20-main-loop-leftovers.md) | — (plan items P8, P6) | done (07e02a0b) | — | `src/features/hover.rs`, **`src/ide/display.rs`** (~:32-50), **`src/server.rs`** (~:768, ~:1057-1060, the hover arm), **`src/server/tests.rs`**, `test/reasoning-hover.test.mjs` |
| 21 | [One mirror of the index for worker threads](21-knowledge-mirror.md) | — (issue #71) | done (b1e6052a) | — | `src/knowledge/mirror.rs` (new), **`src/knowledge.rs`** (one `mod` line), **`src/server/workspace_diagnostics.rs`** (~:285, ~:299-333), `src/extensions/graph.rs`, `src/extensions/mod.rs`, `test/graph.test.mjs` |
| 22 | [A reasoning run stops inside a round](22-in-round-cancel.md) | — (needs turbowl#22; can move to PR 12) | moved to PR 12 (its ticket 20); waits for turbowl#22 | the release of turbowl#22 | `Cargo.toml`, `Cargo.lock`, `web/engine/Cargo.lock`, **`src/reasoning/worker.rs`** (tests), **`test/query-lsp.test.mjs`** |
| 23 | [Close-out, PR 04](23-close-out.md) | — | done (this close-out) | 01-18, 20; 19, 21 and 22 each done or moved to PR 12 | `CHANGELOG.md`, `README.md`, `editors/vscode/README.md`, `ARCHITECTURE.md`, `AGENTS.md`, `editors/vscode/schemas/turtle-lsp.schema.json`, the spec, this README |

Sizes (source lines only): S: 01, 02, 03, 04, 05, 07, 09, 11, 12, 14, 16,
20, 22. S to M: 08, 21. M: 06 (the engine gets a file layer; about 60 lines
of TypeScript go), 10 (a plain-text conversion), 13, 15, 17 (ranges mapped
through edits), 19 (three loops become one; net fewer lines; L if the about 200 deleted
lines are counted with the about 130 new ones). No other ticket is
L. 18 is test code only (about 350 lines).

Tickets 19, 20, 21 and 22 close no row of the TSV. 19 and 21 are
deduplication the plan lists for this PR; 20 is two performance items; 22
waits for TurbOWL. 21 and 20 are done here. 19 and 22 moved to PR 12:

- **19** (`worker::Latest`) closes no finding and was not started. The
  maintainer moved it under decision 04-D. It is listed in
  [PR 12's README](../audit-fix-12-imports-and-leftovers/README.md) as a
  carried ticket, with its file here unchanged. It edits
  `src/features/shacl_validate.rs`, `src/server/shacl.rs` and
  `src/reasoning/worker.rs`, which PR 10 edits, so it is built there after
  PR 10 is merged.
- **22** (in-round cancel) waits for the release of turbowl#22, which has
  not come. PR 12's ticket 20 is its placeholder already; this ticket goes
  there unchanged.

## How the lock files stay apart

- **`src/server.rs`**, by function: 02 edits `cancelled` (~:607-613),
  `step` (~:826-884) and `shutdown` (~:936-947); 03 edits the `Response` arm
  of `handle` (~:1004-1013), then 11 adds its id match there; 06 edits
  `reload_settings_file` (~:1328-1335); 08 edits the fields (~:179-190),
  `configure` (~:239-348, ~:377-417), `capabilities` (~:576-577), `session`
  (~:1625-1635) and the code-action arm (~:1769-1772), then 09 the symbol
  arm (~:1748-1754), 10 one flag in `session`, 11 the rescan line (~:384)
  and `register_watchers` (~:1606); 12 edits `check_described` (~:917-924),
  then 13 edits it with `described_settled` (~:910-932); 16 edits one line of
  `pull_diagnostics` (~:1540); 20 edits the SHACL timer in the `DidChange`
  arm (~:1057-1060), one argument in `held_hover_woken` (~:768) and one in
  the hover arm of `request` (~:1658-1684), then 17 adds one call in the
  `DidChange` arm and edits
  `diagnostics_for` (~:1466-1491), then 14 adds its calls to the open,
  change and close arms (~:1021-1091) and to `watched_files_changed`
  (~:1184-1210). 02's `shutdown` and 13's `described_settled` are adjacent
  functions: 02 lands first.
- **`src/extensions/run_query.rs`**: 01, then 02.
- **`src/server/layers.rs`**: 03 (`set_config`, answers), then 06
  (`set_file` beside `reload_file`).
- **`src/server/caps.rs`** and the capability matrix test in
  **`src/server/tests.rs`**: 08 creates both; 09, then 10, then 11 each add
  their fields and rows, one after the other (a field with no reader would
  fail clippy, so 08 cannot declare them all).
- **`src/knowledge.rs`**: 13 adds one field and one accessor; 21 adds one
  `mod` line. Separate hunks.
- **`src/ide/display.rs`**: 20 edits the wait in `hover_or_wait`
  (~:32-50); 09 edits `document_symbols` (~:51-57); 10, after 09, converts
  at the hover exit.
- **`src/server/refresh.rs`**: 12, then 13, then 14.
- **`src/knowledge/update.rs`** and **`src/knowledge/tests.rs`**: 13, then
  15.
- **`src/server/shacl.rs`**, **`src/server/reasoning.rs`**,
  **`src/features/shacl_validate.rs`**, **`src/reasoning/worker.rs`**: 17
  (what an outcome carries), then 19 (the loops); 22 adds tests only.
- **`src/server/workspace_diagnostics.rs`**: 21 moves `Mirror`
  (~:299-333), then 19 rewrites the loop (~:262-297) and `State`.
- **`editors/vscode/package.json`**: 07 edits ~:84; 04 edits ~:279; 05,
  after 04, edits the 13 `scope` lines (~:238 to ~:343).
- **`editors/vscode/test/manifest.test.mjs`**: 05 edits ~:75-91 and adds a
  test near ~:235; 07 edits ~:210-220.
- **`editors/vscode/src/web/extension.ts`**: 07 edits ~:1-19 and
  ~:164-171; 06 edits `settingsFileLayer` (~:85-147).
- **`src/server/tests.rs`**, **`tests/server_lifecycle.rs`**,
  **`test/query-lsp.test.mjs`**, **`test/shacl-validate.test.mjs`**: new
  tests beside the named neighbours; the capability matrix test is created
  by 08 and gains rows from 09, 10 and 11, one after the other.

## Files that other PRs of wave B also edit

Made from the Files columns and the tickets' Files lines of the three
READMEs (`$SP/waveb/check2.py`). The numbers are ticket numbers.

| File | This PR | PR 03 | PR 05 |
|---|---|---|---|
| `src/server.rs` | see "How the lock files stay apart" | 04: the version part of the result ID in `pull_diagnostics` (~:1538-1539) and 14: one line there (~:1543), on both sides of ticket 16's ~:1540; 12: `WATCHED_FILES` (~:98-102) and the glob line of `register_watchers` (~:1588, 18 lines above ticket 11's ~:1606); 07: `watched_files_changed` (another line than ticket 14's call); 06: `reindexed`, `merge_index`; 09: `reindex_in_background`, a new `settle_cross_file`, and one call in the rename, references, definition, type-definition, implementation, workspace-symbol and type-hierarchy arms of `request` (this PR edits the symbol, code-action and hover arms) | — |
| `src/server/workspace_diagnostics.rs` | 21: `Mirror` (~:285, ~:299-333); 19: the loop and `State` (~:70-84, ~:208-297) | 14: `wsdiag_closed` (~:475-505) | — |
| `src/ide/mod.rs` | 10: one builder flag on `Session` | 14: `Session::find` (~:118-125) | — |
| `src/workspace.rs`, `src/workspace/document.rs` | Planned: 17, the composed edit of a batch, and one accessor. Built: 17 touches neither (Departures); 11 edits the doc comment of `set_rescan_sparql` in `src/workspace.rs` and adds `stop_rescanning_sparql` to `src/workspace/sparql_files.rs` | 04: `change_doc` and the revision count (the same function and struct); 08, 09, 10, 11: other parts of `src/workspace.rs` | — |
| `src/server/tests.rs`, `src/server/review_tests.rs` | 01, 02, 08, 09, 10, 11, 16, 17, 20: new tests | 09, 06: new tests | — |
| `editors/vscode/package.json` | 07: ~:84; 04: ~:279; 05: the 13 `scope` lines | 15: the two graph menu `when` clauses (~:433, ~:440) | — |
| `editors/vscode/test/manifest.test.mjs` | 05: ~:75-91 and a test near ~:235; 07: ~:210-220 | 15: new tests at the end | — |
| `editors/vscode/test/web/suite.mjs` | 07: the Run query check (~:225-233) | 16: two new checks and fixture files | — |
| `editors/vscode/src/web/handler.ts` | 06: one new notification | 16: the `diagnostics` event (~:117) | — |
| `editors/vscode/src/web/extension.ts` | 07: the lens filter (~:1-19, ~:164-171); 06: `settingsFileLayer` (~:85-147) | — | 04: `schemes` (~:80-82) and the selector (~:159-161); 06: the file-sync wiring (~:153-158) |
| `editors/vscode/src/activate.ts` | 06: `baseSettings` (~:24-29) and `settingsFor` (~:49-59) | — | 04: the selector in `ClientSetup` (~:15-30) and its readers (~:70-92, ~:161-172); 05: ~:215-224; 06: one field of `ClientSetup` and ~:183 |
| `README.md`, `editors/vscode/README.md` | 23 | — | 17 |
| `CHANGELOG.md`, `ARCHITECTURE.md`, `AGENTS.md` | 23 | 19 | 17 |

Where hunks touch, and who rebases: `pull_diagnostics` (ticket 16 here,
between two single-line edits of PR 03); `change_doc` and `document.rs`
(planned for ticket 17 here, which in the end does not touch them; ticket
04 of PR 03); `ClientSetup` in `activate.ts`
(~:15-30: ticket 06 here removes `baseSettings`; PR 05 changes one field's
type and adds one); `activate` in `web/extension.ts` (~:149-178: ticket 07
here deletes ~:164-171; PR 05 edits ~:153-161). The PR that merges second
rebases those hunks. Everything else in the table is in separate functions
or is new tests.

## Waves

The machine has 12 cores; each wave runs at most 8 slices.

1. **A:** 01, 03, 04, 07, 08, 12, 16, 20 (the `ClientCaps` seam, the
   first channel fix, and what blocks others).
2. **B:** 02, 05, 06, 09, 13, 17, 21 (06 also waits for PR 02).
3. **C:** 10, 14, 15, 19.
4. **D:** 11, 18.
5. **E:** 23, after the full validation.

Ticket 22 is in no wave: it moved to PR 12 (its ticket 20), as did 19,
which was not started.

## Decisions and open choices in the tickets

Decided: every decision and open choice took its recommended answer,
except 04-D, which moved ticket 19 to PR 12. Decisions of
ROOT-CAUSE-PLAN.md section 6: **D4** in ticket 04 (`0` is no limit) and
**D5** in ticket 05 (window scope).

Open choices that are local to this PR, as the tickets were written:

- **04-A (ticket 17):** stored SHACL and reasoning results move with the
  text; the smaller option leaves them out until the next run. Taken, by
  another mechanism than the ticket's (Departures, 17), which the
  maintainer accepted.
- **04-B (ticket 06):** the engine reads `turtle-lsp.json`; the smaller
  option is a four-line union in the TypeScript copy.
- **04-C (ticket 08):** a client without code-action literals gets no code
  actions; command delivery is a follow-up.
- **04-D (ticket 19):** `worker::Latest` is built here; it can move to
  PR 12. Moved to PR 12.

## Departures

- **01:** the run's temporary file is `<stem>.<pid>.<n>.md.tmp` (the
  process ID and a count of the process's runs) in place of `<stem>.<run
  id>.md.tmp`: the name is the run's own also when two servers share the
  cache folder. To test the module, `Client::new`, `Progress::new`
  and `wire::memory` / `Outbox` became `pub(crate)`.
- **06:** the engine gets the file's text, not the parsed object: the
  engine op `lsp_settings_file` passes it to
  `Embedded::set_settings_file(Option<String>)`, so the server parses it
  with its own reader (byte order mark, size limit, the same warnings) and
  the TypeScript side reads no key. Reloads run one at a time, and on a
  start the file goes before the workspace's files (`c468c675`), so the
  files are not analysed twice.
- **08 and 09:** 04-C and the flat symbols made 14 Node files red at
  first (63 tests): no test client declared `codeActionLiteralSupport` or
  `hierarchicalDocumentSymbolSupport`. `99fa67c7` makes the test clients
  declare them, as VS Code and Neovim do, under the caller's own entries
  (`test/lsp-client.mjs` `startServer`, `web/test/lsp.test.mjs`,
  `editors/vscode/test/web-worker.test.mjs`), and so does the Toolbox's
  `initialize` (`web/app/editor.js`), whose outline and quick fixes would
  have gone otherwise. None of these files is in the tickets' lists.
- **10:** the first converter followed CommonMark's flanking rules and
  took 242 source lines, about twice the estimate. `17a7e2a1` replaced it
  with one that drops only the marks the hover and completion builders
  write: 113 source lines for the ticket (`src/ide/plain.rs` has 46). Names
  with `_` or `*` stay as they are, because the builders write no emphasis
  there.
- **11:** a query file made between the last folder listing and the
  client's Ok to the watchers' registration was never found. `31103809`
  lists the folders once more when the Ok comes
  (`Workspace::stop_rescanning_sparql`, `src/workspace/sparql_files.rs`,
  not in the ticket's file list).
- **12:** the control test leaves 75 ms to spare, not 20 ms, so it holds on
  a loaded machine (`bc515d6b`).
- **13:** a label or definition entry also carries a 32-bit hash of its
  text as written (`Keyed::exact`; the entry stays 24 bytes), because the
  text key folds letter case and outer white space: without it `Apple` to
  `apple` moves no channel. The diff is the scan `counts::repost` already
  makes (`src/knowledge/counts.rs`, not in the ticket's file list). A
  comment carries no hash (`1f6aa3bb`): no other document shows one.
- **15:** the subjects are not listed in `Changes.iris` but in a list of
  their own, `Changes.links`: the shape lint and the SKOS checks are not
  kept between edits, and an IRI in `iris` makes every open document run its
  label checks in full on the keystroke. A subject's super terms are in the
  diff too (`is_known_class` reads `in_class_hierarchy`), and a prefix is
  listed also when the number of files of its most used namespace changes
  (the fix's title states it). Because a type change now moves the
  described generation, the existing test
  `described_generation_moves_only_when_the_described_set_does`
  (`src/knowledge/tests.rs`) was changed to expect it. The link summary skips the predicates that
  feed an index and hashes with one multiplication (`24f6c2f8`), so a
  labelled vocabulary's facts cost what they did before it.
- **16:** the line "a closed `.rq` file pulled twice gets no `unchanged`
  answer" is not asserted: at this base a closed query still has a `disk`
  result ID, and `audit-fix-03` ticket 14 removes it. The class test
  asserts that `unchanged` is never answered for a report that changed, and
  states as a table where a full report is answered for one that did not
  (an undone edit; any index change, for a closed file): "exactly when"
  cannot hold for an ID that names versions.
- **17:** the stored results are not moved through an edit composed in the
  workspace. Each document's results keep the text they are placed on and
  their bytes in it (`src/server/results.rs`, new); when the document is
  diagnosed on another text, they move by the difference of the two texts
  (what both start with and end with). The maintainer accepted this
  mechanism and its cost. `src/workspace.rs` and
  `src/workspace/document.rs` are not touched. What changes against the
  ticket: a full-text `didChange` leaves out only the results in the part
  that changed; a result that lands after an edit made during its run, a
  file opened with another text and an undo need no case of their own. The
  cost is one comparison of the two texts per change of a document that has
  results (about 23 µs per MB). `relatedInformation` locations and the line
  numbers written in a reasoning message are not moved.

- **18:** the server's timers read the real clock (`src/clock.rs`), and
  `Embedded` has no way to move it: a step that waits for the 300 ms pause
  costs 300 ms. The oracle therefore compares the answers (pulled
  diagnostics, inlay hints, semantic tokens, resolved lenses) with a fresh
  server after every step of all 500 sequences, in quiet and busy mode, and
  the result IDs in `unchanged_only_when_nothing_changed` on the same
  sequences; the refresh requests are checked once, after the pause, in
  one sequence in four (short ones, one document watched and never edited)
  and in the eight fixed cases. The file runs in 11 s (6 s of CPU). No source was added. There is no `save`
  step (the documents are in memory; the closed-file case is fixed case
  `A1/A5/A5-11`), and the SHACL results are in fixed case `B1/S10/S10b-5`
  and in the class test of ticket 17 (a validation waits 1 s). A lens
  refresh is required only after a query changed: the reference lenses
  also count uses in other RDF documents, and no channel carries those
  (see Follow-ups). Controls, with the default seed and iterations: with
  the display generation of ticket 13 never moved, sequences 34, 101, 131,
  320 and 423 fail ("the hints of a.ttl changed and no
  workspace/inlayHint/refresh came"); with the links and the prefix
  majority of ticket 15 not listed, sequences 10, 16, 25, 31, 46, 69, 100
  and 179 fail ("unchanged, but the report changed").
- **20:** on threads every hover with a proof search is held at once,
  also one whose proofs would have come within the old 200 ms wait. A
  second hover then answers the first as cancelled, as it did for a long
  search. When the hold cannot start, the hover is answered at once
  without the proofs.
- **19 and 22:** moved to PR 12 (see the notes under the table).
- **21:** the move alone. On `main` (a workspace of 100 files and 20,000
  triples, best of five, machine under load): a `turtle/graph` request with
  the default parameters takes 194 ms the first time and 111 to 199 ms
  after; with one node and one layout step, 3.5 ms and 2.7 ms. The copy of
  the index is at most the 3.5 ms, under 2% of a default request and
  inside its noise, so the budget "at most half the time of the first" has
  nothing to gain from a kept mirror: none is kept, and no test of that
  budget is added. The graph's test of its own copy was rewritten as
  `a_synced_mirror_answers_what_the_index_answers` (`src/extensions/graph.rs`),
  against the spec's line that a refactor's tests stay green without
  edits: the code it tested (`rebuild`) is deleted. `Mirror` is in `src/knowledge/mirror.rs`; the graph
  request syncs a new one in place of `rebuild`, which is deleted.

## Follow-ups

- A reference lens of one RDF document counts the uses in the others, and
  an edit that adds or drops such a use asks for no lens refresh (found
  while writing the oracle of ticket 18, which does not require it). The
  display channel could carry a change of an IRI's reference count. The
  maintainer made it a follow-up.
- Benchmark rows for the maintainer's run: the lanes' A/B runs through
  stdio were bimodal on the loaded machine and did not resolve. Rows to
  read: `big-labels` and `big-vocab` (tickets 13 and 15), the hover row of
  `requests-100k` (20), and the `…-typing` rows of `shacl` and
  `trig-shacl` (17; lane 04a's keystroke with 1,000 stored violations is
  its own script, not a bench row). In-process figures of lane 04a (`Embedded`, 600
  keystrokes, rounds alternated with the base built from `1e30d463`):
  a 5,000-subject document, minimum 3.340 ms on the base and 3.308 ms on
  the branch, labelled 5.025 ms and 5.011 ms; 1,000 stored SHACL results,
  minimum 2.236 ms and 2.156 ms (p10 2.306 ms both). The knowledge facts of
  a 2.4 MB labelled vocabulary take 1.44 ms, as before ticket 15.
- A deleted folder of `.rq` files sends no lens refresh: the watcher's
  event names the folder, not the queries in it (ticket 14).
- Ticket 19 (`worker::Latest`) and ticket 22 (in-round cancel) are in
  PR 12 (see the notes under the table).
- `relatedInformation` locations of SHACL results and reasoning findings,
  and the line numbers written in a reasoning message, stay where the run
  put them until the next run (ticket 17 moves the ranges only).

- The three-state settings layer (`Absent | Cleared | Present`) and
  numbered configuration requests of the plan: tickets 03 and 06 need
  neither.
- Per-folder settings in a multi-root workspace (D5's other answer).
- Code actions as commands for clients without literal support (04-C).
- `imports::worker` on `worker::Latest` (it needs a debounce and a merge of
  superseded jobs), with ticket 19 in PR 12.
- The stale-action half of `B2/T5/b2-T5-3`: an action built for an old
  diagnostic is checked again when served (`features::quickfix`); the plan
  places the verified quick fixes in PR 08.
- The LSP request sweep in `tests/chaos.rs` (issue #97; the plan lists it
  for old PRs 10 and 27): it is PR 12's, with the hygiene pass.
- One `apply_limit_option` helper for the five limits in `src/settings.rs`:
  ticket 04 changes two arms and tests all five; the helper removes little.
- The test client's capability merge (`test/lsp-client.mjs`) keeps code
  action literals and nested document symbols unless a caller sets them
  off explicitly: a caller that leaves an entry out still gets it.
- In a batch of the VS Code worker, `turtle/web/settingsFile` reaches the
  engine before an earlier request of the batch is flushed
  (`editors/vscode/src/web/handler.ts`, `settingsFile` ~:125 and its case
  ~:196).
- `placed` in `src/features/skos_structure.rs` and a SKOS scheme whose
  subject is a blank node (raised in review).

- A query run that finishes while the server waits for `exit` after `shutdown` (or whose result is still buffered when the main loop ends) leaves its `<stem>.<pid>.<n>.md.tmp` in the cache folder: `hand_back` removes the file only when the send fails. Fix: remove an un-renamed run file when it is dropped (a guard in `Results::File` or `Drop` on `Done`). Found by the review of the fixes; recorded, not fixed (a stray cache file, no lost or wrong result).
- `plain_text` takes the first `_` after a space on a line as emphasis: a proof step whose literal holds a word starting with `_` (`"a _b"`) would lose that `_`. No current builder form or fixture does this.

## Validation (16 December 2026)

The checks ran on `31103809` (the last code commit; the close-out changes
documents only, and the VS Code tests and both coverage scripts ran again
on its documents), one at a time, each test run under `timeout 120`.
Native builds were release builds without LTO, as in CI's test jobs. The
machine's load average was 2 to 4.

| Check | Result |
|---|---|
| `cargo fmt --check`, Clippy on all targets with warnings denied | Passed |
| Library unit tests (`--skip timing_`) | 1,737 passed |
| `timing_` tests, one thread | 65 passed |
| Public interface (`--doc`) | 1 passed. It lists `server::Embedded`, and so `set_settings_file`, a public method of it, but not the method by name: a `use` line cannot name an inherent method, so the close-out's line "the list holds `Embedded::set_settings_file`" cannot hold as written |
| `tests/`: `chaos`, `server_lifecycle`, `diagnostics_agree`, `format`, `refresh_oracle` | 71, 11, 2, 17 and 10 passed; `refresh_oracle` in 11 s |
| `npm run test:latency` | 13 passed |
| 30 Node files, one at a time: the 11 the tickets touched (`display`, `knowledge`, `lens`, `lint`, `query-lsp`, `reasoning-hover`, `reasoning`, `settings-file`, `shacl-lint`, `shacl-validate`, `sparql-navigation`), `graph` and `workspace-diagnostics`, and the 17 others that ask for code actions or document symbols | 489 passed |
| `node web/build.mjs` | Passed: engine 3.8 MB gzipped of 3.9 MB |
| `web/test/*.test.mjs`, one file at a time, `editor.test.mjs` in three parts by test name (15, 15 and 14 of its 44 tests) | 23 files, 360 passed |
| VS Code: `npm run build` and the 11 Node test files | 150 passed |
| VS Code for the Web (`npm run test:web`, Google Chrome) | 14 of 14 checks passed, Run query among them. VS Code for the Web was copied from another worktree's `.vscode-test/web`, not downloaded |
| `python3 -I docs/audits/2026-12-15/coverage.py`, and the Coverage script below | Both passed: 24 bugs, 2 high, 17 medium and 5 low; with ticket 19 in PR 12 (no findings) every open bug is still in one ticket. Each of the 24 IDs is under Unreleased in `CHANGELOG.md` once, each duplicate beside its primary |
| Processes and temporary files after the runs | No `turtle-lsp` or browser process of these runs left, and no test folder of them in the system temp folder |
| `bench/perf.mjs` against `main` | Not run here: the maintainer runs it |

Nothing failed. Earlier, in lane 04b,
`timing_typing_in_the_middle_of_a_big_file_is_spliced` failed once in the
parallel `--lib` run at load 25; alone it passed three times of three on
the base and on the branch: a flake under load.

## Coverage

24 distinct bugs: 0 critical, 2 high, 17 medium, 5 low, and 2 merged
duplicate rows that go with their primaries (`A1/A5/A5-3`,
`B1/S7/B1-S7-10`). They are the 16 and 8 bugs of old PRs 9 and 10; old PR
4's three (`B1/S3/X-1`, `B2/T6/b2-T6-11`, `B2/T6/b2-T6-16`) are PR 01's.

Checked with the script below (run from the repository root): each ledger
ID is in exactly one Findings cell of this table, and no other ID is.

<details><summary>Coverage script</summary>

```python
import csv, re
from collections import Counter
LEDGER = """A1/A1/A1-14 B2/T8/b2-T8-1 A1/A1/A1-17 B2/T6/b2-T6-9 B2/T6/b2-T6-10 A1/S10/S10-3 B2/T8/b2-T8-6
B2/T8/b2-T8-9 B2/T8/b2-T8-11 B2/T6/b2-T6-1 B2/T6/b2-T6-3 B2/T6/b2-T6-4 B2/T6/b2-T6-5 B1/S10/S10b-7
B1/S9/B1-S9-2 B2/T6/b2-T6-6
A1/A5/A5-4 A1/A5/A5-11 B2/T5/b2-T5-1 B2/T5/b2-T5-3 B2/T6/b2-T6-2 B2/T6/b2-T6-14 B1/S10/S10b-5 B2/T4/b2-T4-K1""".split()
rows = {f"{r['audit']}/{r['report']}/{r['id']}": r for r in csv.DictReader(
    open("docs/audits/2026-12-15/all-bugs.tsv"), delimiter="\t", quoting=csv.QUOTE_NONE)}
seen = Counter()
for line in open("docs/tickets/audit-fix-04-protocol/README.md"):
    if re.match(r"^\| \d\d \|", line):
        cell = re.sub(r"\(\+dups? [^)]*\)", "", line.split("|")[3])
        seen.update(re.findall(r"`((?:A1|B1|B2)/[^/`]+/[^/`]+)`", cell))
assert len(LEDGER) == 24 and all(k in rows for k in LEDGER)
assert set(seen) == set(LEDGER) and set(seen.values()) == {1}, (set(LEDGER) ^ set(seen), seen.most_common(3))
print(len(LEDGER), dict(Counter(rows[k]["severity"] for k in LEDGER)))   # 24 {'high': 2, 'medium': 17, 'low': 5}
```
</details>

The whole plan (all 12 PRs, each open bug in exactly one ticket) is checked by
`python3 -I docs/audits/2026-12-15/coverage.py`; its last output, the PR waves
and the files shared between PRs are in [the map](../audit-fix/README.md).
