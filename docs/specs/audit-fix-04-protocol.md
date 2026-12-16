# Audit fix PR 04: protocol

Status: tickets 01-18, 20, 21 and the close-out (23) done; all 24 findings
closed. Ticket 19 (`worker::Latest`) moved to PR 12 (decision 04-D); ticket
22 (in-round cancel) moved to PR 12, where its ticket 20 waits for the
release of turbowl#22. The `bench/perf.mjs` run against `main` is the
maintainer's. Tickets, departures, follow-ups and validation:
[../tickets/audit-fix-04-protocol/](../tickets/audit-fix-04-protocol/README.md).
PR 04 of the 12 audit-fix PRs (issue #228), PR wave B: it is built at the
same time as PR 03 (`text-and-workspace`) and PR 05
(`clients-and-installers`), after PR 01 (`data-safety`) and PR 02
(`browser-save`). It is old PRs 9 and 10 of
[ROOT-CAUSE-PLAN.md](../audits/2026-12-15/ROOT-CAUSE-PLAN.md): foundations
F3b (query runs, settings layers, client capabilities) and F3c (change
channels, stored results, hover). It closes 24 findings of
[all-bugs.tsv](../audits/2026-12-15/all-bugs.tsv): 0 critical, 2 high, 17
medium, 5 low. Every finding was read again in the code at `8d0766c5`
before this spec; all 24 are still there. Two of the audit's fix directions
are wrong in the code and are corrected here (`B1/S10/S10b-7`,
`B2/T5/b2-T5-1`; see Further Notes), and several parts of the plan's design
are not needed by any finding (see the same section).

## Problem Statement

The server keeps state about its conversation with the client: which
requests are pending, what the client said about its settings, what the
client can display, and what each open document last showed. Four parts of
that state are wrong in ways a user sees.

1. **Requests that get no answer, two answers, or another run's result.** A
   cancelled query can overwrite the newer result file after the editor has
   opened it (`A1/A1/A1-14`). A query whose thread cannot start is answered
   twice (`A1/A1/A1-17`). A late `$/cancelRequest` cancels the next request
   that reuses the id (`B2/T6/b2-T6-9`). `shutdown` drops the response of a
   running query (`B2/T6/b2-T6-10`). VS Code for the Web hides Run query
   though its results panel works there (`B2/T8/b2-T8-1`).
2. **Settings that are not the newest, or not what the documents say.** A
   late `workspace/configuration` answer overwrites a newer pushed section
   (`A1/S10/S10-3`); an answer of `null` keeps the old section
   (`B1/S10/S10b-7`). `shacl.maxTriples: 0` skips every run where three
   documents say "no limit" (`B1/S9/B1-S9-2`). VS Code offers thirteen
   settings per folder that the server reads once per session
   (`B2/T8/b2-T8-9`). In the browser, the extension's own copy of the
   settings reader loses a lint list (`B2/T8/b2-T8-11`) and can restore an
   older file after two quick saves (`B2/T8/b2-T8-6`).
3. **Answers in shapes the client did not say it accepts.** Flat-only
   clients get a symbol tree with no locations (`B2/T6/b2-T6-3`). Clients
   without code-action literals get literals (`B2/T6/b2-T6-4`). A client that
   resolves edits but does not return `data` gets an action it cannot resolve
   (`B2/T6/b2-T6-5`). A plaintext client gets Markdown (`B2/T6/b2-T6-6`). A
   client that rejects the watcher registration is treated as watching, and
   references miss new query files (`B2/T6/b2-T6-1`).
4. **Other documents that keep showing the past.** One counter decides when
   other open documents are refreshed, and it does not see every fact they
   show: a label edit leaves another file's inlay hint (`A1/A5/A5-4`), a
   predicate edit leaves its semantic tokens (`B2/T4/b2-T4-K1`), a query edit
   leaves its reference lens (`B2/T6/b2-T6-2`), an `sh:path` or SKOS edit
   leaves its lint and its result ID (`B2/T5/b2-T5-1`), a changed prefix
   majority leaves its fix (`B2/T5/b2-T5-3`). Unrelated requests postpone the
   refresh for ever (`B2/T6/b2-T6-14`). A closed file reuses its result ID
   after a save changed it (`A1/A5/A5-11`). After an edit, SHACL and
   reasoning results are published on the old lines, or past the end of the
   text (`B1/S10/S10b-5`).

## Solution

1. **Every request gets exactly one answer, and a result is published only
   by the main loop.** A query worker writes a file of its own run; the main
   loop renames it into place when it accepts the run, and removes it
   otherwise. A failed start cleans up as a stop does. A cancel reaches only
   a request before it in the input. `shutdown` answers each running query
   before it answers itself. The browser shows Run query.
2. **The newest thing the client said wins, and one reader reads the
   settings.** A push forgets a pending pull; an answered `null` clears the
   client's section. `0` means no limit for the two triple limits, from the
   client and never from the file. The manifest offers session settings per
   window. The browser hands `turtle-lsp.json` to the engine, which reads it
   as the native server reads the file on disk; the TypeScript copy goes.
3. **Capabilities are read once into `ClientCaps`, and each answer asks
   it.** Flat symbols, no code actions without literals, edits sent at once
   without `dataSupport`, plain text for plaintext clients, and directory
   rescans until the client confirms its watchers.
4. **Each kind of thing another document shows has a channel that sees all
   its facts.** The lint channel (today's `described_generation`) gains the
   SHACL, SKOS and prefix-majority facts. A display channel carries label
   texts and predicate use. A lens channel carries query changes. The
   debounce is armed once per change, not once per batch. A closed file's
   result ID names the index state. Stored SHACL and reasoning results move
   with the edits made since they were computed.

A refresh oracle keeps part 4 closed: after any edit, every other open
document shows what a fresh server shows.

Beside the findings, the PR carries four items of the plan that have no
TSV row: one "newest job wins" worker for three copied loops, one index
mirror for two copies, two small main-loop costs, and the reasoning cancel
inside a round, which waits for TurbOWL and can move to PR 12. The mirror
and the main-loop costs are done here; the worker and the cancel moved to
PR 12.

## User Stories

1. As a user who runs a query, changes it and runs it again, I want the results document to hold the second run's result, so that I never read an old answer as the new one.
2. As a user, I want a query that could not start to say so once, and Cancel to do nothing odd after it.
3. As a client author, I want a `$/cancelRequest` to cancel only the request it names that is still pending, so that a reused id is safe.
4. As a client author, I want every request I sent before `shutdown` answered, so that my client does not wait for a response that never comes.
5. As a VS Code for the Web user, I want the Run query lens on a SPARQL file, so that I can use the Query Results panel in the browser.
6. As a user who changes a setting twice quickly, I want the second value in force, whatever order the client's messages arrive in.
7. As a user who removes the `turtle` section from my settings, I want the server back on the file's values and the defaults.
8. As a user who sets `shacl.maxTriples` or `reasoning.maxTriples` to `0` in my editor, I want no limit, as the setting's description says.
9. As a user who opens an untrusted repository, I want its `turtle-lsp.json` unable to lift a limit with `0`.
10. As a VS Code user with several folders, I want the settings UI to offer a setting only at a level where it has an effect.
11. As a VS Code for the Web user, I want `turtle-lsp.json` read as on the desktop: lint lists in both forms add up, limits are clamped alike, the same warnings show.
12. As a VS Code for the Web user who saves `turtle-lsp.json` twice quickly, I want the last save in force.
13. As a user of an editor with a flat outline, I want document symbols with locations.
14. As a user of an editor that runs only commands, I want no code actions I cannot run.
15. As a user of an editor that does not return `data`, I want "Shorten all IRIs" to carry its edit.
16. As a user of an editor that shows plain text, I want hover and completion documentation without Markdown marks.
17. As a user of an editor that cannot watch files, I want references and rename to find a query file I just created.
18. As a user with label hints on, I want the hint in one file to follow a label I change in another.
19. As a user, I want a term to be coloured as a property in every open file as soon as any file uses it as a predicate.
20. As a user, I want a reference lens to count a use I just typed in a query.
21. As a SHACL author, I want "missing path" on a shape to clear when another file gives it a path.
22. As a SKOS author, I want a hierarchy finding to clear when another file adds the link.
23. As a user, I want the "add prefix" fix to offer the namespace most of my files use now.
24. As a user of an editor that polls the server often, I want other files' diagnostics to refresh all the same.
25. As a user who pulls diagnostics, I want "unchanged" only when what the document shows is unchanged, for open and for closed files.
26. As a user who edits above a SHACL violation, I want it to stay on its statement, and never to appear past the end of the file.
27. As a user with `shacl.onType` off, I want the list of violations to stay while I type, at the right places, until I save.
28. As a user who hovers a term whose proof is still being searched, I want the editor to stay responsive.
29. As a user who edits a query, I want no SHACL validation of data that did not change.
30. As a user with a large graph view, I want a second graph request on an unchanged workspace to cost less than the first.
31. As a user who edits during a long reasoning run, I want the old run to stop at once (when TurbOWL can stop inside a round).
32. As a maintainer, I want one worker loop to fix when "newest job wins" has a bug, not three.
33. As a maintainer, I want one test that edits random facts in one file and compares every other open file with a fresh server.
34. As a maintainer, I want one table test that shows, for each capability set, that each answer has a shape the client declared.

## Implementation Decisions

### Part 1: requests and runs (old PR 9)

- **Query runs.** `extensions::run_query` keeps its shape (one thread per
  run, a run id checked in `on_done`). The worker's Markdown goes to a file
  named for the run; `on_done` publishes by rename in the accepted branch
  and deletes in the stale branch. A failed thread start calls the existing
  `stop`. `cancel_all` stops and answers each run. No generic worker type is
  needed for these.
- **Cancels.** `Server::step` tests each request against the cancels that
  follow it in the batch and in the look-ahead; the batch-wide set is
  deleted. The three copies of the "cancelled" response become one.
- **Browser.** The lens filter and its command list in the web entry are
  deleted.

### Part 2: settings (old PR 9)

- **Layers.** `Layers` has one entry for a push and one for an answer. A
  push clears the pending request. An answered `null` clears the client's
  section only; the initialization options are kept. No third state and no
  numbering are added.
- **Limits (D4).** In `Settings::apply_at`, `0` is no limit for
  `shacl.maxTriples` and `reasoning.maxTriples`; in the file layer `0` is
  past the default (clamped and reported).
- **Scope (D5).** Thirteen settings change from `resource` to `window` in
  the manifest.
- **The browser's file.** `Layers::set_file`, reached through a new public
  `Embedded::set_settings_file` and one engine export. The web extension
  sends the file's text, which the server parses with its own reader, and
  serialises reloads. `settingsFile`,
  `FILE_LIMITS` and the file half of `layered` are deleted (open choice
  04-B).

### Part 3: client capabilities (old PR 9)

- **`ClientCaps`.** A new state group, `server/caps.rs`, built once in
  `configure`. It takes over the loose capability fields of `Server` and
  gains: hierarchical symbols, code-action literals, code-action
  `dataSupport`, the hover and completion documentation formats, and the
  state of the watcher registration (asked, confirmed).
- **Answers.** Symbols are flattened in `ide::display`. The plain-text
  conversion is one function applied where `ide::Session` hands hover and
  completion documentation out; the builders are not touched. Without
  literal support the server offers no code actions (open choice 04-C).
  SPARQL directory rescans stay on until the registration is confirmed.

### Part 4: change channels and stored results (old PR 10)

- **Debounce.** `Refresh` remembers the generation its timer was armed
  for.
- **Display channel.** `Knowledge::display_generation` moves when a label
  or definition text of any subject changes or a predicate count crosses
  zero. `Refresh` keeps "display stale" apart from "diagnostics stale". A
  display change asks for the inlay, token and lens refreshes and nothing
  else.
- **Lens channel.** Open, change and close of a SPARQL document, and a
  SPARQL file changed on disk, mark the lenses stale; one debounced
  `workspace/codeLens/refresh` follows.
- **Lint channel.** A list of its own, `Changes.links`, names a subject
  whose `sh:path`, types, super terms or SKOS links changed (a diff that is
  not limited to terms; not `Changes.iris`, which would rerun the label
  checks kept between edits on every keystroke), and `Changes.prefixes`
  lists a prefix whose most used namespace, or its number of files,
  changed.
- **Result IDs.** The `disk` part of a closed RDF file's ID carries the
  index's change counter. A closed query is not in the index and has no
  result ID (PR 03, ticket 14, sets that).
- **Stored results.** Each document's SHACL or reasoning results keep the
  text they are placed on and their bytes in it (`server::results`). When
  the document is diagnosed on another text, they move by the difference of
  the two texts (what both start and end with), not through an edit
  composed in the workspace; a result the difference touches is left out
  (open choice 04-A). The cost is one comparison of the two texts per
  change of a document with results, about 23 µs per MB; the maintainer
  accepted it.

### Items with no TSV row

- **`worker::Latest<Job, Outcome>`** in `src/worker.rs` replaces the three
  copied loops (SHACL, reasoning, workspace diagnostics) and their
  generation, feed and `gone` bookkeeping; `panic_text` has one copy. The
  imports worker stays (open choice 04-D). Moved to PR 12 (ticket 19, not
  started here), to be built after PR 10 is merged.
- **Main loop.** The threaded server passes a zero wait to the hover's
  proof lookup; the SHACL typing timer is set only for documents that feed
  the data.
- **`knowledge::Mirror`**, moved from the workspace-diagnostics worker, is
  the one way to copy the index for a thread; the graph request syncs a
  new one per request (no mirror is kept: the copy is under 2% of a
  default request on `main`).
- **In-round cancel.** The TurbOWL pin moves when turbowl#22 is released.
  Moved to PR 12 (its ticket 20): turbowl#22 is not released.

## Seams under test

The maintainer confirms these when approving the plan.

1. **The LSP protocol**, through `test/lsp-client.mjs` (`startServer` with
   chosen capabilities and an `onRequest` that can answer, delay or throw;
   `sendRaw` for several messages in one write): requests, notifications,
   server requests and their answers.
2. **`server::Embedded`** (public; `Spawn::Inline`, deterministic): start
   with capability JSON, `handle`, `tick`, `due_in_ms`, the messages it
   sends. Used from `src/server/tests.rs`, `tests/server_lifecycle.rs` and
   the new `tests/refresh_oracle.rs`.
3. **The threaded server harness** (`threaded()` in `src/server/tests.rs`,
   `server_at` in `src/server/review_tests.rs`, `worker::failing_starts`):
   the inbox filled by hand, `step`, and the outbox.
4. **Module interfaces inside the crate**, where the behaviour is the
   module's own: `Layers` (push, answer, file), `Settings::from_layers`,
   `Knowledge` (`change` and its counters, as `src/knowledge/tests.rs`
   reads them), `run_query::State` (`start`, `on_done`, `cancel_all`),
   `worker::Latest` (moved to PR 12 with ticket 19).
5. **The VS Code harnesses**: `editors/vscode/test/*.test.mjs` (manifest,
   configuration) and the browser suite (`test/web/suite.mjs`,
   `npm run test:web`); the built engine in `web/test/engine.test.mjs`.

## Testing Decisions

- Every ticket that closes a finding starts with a test made from the
  audit's repro, at one of the seams above, that fails on `main` before the
  fix; the implementer shows it red. Races are made deterministic: outcomes
  are fed in a chosen order, timers are ticked by the test, a thread start
  is failed by `failing_starts`, an answer is delayed by `onRequest`. Then
  the smallest fix. Then one class test per part:
  - Part 1: `every_request_in_a_batch_gets_exactly_one_response` (a table
    of batches) and `whatever_order_outcomes_arrive_in_the_file_is_the_last_accepted_run_s`
    (every order of three runs).
  - Part 2: `the_last_word_of_the_client_wins_in_every_order` (a table of
    push, pull and answer orders); a table of every limit key by layer by
    value; an embedded server with a settings file against a threaded
    server with the same file on disk, over a table of files.
  - Part 3: the capability matrix,
    `every_answer_fits_what_the_client_said_it_accepts`, created with
    `ClientCaps` and extended by each capability ticket.
  - Part 4: `tests/refresh_oracle.rs` (ticket 18): seeded edits to the
    facts the channels carry, each other open document compared with a
    fresh `Embedded`, in quiet and busy mode, with a replay line, one fixed
    case per finding and two recorded controls.
- Expected values are literals or come from an independent path (a fresh
  server, the native server for the browser's settings).
- The refactor tickets (19, moved to PR 12, and 21) change no behaviour: the state-machine
  test of `worker::Latest` is written first, each caller moves in its own
  commit, and the existing tests of that caller stay green without edits.
- Prior art the new tests sit beside:
  - `src/extensions/run_query.rs` tests (`a_run_writes_the_results_document`).
  - `src/server/tests.rs`
    (`embedded_dynamic_features_are_registered_after_initialized`,
    `shutdown_waits_for_exit_and_says_how_it_ended`,
    `a_shacl_thread_that_cannot_start_stops_the_validation_and_says_why`,
    `a_pulled_report_after_close_and_reopen_is_full`,
    `a_sparql_document_does_not_rerun_reasoning`,
    `an_embedded_open_or_close_validates_once_the_host_pauses`).
  - `tests/server_lifecycle.rs`
    (`settings_layer_in_order_and_the_client_section_has_the_last_word`,
    `the_timers_are_keyed_the_host_asks_when_the_next_is_due_and_firing_clears_it`).
  - `src/server/layers.rs` tests
    (`the_configuration_request_is_sent_only_to_a_client_that_answers_it`),
    `src/server/registrations.rs` tests
    (`each_feature_registers_only_when_the_client_opts_in_and_registers_it`),
    `src/knowledge/tests.rs` (`a_label_edit_changes_only_its_keys`,
    `described_generation_moves_only_when_the_described_set_does`,
    `described_generation_moves_when_a_term_changes_kind`),
    `src/reasoning/worker.rs` tests
    (`timing_a_run_stops_at_its_time_limit_and_hover_keeps_the_last_result`).
  - Node: `test/query-lsp.test.mjs`, `test/protocol.test.mjs`,
    `test/settings-file.test.mjs`, `test/shacl-validate.test.mjs`,
    `test/sparql-navigation.test.mjs`, `test/display.test.mjs`,
    `test/lens.test.mjs`, `test/shacl-lint.test.mjs`,
    `test/knowledge.test.mjs`, `test/reasoning-hover.test.mjs`,
    `test/graph.test.mjs`.
  - VS Code: `editors/vscode/test/manifest.test.mjs`,
    `editors/vscode/test/configuration.test.mjs`,
    `editors/vscode/test/web/suite.mjs`.
- Guards that stay green: the chaos tests, `tests/server_lifecycle.rs`,
  the latency tests, every existing test of SHACL, reasoning and workspace
  diagnostics while their worker moves.

## Budgets

Pass or fail, checked in the tickets and again in the close-out.

- The gated keystroke rows of `bench/perf.mjs` do not move against the
  PR's base, the SPARQL rows and the two "keystroke -> diagnostics while
  validating" rows included. The new diffs in the knowledge index run over
  the subjects an edit touched, not over the index.
- A request written together with a hover on a term still being proved is
  answered in under 20 ms (`main`: about 200 ms).
- Ten edits of a query inside the debounce send one lens refresh; a
  display-only change sends no diagnostics for other documents.
- A request that changes nothing does not move the refresh deadline.
- For a client that confirms its watchers, the rows of
  `npm run test:latency` do not move.
- A second `turtle/graph` request on an unchanged workspace of 20,000
  triples takes at most half the time of the first (ticket 21; if `main`
  shows no gap outside the noise, the kept mirror is dropped and the
  numbers are reported). Dropped: on `main` the copy is under 2% of a
  default request (the numbers are in the ticket README's Departures).
- With in-round cancel (ticket 22): a run of one long round ends within
  150 ms of a 100 ms limit and within 50 ms of a cancel; the reasoning rows
  of the bench stay inside its gate. Moved to PR 12 with ticket 22.
- `worker::Latest` (ticket 19): fewer source lines after than before, and
  no bench row moves. Moved to PR 12 with ticket 19.
- Every test run stays under 120 s; the refresh oracle's default run under
  60 s in release.

## Decisions this spec depends on

Of the eight open decisions of ROOT-CAUSE-PLAN.md section 6, as decided
(each took its recommended answer):

- **D4 (`maxTriples: 0`)**, ticket 04. Decided: `0` is no limit. If
  the maintainer chooses "0 skips", no code changes; the three documents
  are corrected in the close-out and the tests' expectation is turned
  round. Ticket 06's file table follows the same answer.
- **D5 (VS Code settings scope)**, ticket 05. Decided: `window`. If
  the maintainer wants per-folder settings, ticket 05 is not built and the
  finding stays open for a spec on per-root settings.
- **turbowl#22** (not a section 6 decision, but an outside dependency):
  only ticket 22, which moved to PR 12: turbowl#22 is not released.
- D1 to D3 and D6 to D8: none.

Open choices that are local to this PR, as decided: 04-A (stored results
move with edits; ticket 17; by the difference of two texts, which the
maintainer accepted), 04-B (the engine reads the browser's settings file;
ticket 06), 04-C (no code actions without literal support; ticket 08), 04-D
(`worker::Latest` here or in PR 12; ticket 19: moved to PR 12).

## Principles

- **fix-root-causes:** each finding is fixed where the wrong decision is
  made: the worker no longer writes the shared file; a cancel is matched in
  message order; the channel that missed a fact gains it. `A1/A1/A1-17` and
  `B2/T6/b2-T6-10` are not hidden by a guard on the second response: the
  state that produced it is removed.
- **test-behavior-not-implementation:** races are driven through the
  module's own entry points in a chosen order, and the assertions are on
  responses, files and published messages; the oracle compares with a fresh
  server; the knowledge counters are read as `src/knowledge/tests.rs`
  already reads them, because their movement is that module's contract.
- **subtract-before-you-add:** deleted here: the batch-wide cancel set, two
  copied cancelled-response builders, the web lens filter, the TypeScript
  settings reader, three worker loops and two `panic_text` copies (these
  two with ticket 19, now in PR 12), the graph's `rebuild`. Not added: the three-state layer, numbered
  configuration requests, `Option<u64>` limits, a `published` state group.
- **foundational-thinking, model-the-domain:** `ClientCaps` is the typed
  model of what the client declared; the change channels are named by what
  they refresh (lint, display, lens), so a new fact has one place to go;
  "result computed on this analysis" is stored with the result.
- **boundary-discipline:** capabilities and settings are parsed once where
  they enter (`configure`, `Layers`); inside, code reads the typed value.
  The browser's settings file crosses one boundary, the engine's, not two.
- **type-system-discipline:** `ClientCaps` replaces loose booleans passed
  by position; the two "stale" kinds in `Refresh` are separate fields, so a
  display change cannot mark diagnostics due by accident.
- **migrate-callers-then-delete-legacy-apis:** `worker::Latest` (in PR 12
  now) and `knowledge::Mirror` move every caller and delete the old code in the same
  ticket; `settingsFile` and `layered`'s file half go with their one caller.
- **make-operations-idempotent:** a query result is written to a run's own
  temporary file and renamed into place; a stale or failed run leaves
  nothing behind; `shutdown` and a failed start converge on "run removed,
  one response".
- **sequence-verifiable-units:** red test, fix, class test per ticket; the
  seam (`ClientCaps`) and the debounce fix come first; the oracle comes
  after the channels; the refactors come last and block nothing.
- **explain-the-number:** each budget names its input and its `main`
  figure; ticket 21 stops and reports if its gap is inside the noise.
- **separate-before-serializing-shared-state:** each query run owns its
  temporary file; tickets own functions of `src/server.rs`, listed in the
  ticket README with the places where another PR's hunk touches.
- **encode-lessons-in-structure:** the capability matrix and the refresh
  oracle make "a new answer shape" and "a new cross-file fact" fail a test
  when the capability or the channel was forgotten.
- **laziness-protocol:** twenty of the twenty-four findings have a fix
  under 100 lines; where the plan's design was larger than any finding needs
  (the three-state layer, `Latest` as a prerequisite, an async hover that is
  already there), the smaller fix is taken and the rest is a follow-up or a
  separate, non-blocking ticket.

## Out of Scope

- The hardened wire, the handshake and the parent-process check (PR 01,
  old PR 4).
- The document key and the single active layer (PR 01, tickets 12 and 13;
  no `DocKey` type lands); the browser's optional `WorkerHost` (PR 02,
  ticket 13).
- The open document's part of the result ID and closed-query pulls (PR 03,
  tickets 04 and 14 there).
- The lifecycles of the Query Results panel, the graph view and the
  workspace file sync in VS Code (PR 05).
- Verified quick fixes, with the stale-action half of `B2/T5/b2-T5-3` (PR
  08). The SHACL engine and its status reporting (PR 10).
- Per-folder settings; code actions as commands; the three-state settings
  layer; the imports worker on `worker::Latest`. All are follow-ups in the
  ticket README.
- The LSP request sweep in `tests/chaos.rs` (issue #97): the plan lists it
  for old PRs 10 and 27; it is left to PR 12 with the hygiene pass. The
  maintainer may move it here; it needs no ticket of this PR.

## Audit bugs closed

24 distinct bugs (0 critical, 2 high, 17 medium, 5 low), with 2 merged
duplicate rows.

- **Old PR 9 (16):** `A1/A1/A1-14` (high), `B2/T8/b2-T8-1` (high),
  `A1/A1/A1-17`, `B2/T6/b2-T6-9`, `B2/T6/b2-T6-10`, `A1/S10/S10-3` (+dup
  `A1/A5/A5-3`), `B2/T8/b2-T8-6`, `B2/T8/b2-T8-9`, `B2/T8/b2-T8-11`,
  `B2/T6/b2-T6-1`, `B2/T6/b2-T6-3`, `B2/T6/b2-T6-4`, `B2/T6/b2-T6-5`,
  `B1/S10/S10b-7`, `B1/S9/B1-S9-2`, `B2/T6/b2-T6-6`.
- **Old PR 10 (8):** `A1/A5/A5-4`, `A1/A5/A5-11`, `B2/T5/b2-T5-1`,
  `B2/T5/b2-T5-3`, `B2/T6/b2-T6-2`, `B2/T6/b2-T6-14`, `B1/S10/S10b-5` (+dup
  `B1/S7/B1-S7-10`), `B2/T4/b2-T4-K1`.

Also delivered, with no TSV row: of plan items O2 and O7, one
cancelled-response builder (`worker::Latest` and one `panic_text` moved to
PR 12 with ticket 19), P8 (the hover wait), the open half of P6 (SHACL
after a query edit), issue #71 (the mirror), and CI gap 8 (the browser's
settings against the native reader). The turbowl#22 follow-through moved
to PR 12 with ticket 22.

## Further Notes

What the plan or the audit says that the code at `8d0766c5` contradicts:

- The plan names `src/server/published.rs` and `src/server/mod.rs`
  (section 2, F3 item 2; section 4, PR 9). Neither exists: the module root
  is `src/server.rs`, and the only "published" state is `State.shown` in
  `src/server/workspace_diagnostics.rs` (~:82-83).
- "3 duplicate worker loops" in `server/{shacl,reasoning,hovers}.rs` and
  `extensions/{run_query,graph}.rs`: the three loops are in
  `src/features/shacl_validate.rs` (~:148-214), `src/reasoning/worker.rs`
  (~:89-127) and `src/server/workspace_diagnostics.rs` (~:262-297), with a
  fourth variant in `src/imports/worker.rs` (~:58-102). `hovers`,
  `run_query` and `graph` are one thread per request, not this shape. None
  of the three uses a cancel `AtomicBool`. No finding of this PR needs
  `worker::Latest`.
- "Replace the 200 ms hover `recv_timeout` (`reasoning/state.rs:348`) with
  `try_recv` and an async hover-wait": line 348 is the `try_recv`; the
  `recv_timeout` is line 350, and the asynchronous hold already exists
  (`src/server/hovers.rs` ~:66-88). What is left is the wait value passed at
  `src/features/hover.rs` ~:124.
- "Skip SHACL and reasoning on SPARQL edits": reasoning is already skipped
  (`src/server.rs` ~:1063-1065); only the SHACL timer is left (~:1057-1060).
- The plan lists PRs #216, #219, #220 and #221 as open; all are merged in
  this tree.
- `B1/S10/S10b-7`, the audit's fix ("pass `null` as `{}`"): through
  `set_config` that also drops the initialization options
  (`src/server/layers.rs` ~:108). Ticket 03 clears the client's section only.
- `B2/T5/b2-T5-1` and `A1/A5/A5-4`, the audit's fix ("track … in that
  generation"): the existing tracking is limited to terms
  (`src/knowledge/update.rs` ~:68-76, ~:93-109), and the subjects of both
  repros are not terms. Tickets 13 and 15 add diffs that are not limited to
  terms.
- turbowl#22: no finding of old PRs 9 and 10 needs it. The plan's check
  "hover during proof search: `documentSymbol` under 20 ms" does not need it
  either (the stall is on the main loop). Only a run of one long round does.

Lock files, ticket waves and the files shared with PRs 03 and 05 are in the
ticket README.
