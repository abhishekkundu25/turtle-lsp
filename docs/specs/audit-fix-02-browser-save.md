# Audit fix 02, browser save: the browser build keeps what the user typed

Status: done. Tickets and validation:
[../tickets/audit-fix-02-browser-save/](../tickets/audit-fix-02-browser-save/README.md).
PR 02 of 12 of the audit-fix map, PR wave A, beside
[audit-fix-01-data-safety.md](audit-fix-01-data-safety.md). It is old PRs 2
and 11 of [ROOT-CAUSE-PLAN.md](../audits/2026-12-15/ROOT-CAUSE-PLAN.md)
(foundations F4a and F4b), with the findings in
[all-bugs.tsv](../audits/2026-12-15/all-bugs.tsv) (issue #228). Base:
`main` at `8d0766c5`. Every finding below was read again in that code (16
December 2026); line numbers are from the base.

It closes 19 bugs: 2 of the 7 open critical ones, 7 high, 8 medium, 2 low.
All but one are in `web/app/`; one is in the Rust graph extension.

## Problem Statement

The browser build (the RDF Editor and the Toolbox under `web/`) loses or
misplaces the user's work, or goes on without its language server, in
four ways.

1. **The editor replaces or drops unsaved text without a word.** Choosing
   the same disk folder again writes the disk text over every unsaved
   buffer and over the browser's copy of it (b2-T10-7, critical). When the
   browser refuses to store the workspace, Save All says there is nothing
   to save and a reload asks nothing (b2-T10-8, critical). A linked folder
   moved into another saves into the wrong disk folder (b2-T10-11).
2. **An action does less, or other, than it says.** Replace All stops at
   the 2,000 matches the list shows (b2-T10-4). A fetched N-Triples or
   N-Quads import gets a Turtle line and is no longer valid (b2-T10-9); a
   fetched Turtle import resolves its relative IRIs against the page
   (b2-T10-10). Open Folder in Place leaves out files after a deep branch
   (b2-T10-19), and a drop reads a folder past its scan limit (b2-T10-20).
3. **The page goes on with a dead or stale language server.** A crash in
   Fix All leaves an engine with no server in it (b2-T10-12). A worker
   that dies once while it starts is replaced, but the page stays in its
   error state (b2-T10-13). The Outline keeps the names and lines of the
   text before the edit (b2-T10-3). A new query at a deleted query's path
   shows the old answer (b2-T10-2). A click on a removed Toolbox file's
   problem throws and disables the input (b2-T10-5). Every closed URI
   stays in the diagnostics maps (b2-T10-21).
4. **The graph view is wrong on common shapes.** A self loop is listed
   twice (b2-T10-16). A two-class cycle overflows the stack when its
   second class is opened (b2-T10-17). Search cannot reveal a class past
   the first page (b2-T10-18). Marking n nodes with n diagnostics costs n
   squared on the page thread (b2-T10-22). The ids of blank nodes and
   literals change when another file is added, so a kept focus shows
   another node (S10-4).

## Solution

1. **Per file, the page compares three texts before it replaces one**: the
   text on disk now, the text it last read or wrote there, and the buffer.
   Only a clean buffer takes the disk text. The store says whether text is
   at risk, and Save All and leaving the page both ask it. A path belongs
   to the linked folder with the longest matching path.
2. **What an action changes is computed for the action**, not taken from
   what a list had room to show; what is written into a file is valid in
   that file's syntax; a walk has two limits and keeps them apart.
3. **Every engine call goes through the host's one recovery path, and a
   view's answer is for one model at one version.** There is one startup
   promise. An answer for another model, another version or a file that is
   gone is dropped.
4. **The graph modules handle each edge once and each cycle once, and an
   id names a node by what it is.**

## User Stories

1. As an Editor user with unsaved edits in a folder opened in place, I want choosing the same folder again to keep my edits, so that a second click on Open Folder never costs me work.
2. As that user, I want the files I did not touch to show what is on disk now, so that reopening is still a refresh.
3. As that user, I want a file that I edited and another program changed to keep my text, and Save to ask before it overwrites, so that neither change is lost in silence.
4. As that user, I want my unsaved text still there after a reload.
5. As an Editor user whose browser refuses storage, I want Save All to say that my files are not kept and what to do, so that I do not trust a save that did not happen.
6. As that user, I want the browser to ask before I leave or reload the page, so that I can export first.
7. As an Editor user, I want the page to ask before I leave while text is not yet kept (a write waiting for its 300 ms pause, under way, refused or in conflict), so that no reload loses text without a word. Leaving after the text is kept raises no question. (Changed after review: the first build kept the unwritten text in the layout record on `pagehide` to avoid the question; the review found that this could restore old text over newer writes, so it was removed.)
8. As an Editor user with two linked folders, I want to drag one into the other and have each file still save to its own disk folder. (Decision D6b.)
9. As an Editor user, I want Replace All to replace every match in every file, also past what the list shows, so that no occurrence is left behind.
10. As an Editor user, I want the result count to say when it was cut, so that I know the list is not all.
11. As an Editor user, I want one undo per file to take a Replace All back.
12. As an Editor user who fetches an import that the site serves as N-Triples or N-Quads, I want the fetched file valid.
13. As an Editor user who fetches a Turtle or TriG ontology with relative IRIs, I want them to be the IRIs the publisher means, so that my references to them match.
14. As an Editor user who opens a folder with one very deep branch, I want the rest of the folder opened, and a note that part was skipped.
15. As an Editor user who drops a huge folder, I want the page to stop reading it at its limit.
16. As an Editor user, I want a crash of the engine in Fix All to restart the language server with my files, so that hover and diagnostics come back without a reload.
17. As an Editor user on a slow or flaky connection, I want a language server that failed once at startup and then started to give me all its features.
18. As an Editor user, I want the Outline to follow what I type, so that its rows are the document's and a click lands on the right line.
19. As an Editor user, I want the Outline to cost nothing while it is hidden and one request per pause while it is shown.
20. As an Editor user, I want a new query file to show no answer until I run it, also when an older file had its name.
21. As a Toolbox user who removes a file, I want its problems gone at once, and a late click to do nothing.
22. As an Editor user who opens and closes many files in a long session, I want the page's memory not to grow with every file I ever opened.
23. As a graph user, I want a node with a self loop to list that triple once.
24. As a graph user with a subclass cycle, I want to open both classes without an error.
25. As a graph user with hundreds of classes at one level, I want search to open and select any of them.
26. As a graph user of a file with many problems, I want the graph to open as fast with them as without.
27. As a graph user, I want the node I focused to stay the same node when I add a file, in the Editor and in VS Code.
28. As a VS Code for the Web user, I want the same recovery after an engine crash, since it runs the same host.
29. As the maintainer, I want each critical to have a test that failed before its fix, and one table that tries every action with every fault, so that the next way to lose text fails a test.

## Implementation Decisions

### Part 1: persistence (F4a; tickets 01-03, 07)

- **No new state per file.** The plan's `{diskText, backupText, liveText,
  dirty}` record exists already: `f.disk` (the text last read or written
  on disk, `null` for a file not yet there, `undefined` for a browser-only
  file), the model (live), `dirty(path)` derived from them, and the
  store's copy. What was missing is the comparison at the one place that
  replaces a buffer from disk.
- **`refreshed({ disk, live, now })`**, a pure function in
  `web/app/files.js` beside `admit`: `take`, `keep`, `same` or `conflict`
  (the table is in ticket 01). `openInPlace` uses it for a root that was
  linked already. A conflict needs no new dialog: the buffer and `f.disk`
  stay, so the disk writer of audit-essentials asks on Save.
- **`atRisk` on the workspace store**, beside `unsaved`: the one answer to
  "would text be lost if the page went now". `beforeunload` reads it, and
  Save All flushes and then reports what is not kept. A write that waits
  for its timer or is under way is at risk (story 7).
- **`rootOf` takes the longest matching root** (decision D6b).

### Part 2: actions (F4a; tickets 04-06)

- **Search:** `find(model, limit)`; the list keeps its two limits and
  shows when one was hit; a replace finds again with no limit.
- **Fetch Import:** the header's triple is written with the full
  `rdf:type` IRI; Turtle and TriG get `@base` with the answer's final
  address.
- **Walks:** `deep` and `spent` are two states in `walkHandle`;
  `walkDropped` checks the budget before each batch.

### Part 3: the language server in the page (F4b; tickets 08-10)

- **The shared host exists**: `EmbeddedServer` in `web/app/lsp-host.js`
  serves the page's worker and VS Code for the Web. It gets `call(op,
  payload)` for engine calls that are not LSP, on the crash path of `run`.
  No engine call is made beside it.
- **`WorkerHost`** (ticket 13, a refactor with no finding): the queue and
  pump that `web/app/lsp-worker.js` and `editors/vscode/src/web/handler.ts`
  each have around `EmbeddedServer` become one, in `lsp-host.js`. It lands
  after the fixes, only if it deletes more lines than it adds, and can be
  cut.
- **`LspClient` has one startup promise**, settled by the worker that
  started or by `off`.
- **A closed document has no entry**: the host and the page do not store
  an empty publication for a document that is not open.
- **A view's request carries what it is for.** The Outline keeps the model
  and version it asked for and drops another answer; it asks after a
  typing pause, only while shown. The query pane's ticket belongs to a
  model; removing the file forgets it.
- **The Toolbox** filters its shown report by the files that exist when a
  file is removed, and `showLocation` does nothing for a name that is no
  file.

### Part 4: the graph (F4b; tickets 11-12)

- `triplesOf` lists an edge once per node; the tree passes the branch's
  ids down and draws a repeated class as a leaf; `reveal` loads pages up
  to the row it needs; `diagnosticMarks` sorts a file's diagnostics once
  (starts and ends, per severity) and answers each node with binary
  searches.
- **`turtle/graph` ids** of blank nodes and literals are made from the
  document's URI and what the document says of the node (a blank node's
  number in its document, a literal's subject, predicate and text), not
  from the document's place in a list or the triple's place in the file.
  An anonymous blank node is still renumbered by a blank node added above
  it in the same file. This is a
  change of an extension's wire format: ids stored by an older page are
  not found once, which the request already handles as an unknown focus.

## Seams under test

The maintainer confirms this list with the plan. No test is written at
another seam, and none reads a private field.

| Seam | Driven by | Used for |
|---|---|---|
| The RDF Editor page in Chrome: what it shows, what is on disk (OPFS stand-in), what is in the browser's store after a reload, its dialogs | `web/test/editor.test.mjs`, `editor-workspace.test.mjs`, `editor-search.test.mjs`, `editor-query.test.mjs`, `editor-startup.test.mjs`, `editor-persistence.test.mjs` (new) | b2-T10-7, -8, -11, -4, -9, -10, -3, -2, -13, the persistence table |
| The Toolbox page | `web/test/toolbox.test.mjs` | b2-T10-5 |
| `web/app/files.js` exports (`refreshed`, `walkHandle`, `walkDropped`, `admit`) | `web/test/app-modules.test.mjs` (Node, no browser) | b2-T10-19, -20, the decision table |
| `createWorkspaceStore` (`flush`, `unsaved`, `atRisk`, `state`) | `web/test/editor-workspace.test.mjs` (its store tests) | b2-T10-8 |
| `EmbeddedServer` and the worker protocol (`plan`, messages in and out) | `web/test/host.test.mjs` (Node, the real engine, injected traps) | b2-T10-12, -21, the trap table |
| The graph modules' exports (`buildModel`, `triplesOf`, `diagnosticMarks`, `createTreeView`) | `web/test/graph-ui.test.mjs` | b2-T10-16, -17, -18, -22 |
| The `turtle/graph` request | `test/graph.test.mjs` (protocol), `web/test/graph-engine.test.mjs`, unit tests in `src/extensions/graph.rs` | S10-4 |

## Testing Decisions

- **Red first.** Each ticket's first test comes from the audit's repro
  under `$SP/audit3/repro/b2-T10/` (`storage.mjs`, `roots.mjs`,
  `lifecycle.mjs`, `import.mjs`, `limits.mjs`, `worker.mjs`,
  `startup.mjs`, `toolbox.mjs`, `graph.mjs`, `embedded.mjs`,
  `retained.mjs`, `scale.mjs`) and fails on `main`; the implementer shows
  the failing run.
- **Each critical has its own red test:** b2-T10-7 (the reopen test of
  ticket 01, with the reload), b2-T10-8 (Save All and the `beforeunload`
  count of ticket 02).
- **One class test per part:**
  1. Persistence: the action by fault table of ticket 07, and the
     exhaustive table of `refreshed`.
  2. Actions: generated trees against the two walk limits.
  3. The host: a trap in each engine operation at each point of a script.
  4. The graph: `diagnosticMarks` against the old pairwise loop as the
     oracle, on generated ranges; the id table of ticket 12.
- **A good test** drives the page as a user does (type, click, drop,
  reload) and reads what a user can see or what is on disk; a module test
  calls an export with a concrete input and a known result. No test reads
  `W`, a store's private set or a module-level variable.
- **Prior art:** `web/test/editor.test.mjs` (the `inPlace` tests and their
  OPFS stand-in; the fetch tests with a local answer),
  `web/test/editor-workspace.test.mjs` (the storage refusal, the two-tab
  tests, the store tests), `web/test/editor-search.test.mjs` (`Replace All
  changes every file…`), `web/test/app-modules.test.mjs` (the walk and
  `admit` tests), `web/test/host.test.mjs` (crash and replay, the worker
  deaths), `web/test/editor-startup.test.mjs`,
  `web/test/editor-query.test.mjs`, `web/test/toolbox.test.mjs`,
  `web/test/graph-ui.test.mjs` (the model, hierarchy and marks tests),
  `web/test/editor-graph.test.mjs` (request counts per typing pause),
  `test/graph.test.mjs`.
- **Guards that stay green:** every file of `web/test/`, the VS Code Node
  and web tests (they share `lsp-host.js` and the graph modules), the
  engine's size budget, the content security policy tests.
- Each test file runs alone under `timeout 120`, after `node
  web/build.mjs`. No test reaches the internet: a fetch is answered by the
  test.

## Budgets

Pass or fail, with the count or the time recorded beside each.

- `diagnosticMarks`: for n nodes and n diagnostics, n = 500, 1,000, 2,000,
  each doubling gives at most 2.2 times the range reads (today 4 times).
- The Outline: 20 keystrokes without a pause send one `documentSymbol`
  request; a hidden Outline sends none.
- The Search list draws at most 2,000 rows for a file and 10,000 in all,
  as today.
- A walk calls `readEntries` at most once more than its scan budget
  needs.
- `typing beside the graph tab stays responsive`
  (`web/test/editor-graph.test.mjs`) passes, and the rows of
  `bench/web-track.mjs` do not move by more than the run-to-run spread
  against `main`.
- `draws a 2,000-node answer within a frame`
  (`web/test/graph-ui.test.mjs`) passes.
- The engine stays under its size budget
  (`web/test/app-modules.test.mjs`, `the build fails when the engine is
  over its size budget`).
- The host keeps no key for a closed document: 100 opened and closed, 0
  keys.

## Decisions depended on

The maintainer approved the recommended option for D6b.

| Decision | Ticket | Recommended | If the other answer |
|---|---|---|---|
| D6b, nested linked folders | 03 | `rootOf` takes the longest matching root | Moving or opening a linked folder inside another is refused |

D6a (Neovim) is PR 05. D1 to D5, D7 and D8 do not touch this PR. The
maintainer also approved the new `turtle/graph` ids (ticket 12). The
editor does not read old ids for blank nodes or literals.

## Principles

- **fix-root-causes:** the buffer is replaced at one place, and the
  comparison goes there; Save All and `beforeunload` were two readers of
  half the state, and both now ask the store; the engine was reachable
  beside its recovery path, and that way is closed. The Toolbox fix
  handles both the stale rows and the lookup, since each is a wrong state
  on its own.
- **test-behavior-not-implementation:** the tests read the editor's text,
  the disk, the store after a reload, dialogs and request counts; the
  module tests call exports. The class table states the user's invariant
  ("typed text is on disk, kept, or said to be at risk"), not a call
  order.
- **subtract-before-you-add:** no new per-file record, no new store, no
  new host, no new dialog: `f.disk`, the store, `EmbeddedServer` and the
  disk writer's question exist. `WorkerHost` is built only as a
  deletion: two loops become one, or the ticket stops.
- **migrate-callers-then-delete-legacy-apis:** both callers of the pump
  move in ticket 13 and the two old loops are deleted in it.
- **laziness-protocol:** `rootOf` is one expression; the fetch header is
  two lines; the self loop is one check.
- **model-the-domain:** `refreshed` is the decision table as a function
  with four named results, in place of an import that always replaces;
  `atRisk` names the one question two callers asked differently; `deep`
  and `spent` are two states where one flag stood for both.
- **foundational-thinking:** a graph id is the node's identity, so every
  client that keeps one (focus, positions) is right without code of its
  own.
- **make-operations-idempotent:** opening the same folder again converges:
  a second reopen changes nothing more; a save that failed can be tried
  again and says so until it works.
- **boundary-discipline:** text from the network gets its base and a
  header valid in its syntax where it enters the workspace; an answer from
  the worker is checked against the model and version it was asked for
  where it enters the page.
- **separate-before-serializing-shared-state:** one lane owns
  `web/app/editor.js` but for one far hunk; the other lane's files are
  disjoint.
- **sequence-verifiable-units:** red test, fix, class test in each
  ticket; the two criticals first in their lane; the class table after
  the three fixes it holds.
- **explain-the-number:** the marks budget is a count of reads, not a
  time, so the machine's load cannot pass or fail it; the request budget
  of the Outline is a count too.
- **encode-lessons-in-structure:** the action by fault table has no skip:
  a new action or fault is a new row, not a new instruction.

## What later PRs build on

- PR 03 (ticket 05) and PR 04 (ticket 06) edit `web/app/lsp-host.js` and
  `editors/vscode/src/web/handler.ts` after this PR, and name
  `WorkerHost`. With ticket 13 they edit the one loop; without it, the
  files as ticket 08 leaves them. No code of theirs is needed here.
- PR 03 also edits `showLocation` in `web/app/app.js` (b2-T10-6) after
  ticket 10.
- PR 05 edits the VS Code graph webview, which loads the modules of
  ticket 11 and reads the ids of ticket 12.

## Out of Scope

- A three-way merge of an unsaved buffer with a changed disk file. A
  conflict keeps the buffer and asks on Save.
- A file deleted on disk while its folder is linked: a reopen does not
  remove it from the workspace (today's behaviour; Save asks).
- The read-then-write interval of the disk writer (a follow-up of
  audit-essentials).
- The Toolbox's CRLF selection offsets (b2-T10-6) and the host's replay of
  line and column (b2-T10-14): PR 03. They edit `web/app/app.js` and
  `web/app/lsp-host.js` too; PR 03 is one wave later and builds on this
  PR.
- The file-kind table in the browser (b2-T10-15): PR 03.
- VS Code, Neovim and JetBrains lifecycles, and the VS Code graph
  webview's own request ids (b2-T8-3, b2-T8-4): PR 05.
- Stable ids for IRI nodes (they are stable today).

## Audit bugs closed

19 distinct, by ticket (the check is in the tickets README).

- 01: `B2/T10/b2-T10-7` (critical)
- 02: `B2/T10/b2-T10-8` (critical)
- 03: `B2/T10/b2-T10-11` (high)
- 04: `B2/T10/b2-T10-4` (high)
- 05: `B2/T10/b2-T10-9` (high), `B2/T10/b2-T10-10` (high)
- 06: `B2/T10/b2-T10-19` (medium), `B2/T10/b2-T10-20` (medium)
- 08: `B2/T10/b2-T10-12` (high), `B2/T10/b2-T10-13` (high), `B2/T10/b2-T10-21` (low)
- 09: `B2/T10/b2-T10-3` (high), `B2/T10/b2-T10-2` (medium)
- 10: `B2/T10/b2-T10-5` (medium)
- 11: `B2/T10/b2-T10-16` (medium), `B2/T10/b2-T10-17` (medium), `B2/T10/b2-T10-18` (medium), `B2/T10/b2-T10-22` (medium)
- 12: `A1/S10/S10-4` (low)
