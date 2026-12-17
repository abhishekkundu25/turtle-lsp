# The audit-fix map: 12 PRs, 4 waves, 355 bugs

Findings: issue #228, [all-bugs.tsv](../../audits/2026-12-15/all-bugs.tsv)
(394 rows) and [ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md)
(12 foundations, 27 old PRs). Base of every line number (`~:N`) in the specs
and tickets: `main` 8d0766c5, with #216, #219, #220, #221 and #227 merged.
The decisions the maintainer must make are in [DECISIONS.md](DECISIONS.md).

Two corrections to the TSV's severities are accepted: `A1/A5/A5-1` is low
and `A1/S9/S9-3` is medium. With them there are **7 open critical bugs**:
5 in PR 01, 2 in PR 02.

## State, 17 December 2026

PRs 01 to 11 are merged into `main`. PR 12 is done on
`fix/audit-12-imports-and-leftovers` and is the last of the plan. What is
left of the plan's tickets:

| PR | Merged | Left open (see the spec's Status line) |
|---|---|---|
| 01 | #231 | the `bench/perf.mjs` run against `main`, left to the maintainer |
| 02 | #229 | — |
| 03 | #235 | the `bench/perf.mjs` run against `main`, left to the maintainer |
| 04 | #234 | tickets 19 and 22 moved to PR 12 (below); the `bench/perf.mjs` run against `main`, left to the maintainer |
| 05 | #233 | — |
| 06 | #239 | one choice for the maintainer (user story 23) |
| 07 | #236 | — (`B1/S5/S5b-5` moved to PR 06 and is fixed there) |
| 08 | #240 | — |
| 09 | #241 | — |
| 10 | #242 | user story 15 in part: a recursive or SPARQL shape is still validated again for each dataset; three timing tests need one run on a quiet machine |
| 11 | #243 | ticket 19 closed unbuilt; ticket 20 not built (gated, its own PR, decision D8(a)); the duplicate `A1/S2/S2-9` and issue #217 open |
| 12 | this branch | ticket 20 (the in-round cancel, waits for turbowl#22) and the carried ticket 04/19 (`worker::Latest`, no finding) not built; both move to a later PR |

Next, in this order:

1. **The full benchmark** of `bench/perf.mjs` on an integration branch
   with every PR merged, against the pre-audit `main` 8d0766c5.
2. **PR 13, the coverage report** (below).
3. Later, outside the 12 PRs: 12/20 with 04/19 when turbowl#22 is
   released, and 11/20 if decision D8(a) builds it.

## The 12 PRs

| PR | Spec | Tickets | Wave | Bugs | C | H | M | L | Ticket rows | Size of the tickets (S / S-M / M / L / no source) | Source lines, rough |
|---|---|---|---|---:|---:|---:|---:|---:|---:|---|---:|
| 01 | [data-safety](../../specs/audit-fix-01-data-safety.md) | [folder](../audit-fix-01-data-safety/README.md) | A | 27 | 5 | 3 | 12 | 7 | 16 | 7 / 1 / 6 / **1** / 1 | 1,300 |
| 02 | [browser-save](../../specs/audit-fix-02-browser-save.md) | [folder](../audit-fix-02-browser-save/README.md) | A | 19 | 2 | 7 | 8 | 2 | 14 | 6 / 3 / 3 / 0 / 2 | 500 |
| 03 | [text-and-workspace](../../specs/audit-fix-03-text-and-workspace.md) | [folder](../audit-fix-03-text-and-workspace/README.md) | B | 37 | 0 | 3 | 25 | 9 | 19 | 9 / 4 / 4 / 0 / 2 | 1,050 |
| 04 | [protocol](../../specs/audit-fix-04-protocol.md) | [folder](../audit-fix-04-protocol/README.md) | B | 24 | 0 | 2 | 17 | 5 | 23 | 13 / 2 / 5 / **1** / 2 | 1,400 |
| 05 | [clients-and-installers](../../specs/audit-fix-05-clients-and-installers.md) | [folder](../audit-fix-05-clients-and-installers/README.md) | B | 25 | 0 | 2 | 23 | 0 | 17 | 12 / 2 / 0 / 0 / 3 | 450 |
| 06 | [completion](../../specs/audit-fix-06-completion.md) | [folder](../audit-fix-06-completion/README.md) | C | 32 | 0 | 2 | 20 | 10 | 12 | 3 / 0 / 7 / 0 / 2 | 900 |
| 07 | [prefixes-and-index](../../specs/audit-fix-07-prefixes-and-index.md) | [folder](../audit-fix-07-prefixes-and-index/README.md) | C | 33 | 0 | 2 | 18 | 13 | 17 | 10 / 0 / 5 / 0 / 2 | 1,000 |
| 08 | [safe-fixes](../../specs/audit-fix-08-safe-fixes.md) | [folder](../audit-fix-08-safe-fixes/README.md) | C | 15 | 0 | 5 | 10 | 0 | 10 | 5 / 0 / 3 / 0 / 2 | 650 |
| 09 | [safe-rename](../../specs/audit-fix-09-safe-rename.md) | [folder](../audit-fix-09-safe-rename/README.md) | C | 40 | 0 | 9 | 25 | 6 | 16 | 4 / 0 / 10 / 0 / 2 | 1,200 to 1,400 |
| 10 | [shacl](../../specs/audit-fix-10-shacl.md) | [folder](../audit-fix-10-shacl/README.md) | D | 43 | 0 | 1 | 28 | 14 | 24 | 13 / 0 / 9 / 0 / 2 | 1,400 |
| 11 | [parsers](../../specs/audit-fix-11-parsers.md) | [folder](../audit-fix-11-parsers/README.md) | D | 31 | 0 | 2 | 20 | 9 | 21 | 9 / 1 / 6 / **1** (+1 gated) / 3 | 1,450 |
| 12 | [imports-and-leftovers](../../specs/audit-fix-12-imports-and-leftovers.md) | [folder](../audit-fix-12-imports-and-leftovers/README.md) | D | 29 | 0 | 0 | 21 | 8 | 21 | 15 / 0 / 4 / 0 / 2 | 900 |
| all | | | | **355** | **7** | **38** | **227** | **83** | **210** | 106 / 13 / 62 / 3 (+1 gated) / 25 | about 12,000 |

"Source lines, rough" is changed source lines without tests. It is the sum
of the tickets' own figures; where a ticket gives only a class, S counts
40, S-M 80, M 120. Moved and deleted lines are in the figure (PR 01
ticket 06 is 150 new and 190 deleted; PR 04 ticket 19 is 130 new and 200
deleted). It is an order of size, not a budget.

### PR 13, after PR 12: coverage report

One more PR, outside the counts above: it closes no bug. It adds a
line-coverage report, `cargo llvm-cov` for the Rust code, and for the Node
and browser tests too if that is cheap. CI reports the figures; they are
not a gate. It is built after PR 12 and after the performance run of all
PRs (below).

## Rules for every PR

- **No performance regression against `main` is accepted.** A budget
  that allows a ratio above 1 against `main` is read as parity: the changed
  path is no slower than `main` within the run-to-run spread. Each PR runs
  its smallest relevant rows of `bench/perf.mjs` against `main`, `main` and
  the branch alternately, in the same conditions, without waiting for a
  quiet machine. After all PRs, a full benchmark runs on an integration
  branch with every PR merged, against the pre-audit `main` 8d0766c5.
- **Models:** Fable implements the hard lanes, Opus the rest, and Neon
  reviews.

## Waves

PRs of one wave are built at the same time, each on its own branch
(`fix/audit-NN-slug`). A wave starts when the wave before it is merged.

| Wave | PRs | Builds on | What it leaves for later waves |
|---|---|---|---|
| A | 01, 02 | `main` 8d0766c5 | 01: atomic `cli::files::write_back` (signature kept); the document key (`workspace::uri::normalize_uri` keeps query and fragment; `workspace::uri::file_key` is the file without them; **no `DocKey` type**); `Standing` and one active source per file in `Knowledge`; `jsonld::json::path_to`; the frame reader of `server::wire`. 02: one recovery path in `EmbeddedServer` (`web/app/lsp-host.js`); stable `turtle/graph` ids; `WorkerHost` only if its optional ticket 13 is built |
| B | 03, 04, 05 | A | 03: `syntax::lines`; `Effects` from index merges; `Server::settle_cross_file` and `Workspace::settle_contexts` (the cross-file barrier; **no `workspace::deps` module**); the saved and live state of a `prefixes.ttl`; `data/file-kinds.json` beside `workspace/kinds.rs`. 04: `ClientCaps` (`src/server/caps.rs`); `Layers::set_file`; the display and lint change channels; stored SHACL and reasoning results that follow edits; `worker::Latest` and `knowledge::Mirror` only if tickets 19 and 21 are built. 05: the `vscode` stand-in for Node tests; `test/fixtures/release-targets.json` |
| C | 06, 07, 08, 09 | A, B | 06: one start-tag scan (`rdfxml::xml::raw_attrs`; the plan named `cursor::scan_start_tag`, which PR 06 deleted); `tests/completion_oracle.rs`. 07: indexed `Shortener`, `Scope`/`Sweep`, `Knowledge::term_kind`. 08: `EditTransaction`; `tests/fix_oracle.rs`. 09: `verified` rename; `tests/rename_oracle.rs`, `tests/rename_oracle_jsonld.rs` |
| D | 10, 11, 12 | A, B, C | 12 merges last: its ticket 19 waits for the merge of PRs 10 and 11 |

Recommended merge order inside a wave (the PR that merges later rebases the
shared hunks listed below):

- **A:** any order; 01 and 02 share no file.
- **B:** 03, then 05, then 04. 03 holds the hunks the others add one line
  to. 05 is small and rebases `files.ts` only. 04 is the largest, has the
  ticket that waits for turbowl#22, and rebases last.
- **C:** 07, then 06, then 08, then 09. This is the dependency order of the
  root-cause plan (old PR 16 builds on old PR 15; old PRs 17 and 18 build
  on 15 and 16). 09 is the largest and rebases last.
- **D:** 10 and 11 in any order (10 first if both are ready: PR 12's
  ticket 19 edits more of its files), then 12.

## Cross-PR blockers

Every reference from a ticket to a ticket of another PR was resolved against
the real ticket files by a script (114 references, 0 wrong numbers or
names; the script and the red-line counts below are from the planning
scratchpad, not in the tree). These are the ones that are blockers:

| Ticket | Waits for | The seam it needs |
|---|---|---|
| 03/05 browser positions | 02/08 (and 02/13 only if it was built); 02/10 | `EmbeddedServer` in `web/app/lsp-host.js` as PR 02 leaves it; `showLocation` in `web/app/app.js` |
| 03/08, 03/09, 03/14 | 01/12 (03/08 also 01/13) | the document key made by `workspace::uri::normalize_uri`; a context file's key by `file_key` |
| 04/06 browser settings file | 02/08 (and 02/13 only if it was built) | `handler.ts` and `EmbeddedServer` as PR 02 leaves them |
| 04/22 in-round cancel | the release of turbowl#22 | see "turbowl#22" below |
| 08/05 live finding | 01/06 | `jsonld::json::path_to` |
| 08/06 kind and Extract | PR 03 (ticket 12; read only) | the file-kind table through `Syntax::of` |
| 09/01 verified rename | 03/09 (and 03/08) | `Server::settle_cross_file`, `Workspace::settle_contexts` |
| 10/07 compiled shapes (builds on, not blocked) | 04/17 (and 04/19 only if it was built there) | `shacl_validate.rs` as PR 04 leaves it |
| 11/13, 11/14 RDF/XML | 06/01, 06/04 | the one start-tag scan; `rdfxml/expected.rs` |
| 12/02 mapped fetch | 08/08 | the range map of `imports::fetch_actions` |
| 12/19 clean-ups | **the merge of PR 10 and PR 11** (same wave) | their files: `batch.rs`, `cli/{check,output}.rs`, `shacl/sparql.rs`, `features/shacl_lint/sparql.rs`, `features/shacl_validate.rs`, `jsonld/mod.rs`, `ofn/mod.rs`, `owx/mod.rs`, `src/lib.rs` |
| 12/20 placeholder | turbowl#22 and PR 04's close-out | PR 04's ticket 22, if it moves |
| 11/20 `@graph` splice (gated, not built by default) | decision D8(a); if built, **the merge of PR 12** | `src/oracle.rs` and `tests/chaos.rs` after PR 12's ticket 17; it is then a PR of its own |

Every blocker points to an earlier wave, but for the last three rows. Two
tickets wait for a PR of their own wave: 12/19 (PRs 10 and 11), which is
why PR 12 merges last, and the gated 11/20 (PR 12), which is why it is a PR
of its own if it is built.

Tickets that can leave their PR, and what then holds:

- **02/13 `WorkerHost`** (no finding): cut if it adds more lines than it
  deletes. 03/05 and 04/06 are written for both cases.
- **04/19 `worker::Latest`** and **04/21 `knowledge::Mirror`** (no finding):
  each can move to PR 12 as its own file. No ticket of any PR needs either.
  A moved 04/19 edits `src/features/shacl_validate.rs`,
  `src/server/shacl.rs` and `src/reasoning/worker.rs`, which PR 10 edits:
  it is then built after PR 10 is merged, with 12/19. PR 04's close-out
  moved 04/19 to PR 12 (decision 04-D; a carried row in its README) and
  built 04/21 in PR 04.
- **04/22** (turbowl#22): see below. PR 04's close-out moved it to PR 12,
  where 12/20 holds it.

## turbowl#22

`abhishekkundu25/turbowl#22` (TurbOWL's cancel inside a reasoning round) is
not released; the pin is `turbowl` v0.2.3. One ticket needs it:
[04/22](../audit-fix-04-protocol/22-in-round-cancel.md). It closes no
finding and blocks no ticket. Its red test is
`timing_a_run_of_one_long_round_stops_at_its_time_limit` in
`src/reasoning/worker.rs`; it also moves the pin in `Cargo.toml`,
`Cargo.lock` and `web/engine/Cargo.lock` and adds one test to
`test/query-lsp.test.mjs`.

- Released before PR 04's other tickets are done: 04/22 is built in PR 04,
  and [12/20](../audit-fix-12-imports-and-leftovers/20-in-round-cancel.md)
  closes as "done in PR 04".
- Not released by then: PR 04's close-out moves the ticket's text to 12/20,
  unchanged. Both files list the same files and the same red test.
- Still not released when PR 12's other tickets are done: 12/20 moves on to
  the next release's list. PR 10's `check` reasoning step (10/12) does not
  wait for it.

## Files that two PRs of one wave both edit

From `python3 -I docs/audits/2026-12-15/overlap.py --hunks`, which reads the
`Files:` line of every ticket. Close-out files (`CHANGELOG.md`, `README.md`,
`ARCHITECTURE.md`, `AGENTS.md`, `docs/`) are left out: every close-out adds
its own lines under `## Unreleased`, and the PR that merges later rebases its
close-out commit. New test functions in a shared test file are "new tests".

**Wave A: no shared file.**

**Wave B: 17 shared files** (merge order 03, 05, 04).

| File | PR 03 | PR 04 | PR 05 | Same function? |
|---|---|---|---|---|
| `src/server.rs` | 04, 14: `pull_diagnostics` (~:1538-1539, ~:1543). 07: `watched_files_changed` (~:1184-1210). 12: `WATCHED_FILES` (~:98-102), the glob line of `register_watchers` (~:1588). 09: one call in each cross-file arm of `request` (~:1640-1880), new `settle_cross_file`. 06: `reindexed`, `merge_index` | 16: `pull_diagnostics` (~:1540). 14: one call in `watched_files_changed`. 11: `register_watchers` (~:1606-1607), the `Response` arm. 08, 09, 20: the code-action, document-symbol and hover arms of `request`. 02, 03, 06, 10, 12, 13, 17: other functions | — | **Yes: `pull_diagnostics`** (three one-line edits in six lines), **`watched_files_changed`**, **`register_watchers`**, **`request`** (separate match arms). 04 rebases |
| `src/workspace.rs` | 04: `change_doc` (~:487-541), the revision. 08, 09, 10, 11: other hunks | 17: one accessor beside `change_doc` | — | Adjacent to `change_doc`. 04 rebases |
| `src/workspace/document.rs` | 04: the revision field | 17: the composed edit | — | **Yes: the same struct.** 04 rebases |
| `src/server/workspace_diagnostics.rs` | 14: `wsdiag_closed` (~:475-505) | 19: the loop and `State` (~:70-84, ~:208-297). 21: `Mirror` (~:285, ~:299-333) | — | No |
| `src/ide/mod.rs` | 14: `Session::find` (~:118-125) | 10: one builder flag | — | No |
| `src/server/tests.rs`, `src/server/review_tests.rs` | 09, 06: new tests | 01, 02, 08, 09, 10, 11, 16, 17, 20: new tests | — | No |
| `editors/vscode/src/web/files.ts` | 16: two call lines (~:74-79, ~:101-104), one watcher (~:120-126) | — | 06: `sendAll` (~:68-97), `changed` (~:99-111) | **Yes: `sendAll` and `changed`.** 05 rebases on 03 |
| `editors/vscode/src/activate.ts` | — | 06: `ClientSetup` (~:24-29, removes `baseSettings`), `settingsFor` (~:49-59) | 04, 06: `ClientSetup` (~:15-30, one field's type, one new field); 04: ~:70-92, ~:161-172; 05: ~:215-224 | **Yes: `ClientSetup`.** 04 rebases on 05 |
| `editors/vscode/src/web/extension.ts` | — | 06: `settingsFileLayer` (~:85-147). 07: ~:1-19, and ~:164-171 in `activate` | 04: ~:80-82, ~:159-161. 06: ~:153-161 in `activate` | **Yes: `activate`** (~:149-178), lines apart. 04 rebases on 05 |
| `editors/vscode/src/web/handler.ts` | 16: the `diagnostics` event (~:117) | 06: one new notification (a case of `notification`, ~:177-200) | — | No: two inner functions of `createHandler` |
| `editors/vscode/package.json` | 15: two `when` clauses (~:433, ~:440) | 04: ~:279. 05: the 13 `scope` lines. 07: ~:84 | — | No |
| `editors/vscode/test/manifest.test.mjs`, `editors/vscode/test/web/suite.mjs` | 15, 16: new tests and checks | 05, 07: ~:75-91, ~:210-220, ~:225-233 | — | No |
| `plugin/turtle_lsp.lua` | 17: the two extension lists (~:1-22) | — | 08, 09: `start_xml` (~:35-70), new code after ~:96 | No |
| `test/nvim/spec.lua` | 17: new checks | — | 08, 09: new checks | No |
| `editors/vscode/README.md` | — | 23 (close-out) | 17 (close-out) | Close-outs |

**Wave C: 13 shared files** (merge order 07, 06, 08, 09).

| File | Who edits what | Same function? |
|---|---|---|
| `src/features/completion.rs` | 06/06: `finish` (~:642-682). 06/07: ~:150-205, ~:829-841. 06/08: `Slot` (~:76-83), ~:243-252, `slot_at` (~:901-943). 07/06: `namespace_terms_where` (~:366-412). 07/07: `guess_kind` (~:886-899) | No. `guess_kind` and `slot_at` are next to each other: 06 rebases |
| `src/features/completion/ofn.rs` | 06/05: ~:97-102 in `complete`, `snippet` (~:222-232). 07/06: the module doc (~:16-19), ~:63 in `complete`, `terms` (~:115-158). 07/07: `kinds` (~:264-290) | **Yes: `complete`** (~:50-114), about 35 lines apart. 06 rebases |
| `src/features/diagnostics.rs` | 07/04: ~:652. 08/05: ~:116-131, ~:181-187, ~:806-836 | No |
| `src/features/refactor.rs` | 07/03: `leading_block` (~:573-616). 08/06: ~:138-164, ~:311-325, ~:431-473, a helper beside ~:627 | No |
| `src/sparql/features/actions.rs` | 07/02: ~:196-210, `shortenable` (~:296-316). 08/04: ~:29-160 | No |
| `src/features/prefixes.rs` | 07/02, 03, 04: `Scope`, `Sweep` (~:17-145), ~:386-397, one new function after ~:495. 09/07: `recovered_names` (~:269-296) | No |
| `src/sparql/features/rename.rs` | 07/02: `sparql_term_edits` (~:299-322). 09/05, 09: ~:21-34, ~:163-232. 09/07: `rdf_term_rename` (~:245-298) only if its input type must widen | No; `rdf_term_rename` ends where `sparql_term_edits` starts |
| `src/jsonld/to_rdf.rs` | 07/11: `sort_statements` (~:102-128), ~:323-343 in `node`. 09/11: ~:269-284 in `node` | **Yes: `node`** (~:251-354), about 40 lines apart. 09 rebases |
| `src/rdfxml/xml.rs` | 06/01: one new function beside `Scanner`. 09/03: `Prolog` (~:243-256), ~:1360-1375 | No |
| `src/features/navigation/jsonld.rs` | 08/07: `Changes` (~:108-170). 09/12, 13, 14: ~:254-273, ~:58-100, ~:215-229 | No |
| `src/jsonld/source.rs` | 08/02: one field of `SourceIndex`, set in `finish` or by its caller, and only if that carrier is taken. 09/11: `UseKind`, `finish` | **Yes, if 08/02 takes that carrier: `SourceIndex::finish`.** 09 rebases |
| `tests/chaos.rs` | 06/11: `xml_completions_keep_the_parse` (~:838-858). 08/09: `fix_all_keeps_the_tokens` (~:1318-1333) | No |
| `test/shacl-sparql-editor.test.mjs` | 06/09 and 09/07: new tests | No |

**Wave D: 23 shared files** (10 and 11, then 12).

| File | Who edits what | Same function? |
|---|---|---|
| `src/batch.rs` | 10/11: `analyse_in` (~:278-292). 10/12: ~:274, ~:293-297, ~:648-654, new `Input::reasoning`. 12/04: `Input::new` (~:566, one argument). 12/19: `Problem` (~:196), after the merge | The same type, `batch::Input`; different functions. 12 rebases |
| `src/shacl/sparql.rs` | 10/17: `prepare` (~:91-130), `replace_path`. 12/19: the parser set-up in `prepare` (~:101-106) | **Yes: `prepare`.** In order by rule: 12/19 is built after PR 10 is merged |
| `src/features/shacl_lint/sparql.rs` | 10/17: `lint` (~:76), ~:162-263. 10/20: ~:71. 12/19: the parser set-up (~:70-75) | **Yes: the same lines.** In order by rule, as above |
| `src/features/shacl_validate.rs` | 10/07, 08, 15, 16, 19, 23: `Shared`, `validate_unit`, `Placer::described`, `term_name`, `result_key`, `component_message`. 12/19: `run` (~:256) | No; 12/19 after the merge |
| `src/cli/check.rs`, `src/cli/output.rs`, `src/owx/mod.rs` | 10/12, 10/13. 12/19, after the merge | In order by rule |
| `src/jsonld/mod.rs`, `src/ofn/mod.rs` | 11/03, 06, 07, 16, 18, 19. 12/19 (~:29-30, ~:64-69), after the merge | In order by rule |
| `src/features/diagnostics.rs` | 10/13: `syntax_errors` (~:574-624). 11/05: `jsonld_lints` (~:709, one call) | No |
| `src/server.rs` | 10/12: `reason` (~:1962-1990). 12/04: `sync_imports` (~:1267-1277) | No |
| `src/owx/reader.rs` | 11/16: `finish` (~:596-603). 11/17: `literal_body` (~:1538-1552). 12/15: `joins` (~:962-990) | No |
| `src/owx/tests.rs`, `src/owx/timing.rs` | 11/14: one count (~:1279). 11/01, 11/16: `work`, one test. 12/15: ~:636, ~:1558; one test (~:454) | No |
| `src/jsonld/format.rs` | 11/19: `write` (~:63), `same` (~:112). 12/14: `format` (~:21-26) | No |
| `src/reasoning/worker.rs` | 10/12: one helper. 12/20: tests, only if 04/22 moves | No |
| `src/syntax/splice.rs`, `src/oracle.rs`, `tests/chaos.rs` | 12/08: `Splice::new`, `relex`. 12/17: `oracle.rs` (~:61-131, ~:243-285), `chaos.rs`. 11/20: only if it is built | **Yes, if 11/20 is built** (`oracle.rs`, `chaos.rs`). In order by rule: 11/20 is then a PR of its own after PR 12 |
| `src/query/tests.rs`, `src/sparql/tests.rs`, `test/cli.test.mjs`, `tests/format.rs` | new tests in each PR (11/19: one line of `tests/format.rs` ~:555) | No |

Same-function overlaps that need a hand rebase: `pull_diagnostics`,
`watched_files_changed`, `register_watchers` and `request` in
`src/server.rs`, the `Document` struct, `sendAll` and `changed` in
`files.ts`, `ClientSetup`, and `activate` of `web/extension.ts` (all wave
B); `complete` in `completion/ofn.rs`, `node` in `jsonld/to_rdf.rs`, and
`SourceIndex::finish` if 08/02 takes that carrier (wave C). In each the two
PRs edit different lines. The wave D ones are kept
apart by the order of the tickets, not by a rebase.

## Coverage

`python3 -I docs/audits/2026-12-15/coverage.py`, last run 17 December 2026
on PR 12's branch, the last PR (exit 0). PR 10 has 24 tickets: the
script also counts the 12 rows of the line-count table in its README:

```text
all-bugs.tsv: 394 rows = 355 open bugs + 3 fixed by #227 + 34 merged duplicates + 2 heading rows
| PR | Tickets | Bugs | C | H | M | L | Duplicates beside a primary |
|---|---:|---:|---:|---:|---:|---:|---:|
| 01 | 16 | 27 | 5 | 3 | 12 | 7 | 1 |
| 02 | 14 | 19 | 2 | 7 | 8 | 2 | 0 |
| 03 | 19 | 37 | 0 | 3 | 25 | 9 | 4 |
| 04 | 23 | 24 | 0 | 2 | 17 | 5 | 2 |
| 05 | 17 | 25 | 0 | 2 | 23 | 0 | 0 |
| 06 | 12 | 32 | 0 | 2 | 20 | 10 | 9 |
| 07 | 17 | 33 | 0 | 2 | 18 | 13 | 1 |
| 08 | 10 | 15 | 0 | 5 | 10 | 0 | 1 |
| 09 | 16 | 40 | 0 | 9 | 25 | 6 | 5 |
| 10 | 36 | 43 | 0 | 1 | 28 | 14 | 2 |
| 11 | 21 | 31 | 0 | 2 | 20 | 9 | 5 |
| 12 | 21 | 29 | 0 | 0 | 21 | 8 | 1 |
| all | 222 | 355 | 7 | 38 | 227 | 83 | 31 |
OK: every open bug is in exactly one ticket of one PR; 22 count lines of READMEs and specs agree
```

What the script checks: each of the 355 open bugs is in exactly one
Findings cell, is named in that ticket's file and in that PR's spec; each of
the 31 merged duplicates of an open bug is in the ticket of its primary; the
3 bugs of #227, their 3 duplicates and the 2 heading rows (`A1/S8/Checked`,
`A1/S8/Still`) are in no ticket; each bug is in a PR that owns its
foundation; each PR's severity split is the sum of its old PRs in section 4
of the plan after the two corrections; the Coverage line of each README and
the count line of each spec say the same numbers. No README needed a
correction.

## TDD and principles

Every spec has "Seams under test" and "Principles". All 169 tickets with
findings have an acceptance line that names a test and says it fails on the
base before the fix; the 41 tickets with no finding (seams, oracles,
measurements, close-outs) state what they verify. There are 324 red-test
lines: 128 through a client, the protocol or the CLI, 16 in `tests/*.rs`,
180 in unit-test modules of `src/`.

Gaps found and fixed:

- PRs 01 and 02 named the test file and the scenario, and not the test: 42
  red lines got a test name (20 in PR 01, 19 in PR 02, 3 in PRs 06 and 07). Three red lines of
  PR 01 (tickets 01, 06, 07) named no file and got one.
- PRs 06 to 09: in a ticket with several `Red first` lines, only the first
  named its file and said "Fails on the base". Each of the four READMEs now
  states the rule for all of them. Tickets 09/02 and 09/03 named no file at
  all: fixed.
- Five red lines had no "fails" statement (01/03 twice, 09/02, 09/03,
  10/16): fixed.

Left as they are, for the maintainer to see:

- **01/01, `B2/T3/b2-T3-5` (critical).** Its red test,
  `a_save_between_staging_and_the_rename_is_kept`, cannot fail on `main`:
  it needs the `Staged::new` and `commit` split, which the ticket makes
  first with no change of behaviour. It is red after the split and before
  the second check. The audit's timing repro is not ported (an 8 MB file
  and a poll).
- **Unit tests as red tests.** PRs 06 (24 of 27), 07 (31 of 36) and 11 (17
  of 20) put most red tests in unit-test modules, on `pub(crate)` functions
  of a feature (`features::completion::complete` and the like). Each spec
  lists these functions under "Seams under test", and most of these tickets
  add one protocol case in a Node file as a later line. The maintainer
  confirms the seams when approving each spec (decision 1).

## Size

L tickets:

- **01/06** JSON-LD completion on `json::path_to` (about 150 new, 190
  deleted). The ticket says why it cannot be split; 01/05 was split off so
  that the critical `T2-01` does not wait for it.
- **04/19** `worker::Latest` (about 130 new and 200 deleted lines: M by
  what is new, L by the count; three loops move to one type together). It
  closes no finding and can move or be cut (decision 20).
- **11/19** borrowed strings in the JSON reader (250 to 400 lines, nearly
  all signatures; one type change; gated by the measurement of 11/18).
- **11/20** the `@graph` splice: two L tickets if built; not built by
  default (D8(a)). If built, it is a PR of its own after PR 12.

Large PRs (about 1,200 source lines or more): 01, 04, 09, 10, 11. In 04,
tickets 19, 21 and 22 can leave (about 400 lines). In 11, ticket 19 is 325
of the 1,450. 01 and 10 have two lanes each that share no file.

### Proposal: split PR 09 along its two tracks

Not applied; nothing is renumbered. PR 09's README already keeps the two
tracks in separate files.

| | 09a, track X (not JSON-LD) | 09b, track J (JSON-LD) |
|---|---|---|
| Tickets | 01 (the `verified` seam, parts a and b), 02 to 10, the track X rows of 15, a close-out | 11 to 14, the track J rows of 15, a close-out |
| Bugs | 27: 0 critical, 6 high, 18 medium, 3 low | 13: 0 critical, 3 high, 7 medium, 3 low |
| Source, rough | about 850 lines | about 350 lines |
| Source files | `src/features/navigation.rs`, `src/rdfxml/rename.rs`, `src/features/navigation/owl.rs`, `owl/owx.rs`, `src/sparql/structure.rs`, `src/sparql/features/{rename,navigation}.rs`, `src/ide/navigation.rs` (01b, 07, 08) | `src/jsonld/{expand,source,rename,to_rdf}.rs`, `src/features/navigation/jsonld.rs`, `src/ide/navigation.rs` (13: `rdf_term_at` only) |
| Tests | `tests/rename_oracle.rs`; `tests/rename_oracle_jsonld.rs` is made here (01a) with the cases of 01, 05 and 07; one test of 05 in `test/jsonld.test.mjs` | cases 11, 12 and 14 are added to `tests/rename_oracle_jsonld.rs`; `test/jsonld.test.mjs` |

- 09b builds on 09a: tickets 11, 12 and 14 are blocked by 01. So 09a merges
  first, and 09b is one more PR of wave C on top of it (or the first PR of
  wave D's start, if the maintainer prefers).
- `B2/T1/b2-T1-14` (05) and `B2/T1/b2-T1-1` (07) are JSON-LD findings that
  are fixed in track X's files; they stay in 09a.
- The files shared with PR 08 (`navigation/jsonld.rs`, `jsonld/source.rs`)
  and one of the three shared with PR 07 (`jsonld/to_rdf.rs`) are then all in
  09b; `features/prefixes.rs` and `sparql/features/rename.rs` stay in 09a.
- The cost: two close-outs, and two CHANGELOG entries for one user-visible
  subject ("rename is verified"). 09a is still the larger half.

## What the map check changed

- Cross-PR seam names: "DocKey" in PRs 03, 04 and 12 is now the real seam
  (`normalize_uri`, `file_key`); PR 09 named `ensure_indexed` as PR 03's
  barrier and now names `Server::settle_cross_file`.
- Blockers on optional tickets: 03/05 and 04/06 wait for 02/08 and hold
  with or without 02/13; PR 04's close-out, 10/07, 12/11 and PR 09's README
  no longer need 04/19.
- The completion oracle: PR 01's spec now says that PR 06 puts it in
  `tests/completion_oracle.rs`.
- 04/22 lists `test/query-lsp.test.mjs` in its Files, as 12/20 does.
- A cycle: 11/20 "lands after 12/17" while 12/19 waits for PR 11's merge.
  11/20, if built, is now a PR of its own after PR 12 (decision 50, M-6).
- The red-test fixes listed under "TDD and principles".
- Each README's Coverage section points to the one global script.
