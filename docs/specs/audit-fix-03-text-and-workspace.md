# Audit fix PR 03: text and workspace

Status: tickets 01-19 done on `fix/audit-03-text-and-workspace`; the
departures from this plan, the follow-ups and the checks are in the tickets
README. Open: the `bench/perf.mjs` run against `main`, which is the
maintainer's. Tickets:
[../tickets/audit-fix-03-text-and-workspace/](../tickets/audit-fix-03-text-and-workspace/README.md).
PR 03 of the 12 audit-fix PRs (issue #228), PR wave B: it is built at the
same time as PR 04 (`protocol`) and PR 05 (`clients-and-installers`), after
PR 01 (`data-safety`) and PR 02 (`browser-save`). It is old PRs 6, 7 and 8 of
[ROOT-CAUSE-PLAN.md](../audits/2026-12-15/ROOT-CAUSE-PLAN.md): foundations
F1b (line ends, positions, `LineStarts`), F2b (workspace dependencies and
`Effects`) and F2c (one file-kind table). It closes 37 findings of
[all-bugs.tsv](../audits/2026-12-15/all-bugs.tsv): 0 critical, 3 high, 25
medium, 9 low. Every finding was read again in the code at `8d0766c5` before
this spec; all 37 are still there, and the line numbers below are from that
tree.

## Problem Statement

Three rules of the server are each written down in many places, and the
copies disagree.

1. **Where a line ends, and where a position is.** The lexers and
   `LineStarts` end a line at `\n`, `\r\n` or a lone `\r`. Ten other places
   test `\n` only. A CR-only N-Triples file reports "one triple per line" on
   every line (`A1/S1/S1-2`). `query` reports a syntax error on line 1 where
   `check` says line 3 (`A1/A1/A1-09`). The formatter moves an own-line
   comment onto the statement before it (`A1/A1/A1-10`) and leaves a blank at
   a line end (`A1/S1/S1-3`). A CR-terminated comment turns an OWL Functional
   document into Turtle (`B2/T4/b2-T4-8`). Folding loses comment runs and
   takes quadratic time in CR-only text (`B2/T4/b2-T4-4`), hides code behind
   a "comment" fold in SPARQL (`A1/S2/S2-4`), and leaves the last line of a
   string outside its fold (`B2/T4/b2-T4-7`). A `didChange` whose column is
   4294967295 is dropped in silence, and the server's text is no longer the
   editor's (`A1/S9/S9-3`). An older `didChange` replaces newer text
   (`B2/T6/b2-T6-8`). A Replace All on one long line, or of equal-length text
   on many lines, takes quadratic time (`B2/T4/b2-T4-1`, `B2/T4/b2-T4-2`). In
   the browser, the host's copy of a document puts an edit on another line
   than the engine did (`B2/T10/b2-T10-14`), and the Toolbox selects two
   characters late per CRLF (`B2/T10/b2-T10-6`).
2. **What a file depends on.** A file's analysis depends on its
   `prefixes.ttl` and its JSON-LD contexts, and a catalog maps its imports.
   The workspace tracks these by hand in each event handler, and some orders
   of events are missed. A rename sent right after `prefixes.ttl` is saved
   leaves out the closed files that use the term (`A1/S9/S9-8`), and so does
   a rename in a context with one unsaved space (`B2/T1/b2-T1-12`). A
   `prefixes.ttl` or a context that changes before the initial index lands
   is never applied to the closed files (`A1/S9/S9-9`, `B1/S9/B1-S9-7`). A
   deleted folder leaves its prefixes, its context, its catalog and, when its
   name looks like a file's, its triples (`A1/S9/S9-5`, `A1/S9/S9-6`,
   `B2/T7/b2-T7-11`, `B2/T6/b2-T6-12`). An open `prefixes.ttl` that changes on
   disk reaches no closed file (`A1/S9/S9-7`); an unsaved one leaks into
   closed files that are parsed again (`B1/S9/B1-S9-5`); a new unsaved one
   supplies nothing (`A1/A5/A5-6`); an event for it is dropped when a file
   read it first (`B1/S9/B1-S9-6`); a relative namespace in it means two
   IRIs (`A1/A5/A5-2`). A clean `check` scans every file once per file
   (`B2/T5/b2-T5-9`).
3. **What kind of file a name is.** `kinds::ROWS` is the one table in
   Rust. Six lists outside it are written by hand. The watcher glob is
   lower-case, so `Data.TTL` is indexed and never watched (`B1/S9/B1-S9-8`).
   `Prefixes.ttl` supplies prefixes on macOS and Windows but its changes
   reach no file (`B1/S9/B1-S9-1`). A closed query is read by three rules:
   a document pull says "clean" after the server pushed errors
   (`B2/T5/b2-T5-4`), and closing a query in `node_modules` shows diagnostics
   the scan never shows (`B2/T6/b2-T6-13`). VS Code has no graph menu for
   `.ofn` (`B2/T8/b2-T8-18`). VS Code for the Web never sends a `.json`
   context (`B2/T8/b2-T8-10`). Neovim gives `file.NQ` no client
   (`B2/T9/b2-T9-2`) and raises E518 on valid `.nt` and `.jsonld` text
   (`B2/T9/b2-T9-3`). `q.RQ` is a query in the browser Editor and broken
   Turtle in the Toolbox (`B2/T10/b2-T10-15`).

## Solution

One owner per rule, and every copy moves to it or is tested against it.

1. **`syntax::lines` owns line breaks; `LineStarts` owns positions.** The
   helpers that already know all three line ends move into one small module
   in `syntax`, and the `\n`-only readers call it. `LineStarts::offset`
   cannot fail: a column past the line is the end of the line, as the
   protocol says, so no ranged change is ever skipped. A cursor makes a batch
   of edits on one line linear, and an edit that moves no byte moves no line
   start. The browser's `offsetOf` clamps as the engine does, and the host
   asks for UTF-16. A `didChange` for an older version is refused.
2. **Every workspace change returns `Effects`, and a cross-file request
   waits for what is in flight.** The index merges return the files to parse
   again. A deleted folder removes prefixes, contexts and catalogs with the
   files. A `prefixes.ttl` has a saved state for indexed files and a live
   state for open documents. Rename, references and definition wait for
   prefix reparses in flight and settle the closed users of an edited open
   context first; no other request waits. A clean batch run asks for knowledge in O(1).
3. **`kinds::ROWS` stays the table; a fixture carries it to the clients.**
   `data/file-kinds.json` is checked against `ROWS` in Rust, and each client
   has a test that reads it: the VS Code manifest and glob, the JetBrains
   `plugin.xml`, the Neovim plugin, the browser pages. The watcher glob is
   built from `ROWS`. A closed query has one reader with the scan's rules.
   VS Code for the Web sends the JSON contexts its documents name.

A replay oracle keeps part 2 closed: after any order of file and document
events, the workspace answers as a fresh one.

## User Stories

1. As a user with CR-only N-Triples or N-Quads files, I want them checked like LF files, so that I get no false "one triple per line" errors.
2. As a CLI user, I want `query` to report a syntax error on the line `check` reports, whatever the line ends, so that I can find it.
3. As a user who formats a CR-only Turtle file, I want a comment on its own line to stay above its statement, so that formatting does not change what the comment is about.
4. As a user who formats, I want no line to end in a blank, so that `format --check` and my editor's trim setting agree.
5. As a user of an `.owl` file in OWL Functional syntax, I want a header comment with any line end to leave it an ontology, so that the outline and the checks stay.
6. As a user of CR-only Turtle, I want runs of comment lines to fold, and a folding request to stay fast in a large file.
7. As a SPARQL user, I want trailing comments on two lines not to make a fold that hides code.
8. As a user, I want a nested fold to end on the line where its closing bracket is, even after a multi-line string.
9. As a user of a client that sends a very large column for "end of line", I want the edit applied at the line's end, so that the server's text stays the editor's.
10. As a user, I want an out-of-order `didChange` not to replace newer text, so that formatting and rename work on the text I see.
11. As a user who pulls diagnostics, I want "unchanged" only when the text is unchanged.
12. As a user who runs Replace All on a minified one-line file, I want the server to keep up, so that typing does not stall.
13. As a user who runs Replace All of equal-length text over a large file, I want the same.
14. As a browser user, I want a document replayed after an engine restart to be the text I edited.
15. As a Toolbox user, I want a problem's location to select the right characters in a CRLF file.
16. As a user who saves `prefixes.ttl` and renames at once, I want every file that uses the term renamed, so that no file is left with the old name.
17. As a user who asks for references or a definition right after that save, I want the same complete answer.
18. As a JSON-LD user renaming a term in a shared context with unsaved edits, I want the closed files that use the context renamed too.
19. As a user whose `prefixes.ttl` changes during start-up (a checkout), I want the closed files to follow it without a restart.
20. As a user whose context file changes during start-up, I want the same.
21. As a user who deletes a folder that held a `prefixes.ttl`, I want files made later in a folder of that name not to get the deleted prefixes.
22. As a user who deletes a folder that held a context file, I want the documents that use it to say the context is gone.
23. As a user who deletes a folder that held the catalog, I want its import mappings to stop.
24. As a user with a folder named `vocab.json` or `data.ttl`, I want deleting it to remove its triples.
25. As a user with `prefixes.ttl` open in a tab, I want a `git pull` that changes it to reach the closed files.
26. As a user editing `prefixes.ttl` without saving, I want closed files to keep the saved prefixes, all of them alike, until I save.
27. As a user who creates a new `prefixes.ttl`, I want open files beside it to use it before I save.
28. As a user, I want a change to `prefixes.ttl` to reach every file it serves, whatever order the file events come in.
29. As a user who writes `@prefix ex: <vocab/> .` in `prefixes.ttl`, I want `ex:p` to be one IRI in every file.
30. As a CLI user with 30,000 files, I want a clean `check` to take time in proportion to the files, in every output format.
31. As a user with `Data.TTL` or `Onto.OWL`, I want its changes on disk seen, as the file itself is.
32. As a user on macOS or Windows, I want `Prefixes.ttl` treated as on Linux, so that `check` gives one result on every machine.
33. As a user with workspace diagnostics on, I want a pull for a closed query to give what the server pushed for it.
34. As a user who closes a query in `node_modules`, I want no diagnostics for a file the scan skips.
35. As a VS Code user, I want "Show graph" on `.ofn` documents, in the editor and in the Explorer.
36. As a VS Code for the Web user, I want a `.json` context that my document names to be read, so that the browser and the desktop agree.
37. As a VS Code for the Web user, I want unrelated `.json` files neither read nor checked.
38. As a Neovim user, I want a file with an upper-case RDF extension to get its file type and the server.
39. As a Neovim user, I want no E518 on any file the server reads.
40. As a browser user, I want `q.RQ` to be the same kind of file in the Toolbox and in the Editor.
41. As a maintainer, I want a new file extension added in one table and one fixture, with a failing test in each client that was not updated.
42. As a maintainer, I want LSP scaling tests to measure the server, not the test client.
43. As a maintainer, I want one test that replays random file and document events against a fresh workspace, so that the next missed event order fails in CI.

## Implementation Decisions

### Part 1: line ends and positions (old PR 6, F1b)

- **`syntax::lines`.** A new module in `syntax` (which names only
  `syntax`, so the libraries and the features can all use it). It holds what
  is already written in three places: `starts_line` (now private in
  `analysis`), the end-of-line detection and line count of `syntax::names`,
  and `line_start`/`line_end` of `features::refactor`. The `\n`-only readers
  call it: the N-Triples line restriction, the sniffer's comment skip, the
  query syntax error position, the quick fix's removed line, the N-Triples
  import's error line, the Turtle layout token adapter, the blank-line test
  of the layout, and the own-line test of the Turtle folds. Nothing new is
  made public.
- **The printer.** `Printer::line` drops the blanks the printer wrote after
  the last token. It never removes bytes of a token.
- **Folds.** Both fold providers take a comment run only from own-line
  comments and compare a closer with the previous token's end line.
- **Positions.** `utf16_to_bytes` saturates; `LineStarts::offset` returns
  `u32`, so `change_doc` has no branch that skips a ranged change.
  `LineStarts` keeps one cursor (line, UTF-16 column, byte offset) that stays
  valid while replacements start at or after it; `offset` walks from the
  nearer of the line start and the cursor. `LineStarts::replace` skips the
  suffix shift when the length does not change.
- **Versions.** `change_doc` refuses a change whose version is lower than
  the document's. The workspace counts the changes it accepted since the
  open (`revision`), and the pull result ID uses that count in place of the
  client's version (choice 03-A, decided as recommended).
- **Browser.** `offsetOf` in `web/app/text.js` clamps to the end of the
  line's content, as `clamped` in `analysis` does. The embedded host sends
  `positionEncodings: ["utf-16"]`. The Toolbox computes a selection on the
  textarea's value.
- **Harness.** `framer` in `test/lsp-client.mjs` joins chunks once per
  frame.

### Part 2: workspace dependencies (old PR 7, F2b)

- **`Effects` from the merges.** `merge_initial_index` and `add_reparsed`
  return `Effects`. The merge lists in `reparse` each file whose prefixes
  differ now from those it was read with, and each file that asked for a
  context when a context changed since `expect_initial_index`. `Server`
  applies what they return; its two hand-built values go.
- **Folder deletes.** Every deleted path in the watched area is tried as a
  folder. `remove_under_any` also handles the prefix files and the context
  URLs below it through the existing `prefixes_changed` and
  `context_changed`. A batch with a deleted folder retries imports once.
- **Prefix file state.** Open documents read the live map; `prefix_jobs`
  reads the saved one. A disk event for an open `prefixes.ttl` updates the
  saved map, and the nearest-file search for an open document counts open
  ones. Both map builders parse with the file's URI as base. As built (the
  tickets README, Departures 08): `PrefixEntry` holds the saved map (stamp,
  and whether an event was handled for it), and `Workspace::live_prefixes`
  holds, by directory, the live map of an open `prefixes.ttl`; no cache is
  cleared when one is opened or closed. The plan was that `PrefixEntry`
  holds both maps, and that opening or closing a `prefixes.ttl` clears the
  cached directories below it.
- **The barrier.** `server::index::Index` counts prefix reparses in flight.
  A new `Server::settle_cross_file` waits for that count and calls
  `Workspace::settle_contexts`, which parses again the closed users of open
  context files edited since their last parse. It is called only in the
  request arms that read other files (rename, references, definition, type
  definition, implementation, workspace symbol, type hierarchy). It is not
  put in `ensure_indexed`: every request, the held hover, a fetched context
  and a settings change all call that. Requests that stay in one document do
  not wait. No `workspace::deps` module is made: the two new facts are one
  counter and one set.
- **Two costs the plan lists under P6, with no finding.** An edit of an
  open `prefixes.ttl` that changes no prefix outdates nothing (ticket 08),
  and `context_changed` returns at once when no document uses a context
  (ticket 09).
- **Clean batch.** The workspace keeps the set of open documents whose
  analysis is out of date; one helper is the only way to outdate one.
  `knowledge()` reads the set. `batch` skips `fixes` on an empty list.

### Part 3: file kinds (old PR 8, F2c)

- **The fixture.** `data/file-kinds.json`: `pattern`, `match`, `kind`,
  `case`, `languageId` per row. It is test data. A Rust test holds `ROWS`
  equal to it; a test in each client reads it.
- **The watcher glob.** `kinds::watched_glob()` replaces the
  `server::WATCHED_FILES` constant and its string-comparison test; rows read
  in any case get a character class per letter.
- **SPARQL case (choice 03-B, decided as recommended).** The three SPARQL
  rows are `Case::Any`.
- **Prefix file name (choice 03-C, decided as recommended).** One
  `is_prefix_name`: exact on every volume, checked against the directory
  entry's real name.
- **Closed queries.** `Workspace::closed_query(uri)` applies
  `scan_reaches` and reads through the kept SPARQL file list. The close
  handler and the document pull use it; the close handler's own read goes.
  A pull for a closed query carries no result ID.
- **VS Code.** `ofn` joins both graph menus. For the web: the extension
  walks each JSON-LD text for local `@context` and `@import` references,
  sends those files within the budget, opens them in the server as `jsonld`,
  and keeps their diagnostics in the worker (choice 03-D, decided as
  recommended).
- **Neovim.** One Lua table in the plugin feeds the file-type patterns and
  the modeline exemption, in any letter case.
- **Browser.** One `kindOf(name)` in `web/app/files.js`; `KNOWN`,
  `languageOf` and `isSparql` derive from it.

## Seams under test

The maintainer confirms these when approving the plan. Every test of this
PR drives one of them and asserts what a user or a caller sees.

1. **The LSP protocol**, through `test/lsp-client.mjs`: `didChange`,
   `didSave`, `didChangeWatchedFiles`, `rename`, `references`,
   `foldingRange`, `textDocument/diagnostic`, `client/registerCapability`.
2. **The CLI**: `check`, `format`, `query` (exit code and output).
3. **`Workspace` and its `Effects`** (`pub(crate)`, the module interface
   ARCHITECTURE.md names): the event methods the server calls
   (`open_doc`, `change_doc`, `save_doc`, `close_doc`, `files_changed`,
   `merge_initial_index`, `add_reparsed`, `settle_contexts`), observed
   through `diagnostics`, `knowledge` and the returned `Effects`. The server
   harness (`src/server/tests.rs` `threaded()`, `src/server/review_tests.rs`)
   for what needs threads.
4. **Crate-public functions**: `syntax::parse`, `Syntax::of`,
   `features::format::format`, `query::run`, `batch`, `server::Embedded`
   (as `tests/format.rs` and `tests/diagnostics_agree.rs` use them), and
   `LineStarts` beside `LineIndex` inside `analysis` (the position type the
   workspace edits through).
5. **The browser harness**: `EmbeddedServer` in `web/test/host.test.mjs`,
   the Toolbox and Editor pages in `web/test/{toolbox,editor,app-modules}.test.mjs`.
6. **The editor harnesses**: `editors/vscode/test/*.test.mjs` (manifest,
   web file sync, web layers) and `npm run test:web`; headless Neovim in
   `test/nvim.test.mjs`.
7. **The test harness itself**: `framer`, exported from
   `test/lsp-client.mjs`.

## Testing Decisions

- Every ticket starts with a test made from the audit's repro, at one of
  the seams above, that fails on `main` before the fix. The implementer
  shows it red. A ticket that cannot make one reports the finding as not
  reproduced and does not fix it. Then the smallest fix at the root cause.
  Then one class test per part:
  - Part 1: `tests/line_ends.rs` (new): for every fixture of the nine
    syntaxes, the LF, CRLF and CR-only copies give the same diagnostics,
    the same formatted text apart from the line end, the same folds and the
    same symbols. And a seeded oracle in `src/analysis.rs`: `LineStarts`
    against a fresh `LineIndex` over random texts, columns up to `u32::MAX`
    and random edit batches. For the browser, random ranged changes leave
    the host's copy equal to the engine's text.
  - Part 2: `src/workspace/replay_tests.rs` (new, ticket 11): random event
    orders against a fresh workspace, with a replay line, one fixed case per
    finding, and two recorded controls (a reverted fix must fail).
  - Part 3: a parity test per client from `data/file-kinds.json`, each row
    in lower, UPPER and Mixed case; `tests/diagnostics_agree.rs` extended to
    closed files (CLI, workspace pass, push on close, document pull).
- Expected values are literals or come from an independent path (a fresh
  workspace, `LineIndex`, the fixture written by hand). No test computes its
  expectation with the code under test.
- No test reads a private field. `INDEX_PASSES` (an existing `cfg(test)`
  counter) is used for the two "no extra parse" claims only.
- Prior art the new tests sit beside:
  - `src/syntax/parser/tests.rs` (`cr_only_file_keeps_its_triples_after_a_comment`),
    `src/syntax/sniff.rs` tests
    (`each_format_is_told_apart_past_a_bom_comments_and_a_doctype`),
    `src/query/tests.rs` (`syntax_error_has_its_position`).
  - `tests/format.rs` (`comments_keep_their_place`,
    `every_fixture_formats_to_a_fixed_point_with_the_same_graph_and_comments`,
    `comments_between_every_token_survive`), `src/features/symbols.rs` tests
    (`trailing_comments_do_not_fold`), `src/sparql/features/outline.rs`
    tests (`folds`).
  - `src/analysis.rs` tests
    (`line_starts_convert_positions_as_the_line_index_does`,
    `line_starts_follow_edits`), `src/workspace/tests.rs`
    (`change_doc_applies_ranged_changes_in_order`,
    `timing_typing_in_the_middle_of_a_big_file_is_spliced`,
    `what_changed_before_the_initial_index_landed_is_not_undone_by_it`,
    `prefixes_are_cached_by_file_and_a_change_reaches_only_the_files_it_serves`,
    `an_edit_to_an_open_prefix_file_reaches_open_documents_now_and_indexed_files_on_save`,
    `a_deleted_folder_forgets_the_files_below_it`,
    `a_file_rewritten_during_the_initial_index_follows_its_new_context`).
  - `src/batch.rs` tests (`timing_many_undeclared_uses_are_not_quadratic`),
    `src/workspace/kinds.rs` tests (`every_row_keeps_its_kind_and_case_rule`),
    `tests/diagnostics_agree.rs`, `src/oracle.rs` and `tests/chaos.rs` (the
    one-document oracle the replay oracle is modelled on).
  - Node: `test/protocol.test.mjs`, `test/prefix-rename.test.mjs`,
    `test/jsonld.test.mjs`, `test/imports.test.mjs`,
    `test/workspace-diagnostics.test.mjs`, `test/query-cli.test.mjs`,
    `test/cli.test.mjs`, `test/harness.test.mjs`, `test/nvim.test.mjs`.
  - Browser and VS Code: `web/test/host.test.mjs` ("a document's lines end
    with \n, \r\n or \r when edits are applied to the host's copy"),
    `web/test/toolbox.test.mjs`, `web/test/app-modules.test.mjs`,
    `editors/vscode/test/manifest.test.mjs`,
    `editors/vscode/test/web-files.test.mjs`,
    `editors/vscode/test/web-layers.test.mjs`.
- Guards that stay green: the chaos tests and `corpus_edits` (the
  incremental oracle), the W3C suites, `tests/format.rs` on every fixture,
  the existing workspace tests on parse counts.
- Timing tests are named `timing_` and run one at a time. Tests that change
  files work in a temp folder outside the repository.

## Budgets

Pass or fail, checked in the tickets and again in the close-out. As
built, the ratio tests of the frame reader (01) and the two edit batches
(04) allow 2.2 times plus a few milliseconds, as the fixed paths take
milliseconds and the ratio alone is cache noise (the tickets README,
Departures). Over all of them stands the maintainer's rule: no
regression against `main`.

- The gated keystroke rows of `bench/perf.mjs` do not move against the
  PR's base (the bench's own gate), `jsonld-contexts-keystroke` included.
  An edit to an open `prefixes.ttl` or context file parses no closed file.
- A batch of N replacements on one long line, UTF-16: double N, at most
  2.2 times the time (`main`: about 3.8).
- N equal-length edits over a file of 32 N lines: double both, at most 2.2
  times the time (`main`: about 3.8).
- Folding N CR-only comment lines: double N, at most 2.2 times the time
  (`main`: about 4).
- A clean `check` of N one-comment files with JSON output: double N, at
  most 2.2 times the time (`main`: about 2.9 from 8,000 to 16,000).
- The test client's frame reader: double the response, at most 2.2 times
  the time.
- A cross-file request waits only while a prefix reparse is in flight or an
  open context is unsettled. A hover, a completion and a document-symbol
  request sent during a held reparse are answered before the reparse ends;
  a table test over every request method holds the list of the ones that
  wait.
- Start-up: a merge with nothing changed returns no file to parse again.
- Every test run stays under 120 s; the replay oracle's default run under
  60 s in release.

## Decisions this spec depends on

Of the eight open decisions of ROOT-CAUSE-PLAN.md section 6:

- **D1 (virtual `?rev=` URIs)**, only through PR 01's document key
  (`workspace::uri::normalize_uri`, which keeps the query and the fragment
  after its ticket 12; no `DocKey` type lands). Tickets 08,
  09 and 14 read open documents by the key PR 01 leaves. Recommended D1
  (isolated read-only overlays): an overlay is not a prefix file, not a
  context for other files and not a closed query. If the maintainer chooses
  to index overlays, ticket 09's `settle_contexts` and ticket 08's live
  state must also take an overlay of `prefixes.ttl` or of a context as the
  open copy; that is one more case in each ticket's tests.
- D2 to D8: none.

Choices local to this PR, each decided by the maintainer as recommended:
03-A (older `didChange` refused; ticket 04), 03-B (SPARQL extensions in
any case; tickets 12 and 18), 03-C (`prefixes.ttl` exact on every volume;
ticket 13), 03-D (the extension finds JSON contexts; ticket 16). Each
ticket states what would have changed otherwise.

## Principles

- **fix-root-causes:** each part is fixed at the owner of its rule, and
  every instance found in grounding moves with it: the quick fix's removed
  line and the import's error line (no audit ID) go through `syntax::lines`;
  the context twin of `S9-7` is fixed with it; `A1/S9/S9-3` is fixed by
  removing the `None` case, not by handling it.
- **test-behavior-not-implementation:** tests drive the protocol, the CLI,
  the `Workspace` event methods and the pages, and compare with a fresh
  workspace, `LineIndex` or a literal; the string-equality test of
  `WATCHED_FILES` is replaced by "a name is watched exactly when the table
  gives it a kind".
- **subtract-before-you-add:** `syntax::lines` is made of three existing
  private copies; `WATCHED_FILES` and its test are deleted; the close
  handler's own file read is deleted; two hand-built `Effects` values in the
  server are deleted; two browser extension lists become one function. No
  `workspace::deps` module and no JSON table read at run time are added.
- **foundational-thinking, model-the-domain:** a `prefixes.ttl` is modelled
  as saved and live, which removes five special cases; "analysis out of
  date" becomes a set with one writer; the file-kind table gets a form that
  non-Rust code can read.
- **type-system-discipline:** `LineStarts::offset` returns `u32`, so the
  compiler removes the branch that dropped an edit; `merge_initial_index`
  and `add_reparsed` return `Effects`, so a caller cannot forget them.
- **migrate-callers-then-delete-legacy-apis:** each ticket that replaces a
  helper (`starts_line`, `line_start`, `WATCHED_FILES`, the direct
  `outdate` calls) moves every caller and deletes the old one in the same
  ticket.
- **sequence-verifiable-units:** red test, fix, class test in each ticket;
  the seam tickets (02, 06, 12) come first and block their features; the
  oracle (11) comes after the fixes it must hold; the close-out is last.
- **boundary-discipline:** a client's position and version are validated
  once, in `change_doc`; inside, an offset is always valid.
- **build-the-lever, encode-lessons-in-structure:** the fixture and its
  parity tests make "add an extension everywhere" a failing test, not an
  instruction; the replay oracle finds the next missed event order; its
  controls show it can fail.
- **explain-the-number:** each scaling budget names its input, its ratio
  and the `main` figure from the audit's repro; timing tests take the best
  of several runs and run alone.
- **separate-before-serializing-shared-state:** tickets own files or named
  hunks; the two places where another PR's hunk touches are listed in the
  ticket README.
- **laziness-protocol:** the first option that fully works is taken in each
  ticket (a counter in `Index`, a set in `Workspace`, a walk in the
  extension), and the larger design is logged as a follow-up.

## Out of Scope

- The document key (PR 01 ticket 12), the single active layer, BOM readers and atomic write-back (PR
  01); the browser persistence state machine and the optional `WorkerHost`
  (PR 02, its ticket 13).
- Result IDs that carry a disk revision, typed knowledge-change channels
  and versioned SHACL or reasoning results (PR 04). A closed query has no
  result ID here or there: queries are not in the knowledge index.
- The editor lifecycles of VS Code, Neovim and JetBrains, and the
  installers (PR 05).
- `Workspace::set_context_loader` and `set_network` returning `Effects`; a
  `workspace::deps` module; UTF-8 positions in the browser host; the letter
  case of JetBrains file patterns. All are follow-ups in the ticket README.
- The prefix engine and the indexed `Shortener` (PR 07); rename
  verification (PR 09); import fetch and catalog parsing (PR 12).

## Audit bugs closed

37 distinct bugs (0 critical, 3 high, 25 medium, 9 low), with 4 merged
duplicate rows.

- **Part 1, old PR 6 (14):** `A1/S9/S9-3` (medium, corrected),
  `A1/S1/S1-2` (+dup `A1/A1/A1-02`), `B2/T4/b2-T4-1`, `B2/T4/b2-T4-2`,
  `B2/T4/b2-T4-8`, `B2/T6/b2-T6-8`, `B2/T10/b2-T10-6`, `B2/T10/b2-T10-14`,
  `A1/S1/S1-3` (+dup `B1/S2/S2b-7`), `A1/S2/S2-4`, `A1/A1/A1-09`,
  `A1/A1/A1-10`, `B2/T4/b2-T4-4`, `B2/T4/b2-T4-7`.
- **Part 2, old PR 7 (14):** `A1/S9/S9-8` (high; +dup `A1/A5/A5-7`),
  `B2/T1/b2-T1-12` (high), `A1/S9/S9-5`, `A1/S9/S9-6`, `A1/S9/S9-7`,
  `A1/S9/S9-9`, `A1/A5/A5-2`, `A1/A5/A5-6`, `B1/S9/B1-S9-6`,
  `B1/S9/B1-S9-7`, `B2/T6/b2-T6-12`, `B2/T7/b2-T7-11`, `B2/T5/b2-T5-9`,
  `B1/S9/B1-S9-5`.
- **Part 3, old PR 8 (9):** `B2/T8/b2-T8-10` (high), `B1/S9/B1-S9-1`,
  `B2/T5/b2-T5-4`, `B2/T6/b2-T6-13` (+dup `B2/T5/b2-T5-5`),
  `B2/T9/b2-T9-2`, `B2/T9/b2-T9-3`, `B2/T10/b2-T10-15`, `B1/S9/B1-S9-8`,
  `B2/T8/b2-T8-18`.

Also delivered, with no TSV row: the linear frame reader of the test client
(root-cause plan, CI gap 1); two `\n`-only readers found in grounding
(`features::quickfix`, `imports::ntriples`); performance items P4
(`b2-T4-1`, `b2-T4-2`, `b2-T4-4`), P3 (`b2-T5-9`) and the two P6 costs of
old PR 7 (tickets 08 and 09); deduplication items O1 (file-kind lists), O4
(line-break scanners) and the workspace part of O11 (tickets 06, 07 and 14;
`set_context_loader` and `set_network` are a follow-up, and `Catalog::scan`
is PR 12's).

## Further Notes

- The split of F1 and F2 between this PR and PR 01 follows the order of
  the plan's ID lists and its counts per old PR: `A1/S2/S2-7`, `A1/S5/S5-5`
  and `A1/S9/S9-2` (BOM readers) and `B1/S3/X-2` (context path identity) are
  PR 01's.
- What the plan says and the code does not need: a `line-index` crate
  oracle (the tree's own `LineIndex` is the oracle); `rayon` or a
  `workspace::deps` module for part 2; `data/file-kinds.json` as the source
  of the Rust table (it is the other way round here: `ROWS` stays the
  source at run time, and the fixture is held to it).
- Lock files, ticket waves and the files shared with PRs 04 and 05 are in
  the ticket README.
