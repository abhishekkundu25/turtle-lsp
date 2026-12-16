# Tickets: audit fix 01, data safety

Spec: [docs/specs/audit-fix-01-data-safety.md](../../specs/audit-fix-01-data-safety.md).
Findings: [ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md)
(old PRs 1, 3, 4 and 5: F1a, F2a, F3a, F5a) and
[all-bugs.tsv](../../audits/2026-12-15/all-bugs.tsv). Lock files in **bold**.
Integration branch: `fix/audit-01-data-safety`. PR wave A, with
[audit-fix-02-browser-save](../audit-fix-02-browser-save/README.md).

Every fix ticket is red, then green: the first acceptance line is a test
made from the audit's repro that fails on `main` (the implementer shows it
red), then the smallest fix at the root cause, then the class test named in
the ticket. The benchmark ticket (02) and the class-test ticket (10) state
the run that must fail on `main` in its place; the close-out (16) has none. Sizes are changed source lines without tests: S under about 100, M
100 to 300, L over 300.

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [A write-back replaces only the file it read](01-write-back.md) | A1/A5/A5-1, B2/T3/b2-T3-5 | done (3511e451) | — | **`src/cli/files.rs`** (`write_back` ~:525-570 and its tests), **`test/cli.test.mjs`** |
| 02 | [Writing 2,000 files takes about as long as checking them](02-write-speed.md) | — (P8; decision D2) | done (5afd4820, 0bfb36c3); benchmark run by the maintainer | 01 | **`src/cli/files.rs`** (one line in `write_back`), `bench/perf.mjs` (new scenario) |
| 03 | [Every reader of a disk file drops the byte order mark](03-bom-readers.md) | A1/S2/S2-7, A1/S9/S9-2, A1/S5/S5-5 | done (feebfb00) | — | `src/extensions/run_query.rs` (~:342), `src/settings.rs` (~:48), `src/ofn/expected.rs` (`word` ~:79-91), `test/bom.test.mjs` (new), `test/settings-file.test.mjs` |
| 04 | [Standard input replaces the file it names, through a link too](04-stdin-link.md) | A1/A5/A5-12 | done (b411cb21) | 01 | **`src/cli/files.rs`** (`Targets::read` ~:112-133, the context filter ~:362-368), `test/cli-stdin.test.mjs` |
| 05 | [A JSON-LD key completion keeps the member's value](05-jsonld-key-value.md) | B2/T2/T2-01 | done (72ce8315) | — | **`src/features/completion/jsonld.rs`** (`scan` ~:502-640, its tests), `test/jsonld.test.mjs` |
| 06 | [JSON-LD completion reads the member the parser reads](06-jsonld-path.md) | A1/S3/S3-09, A1/S3/S3-14, B1/S3/S3-N4 | done (caf46665, aa457bbe, 56cb5c8a) | 05 | `src/jsonld/json.rs` (`path_to`, new), `src/jsonld/json/tests.rs`, **`src/features/completion/jsonld.rs`** (`scan` deleted, ~:108-118) |
| 07 | [A key slot offers only keys that fit the object](07-jsonld-offers.md) | B2/T2/T2-10, B2/T2/T2-11, A1/A2/A2-12 | done (a71dd041) | 06 | **`src/features/completion/jsonld.rs`** (candidates ~:150-215), `src/jsonld/source.rs`, **`src/jsonld/expand.rs`** (opaque spans) |
| 08 | [A prefix is added to the context in force](08-jsonld-context-edit.md) | A1/A2/A2-11, A1/S3/S3-15, B2/T2/T2-07, B2/T3/b2-T3-8 | done (6a76c915) | 06 | `src/jsonld/context_edit.rs`, **`src/features/completion/jsonld.rs`** (the edit closure ~:229-245), `src/features/quickfix.rs` (~:464-486, ~:670-694) |
| 09 | [Trimming a JSON-LD label edits its `@value`](09-label-trim.md) | B2/T3/b2-T3-4 | done (28874802) | — | `src/features/curation.rs` (`string_token` ~:694-732, `whitespace` ~:654-680), **`src/jsonld/expand.rs`** (only if the `@value` span is missing), **`test/cli.test.mjs`** |
| 10 | [Class test: accepting any JSON-LD completion keeps the document](10-jsonld-sweep.md) | — (class test of 05-08) | done (900ef98e, 70046706) | 05, 06, 07, 08 | `tests/chaos.rs` (beside `xml_completions_keep_the_parse` ~:793) |
| 11 | [One bad message does not end the server](11-wire-frames.md) | B1/S3/X-1 (+dup B1/S8/X1), B2/T6/b2-T6-11 | done (731cf907) | — | **`src/server/wire.rs`** (`read` ~:86-95, `initialize_finish` ~:195-206, tests), `test/protocol-errors.test.mjs` |
| 12 | [Two revisions of one file are two documents](12-doc-key.md) | B2/T6/b2-T6-7 (decision D1) | done (61bf0787, 378c86b7) | — | `src/workspace/uri.rs` (`normalize_uri` ~:79-86, `file_key` new), **`src/workspace.rs`** (~:399, ~:438-480, ~:590-644), `src/workspace/document.rs` (~:29), **`src/workspace/contexts.rs`** (~:23, ~:89, ~:221: the call only), `src/features/navigation/jsonld.rs` (six calls), **`src/server.rs`** (~:1467-1490), **`src/workspace/tests.rs`**, **`src/server/tests.rs`** |
| 13 | [One source per file: the buffer, else the disk copy, else the import](13-active-layer.md) | B2/T1/b2-T1-11, A1/A5/A5-10, A1/S9/S9-1 | done (f3013d8e) | 12 | **`src/workspace.rs`** (~:446-460, ~:594-606, ~:632), `src/knowledge/update.rs` (~:205-258), `src/knowledge.rs`, `src/extensions/query.rs` (~:113-138), `src/knowledge/tests.rs`, **`src/workspace/tests.rs`**, **`src/server/tests.rs`**, `test/{reasoning,imports}.test.mjs` |
| 14 | [The same file under another state or spelling gives the same result](14-identity-leftovers.md) | B2/T5/b2-T5-8, B1/S3/X-2 | done (3841893d, 2603d5fd) | 12, 13 | `src/features/shacl_validate.rs` (~:263), **`src/workspace/contexts.rs`** (~:217-222), **`src/workspace/tests.rs`** |
| 15 | [The server ends when the client process is gone](15-client-process.md) | B2/T6/b2-T6-16 (decision N1) | done (beea72f4, 19c3ecb5) | 11 | **`src/server.rs`** (`configure` ~:244, `run` ~:463-505, `main_loop` ~:667-674), `src/server/client_process.rs` (new), `Cargo.toml`, `Cargo.lock`, `web/engine/Cargo.lock` (its `turtle-lsp` entry), `test/resources.test.mjs` |
| 16 | [Close-out](16-close-out.md) | — | done (this close-out) | 01-15 | `CHANGELOG.md`, `ARCHITECTURE.md`, `README.md`, `AGENTS.md`, the spec, this README |

## How the lock files stay apart

- **`src/cli/files.rs`**: 01 rewrites `write_back` (~:525-570) and adds
  tests beside `write_back_refuses_a_file_that_changed_since_it_was_read`
  (~:632). 02 removes one line inside the new `write_back`, after 01. 04
  edits `Targets::read` (~:112-133) and the context filter (~:362-368),
  after 01. One lane, in order.
- **`src/features/completion/jsonld.rs`**: 05 edits the forward run in
  `scan` (~:591-605). 06 deletes `scan`, `Frame`, `Expect` and
  `is_bare_token` (~:455-650) and changes the head of `complete_cut`
  (~:108-118). 07 edits the candidates (~:150-215). 08 edits the edit
  closure (~:229-245). 05, then 06; 07 and 08 after 06, separate hunks.
- **`src/server.rs`**: 12 edits `diagnostics_for` (~:1467-1490, the
  `cached_import` read). 15 edits `configure` (~:244), `run` (~:463-505) and
  one new `select!` arm in `main_loop` (~:667-674). 11 does not edit this
  file. Separate hunks.
- **`src/server/wire.rs`**: 11 only. 15 adds no code here: its watcher is a
  new file, with one new `mod` line in `src/server.rs`.
- **`src/workspace.rs`**: 12 replaces the `cached_import` flag (~:399,
  ~:446-471, ~:596, ~:632). 13, after 12, changes what a SPARQL buffer
  supersedes (~:450-460) and what `close_doc` and `sync` do for it
  (~:594-606, ~:632).
- **`src/workspace/tests.rs`**: 12 adds tests beside
  `normalize_uri_is_stable` (~:116) and
  `cached_imports_are_analyzed_but_not_registered` (~:202). 13 rewrites the
  second half of `sparql_documents_are_recognised_and_never_feed_the_index`
  (~:362). 14 adds one test beside
  `aliased_spellings_of_a_context_file_reach_its_users` (~:1781).
- **`src/workspace/contexts.rs`**: 12 changes the three calls that make a
  context file's key (~:23, ~:89, ~:221) to `file_key`, with no change of
  behaviour. 14, after it, changes what `context_changed` compares
  (~:217-222).
- **`src/server/tests.rs`**: 12 and 13 each add one test at the end of the
  file, in order.
- **`src/jsonld/expand.rs`**: 09 (wave 1) may add the span of a `@value`
  string where a value object is read; 07 (wave 3) records the span of a
  `@json` value. Separate hunks, one lane, in order.
- **`test/cli.test.mjs`**: 01 adds a test beside ~:547, 09 beside ~:194.
  Both are in wave 1 of one lane: separate places.
- **No file is in both lanes.** `src/extensions/run_query.rs` is lane A
  only (03 edits the read at ~:342): ticket 12 keeps `normalize_uri`'s name
  and signature for the document key, so the calls at ~:326 and ~:516 do
  not change. `src/features/navigation/jsonld.rs` is lane B only (12
  renames six calls); its token scan at ~:144 is a follow-up of lane A and
  is not edited here. This was checked with a script over the `Files:`
  lines of the tickets: the two lanes' sets do not meet.

## Lanes and waves

Two implementers, one lane each. The lanes share no source file and no test
file, so they can merge into the integration branch in any order.

- **Lane A, CLI and JSON-LD:** 01-10. Files under `src/cli/`,
  `src/jsonld/`, `src/features/{completion/jsonld,curation,quickfix}.rs`,
  `src/extensions/run_query.rs`, `src/settings.rs`, `src/ofn/expected.rs`,
  `tests/chaos.rs`, `bench/perf.mjs`.
- **Lane B, server and workspace:** 11-15. Files under `src/server/`,
  `src/server.rs`, `src/workspace/`, `src/workspace.rs`, `src/knowledge/`,
  `src/knowledge.rs`, `src/extensions/query.rs`,
  `src/features/shacl_validate.rs`, `Cargo.toml`.

| Wave | Lane A | Lane B |
|---|---|---|
| 1 | 01, 03, 05, 09 | 11, 12 |
| 2 | 02, 04, 06 | 13, 15 |
| 3 | 07, 08 | 14 |
| 4 | 10 | — |
| 5 | 16 (one implementer, after both lanes) | |

The five critical bugs are closed in waves 1 and 2: b2-T3-5 (01), T2-01
(05), X-1 (11), b2-T6-7 (12), b2-T1-11 (13). A decision that is not yet
approved blocks only its own ticket: D2 blocks 02, D1 changes 12, N1 blocks
15. No critical waits for a decision except b2-T6-7, whose red test and key
change hold under both answers to D1.

## Departures from the plan

The maintainer accepts no performance regression against `main`. That
rule replaced the ratio budgets of the spec while the lanes worked: a
changed hot path is no slower than `main` within the run-to-run spread.

- **01.** The red test of `B2/T3/b2-T3-5` was red after the split into
  `Staged::new` and `commit`, which changes no behaviour, and before the
  second stamp check (decision M-2), as the plan said.
- **02.** The 3x ratio of `cli-format-write` is a note in the row
  `format-write-tree` (`0bfb36c3`), not an expectation: CI's perf job
  fails on a failed expectation, and 3x is a target. A hand check, not the
  benchmark (load average 16, build without LTO): on 500 files `format`
  took 2,071 to 2,237 ms with the sync and 81 to 87 ms without it; on
  2,000 files it took 7 to 11 times `format --check` (311 to 501 ms
  against 42 to 44 ms). The write loop in `cli::format` and `cli::check`
  is sequential, and `--check` reads and formats in parallel. Parallel
  write-back is a follow-up.
- **03.** `ofn::expected::word` starts after the mark. At offset 0, before
  the mark, `ofn::expected::at` gives nothing, because
  `features::completion::ofn` cuts `word.start..offset`.
- **04.** Only the context filter changed (canonical paths compared).
  `Targets::read` did not need a change.
- **06.** Source lines went up by 96 net, not down as the ticket's size
  estimate said (about 150 new and 190 deleted). `path_to` takes the text
  as well (`path_to(doc, text, offset)`): comments and commas are not in
  `JsonDoc`. A parse of the whole text per request was about 1.6 times
  `main`, so completion parses less: the innermost closed object that
  expansion read around the cursor (`parse_at`), without the closed
  objects inside it that the cursor is not in, and a run of closed array
  items as one empty object (`json::parse_skipping`, `aa457bbe` and
  `56cb5c8a`). `json::parse_around`, the first cut, is gone.
- **07.** The test "completion in a key offers the context's terms" of
  `test/jsonld.test.mjs` asked in an object that has `knows` and expected
  `knows`. It now asks in an object without `knows`, and checks that an
  object with it does not get it.
- **08.** Completion takes the objects around the cursor from the index,
  as the quick fix does. `context_edit::Tokens` is `pub(crate)` and keeps
  each object's `@context`, so the quick fixes of one text read it once.
  Whether a context of an outer object reaches the place is asked of the
  place's active context: a term the context defines is that term there
  (`Tokens::reaches`). So a context that does not propagate, and one that a
  scoped context resets, are both passed over. A context that defines no
  term is asked for `"@propagate": false` in its object (in an array the
  entry does nothing); it then reaches only a place whose context still
  has the one before it, such as a value object (`7b34fd7e`).
- **09.** The label trim is an unsafe fix, as it was before: the CLI test
  runs `check --fix --unsafe-fixes`. `src/jsonld/expand.rs` did not change:
  the use of the `@value` key is in the source index already.
- **10.** The sweep found bugs in the code of 06, 07 and 08. They are fixed
  in `900ef98e`, each with a unit test on the reduced input, before the
  sweep's own commit (`70046706`). The sweep has four shards; its default
  run is one pass over every offset of 22 fixed texts and the JSON-LD
  corpus, and `CHAOS_ITERS` beyond the pass asks in mutated texts at 16
  offsets each. It fails on `4739fa2c` with `CHAOS_SEED=1592590369
  CHAOS_ITERS=495`, `CHAOS_ONLY=0` (T2-01), `6` (T2-10) and `16` (S3-15).
- **11.** All four pending tests of `test/protocol-errors.test.mjs` are
  promoted, `protocol:content-length-limit` too: the frame reader takes
  exactly `Content-Length` bytes. `Out::Rejected` is native only, so the
  browser build has no unused code.
- **12.** `Workspace::is_cached_import` is now `is_diagnosed`.
  `is_prefix_uri` refuses a view. After review (`378c86b7`): a view's kind
  comes from its file's name (`a.jsonld?revision=1` was parsed as Turtle);
  the two calls of the JSON-LD term rename that key a document use
  `normalize_uri` again; a view of a context file is no change of the
  context.
- **13.** `Knowledge` keeps `externals` (analysis URI to keys) and `held`
  (key to analysis and facts): an external source is held when its URI is
  a workspace source's, and active again when that source goes.
  `extensions::query::workspace_uris` is deleted. `DocKind::of` does not
  read the text of a SPARQL buffer, so an edit cannot turn a buffer from
  RDF to SPARQL.
- **14.** SHACL orders its documents by `(source is external, URI)`
  (`2603d5fd`), so the imports stay last in the shared graph, as they were
  under the order by source.
- **15.** `processId` is read from the raw `initialize` params in
  `Server::run`; `configure` did not change. `Ended::ClientProcessGone`
  (native only, `19c3ecb5`) does not join the reader, which waits on a
  pipe a bridge keeps open. A PID that names no process when the watch
  starts is not watched: that is a client in another process namespace,
  not one that ended.

### Ticket 06: JSON-LD completion against `main`

The parity proof for ticket 06, by lane A with
`$SP/wt/ab-06-completion.mjs` (not the benchmark). Both binaries were built
without LTO: `main` from `4739fa2c` (the plan commit on `8d0766c5`), the
branch at `56cb5c8a`. There were 16 rounds, each starting a new server of
each binary in turn. Each round timed 30 completion requests at each place
in the 30,000-line document of `bench/jsonld-gen.mjs` (634 KB), after 5
requests that were not counted. A cell is the median of the 16 round
medians in ms, with the least and greatest round median where they were
recorded. Load average 4 to 7.

| Completion at | `main` | Branch |
|---|---|---|
| A key of a person in the middle (the bench's place) | 0.815 (0.787–0.847) | 0.634 (0.620–0.651) |
| A key of the last person | 1.022 | 0.628 |
| A key of the top object, before `@graph` | 0.096 (0.092–0.104) | 0.100 (0.099–0.107) |
| A key of the top object, after `@graph` | 1.017 | 0.636 |

The row before `@graph` is 0.004 ms slower at p50, and the two ranges
overlap. There the branch reads the later members of the top object for
its keys (ticket 07), and passes each closed object of the graph at about
13 ns. The `jsonld-completion` row of `bench/perf.mjs` is the maintainer's
run.

## Follow-ups

Known before the work, with what the work changed:

- The interval between `commit`'s stamp check and the rename in
  `write_back` (01): an exchange rename closes it; platform code.
- Parallel write-back (02). Its condition holds: the hand check gave 7 to
  11 times `format --check` on 2,000 files, against the 3x target.
- A `DocKey` type for the workspace's maps and a `PhysicalPath` (12): the
  key is right once `normalize_uri` is; the type would make a wrong key a
  compile error. PR 03 changes the same maps and may take it.
- The token scans of `jsonld::context_edit` (`Tokens`) and
  `features::navigation::jsonld` (~:144) on `json::path_to` (06, 08).
- The client-process watcher on Windows (15).
- Guards around more phases of the main loop (O12 of the plan): no audit
  row and no repro; PR 04 moves those state groups.

From lane B (11-15):

- A file that the workspace imports, opened as SPARQL, reads the import
  again: the buffer masks the workspace copy, so the held import becomes
  active.
- The server still schedules reasoning after typing in a view, and on its
  open and close: a wasted run, not a wrong result.
- X-2 is fixed for a change on disk only: `context_changed` asks the file
  system only for a change on disk.
- `src/features/lens.rs` reads the syntax from a view's whole key, as
  `DocKind::of` did before `378c86b7`.

From lane A (01-10):

- Parallel write-back (above).
- The `[null]` scoped-context gap: `Tokens::reaches` sees that a scoped
  context resets a context only through a term that context defines. A
  context that defines no term is asked only whether it propagates: a
  reset of it by a scoped context is not seen. A remote context that does
  not propagate is not seen.
- The sweep's oracle limits: checks 2 and 4 are asked only of an item that
  replaces a word in valid JSON whose contexts load. Check 4 (the word
  reads back as the item's IRI) is not asked where a context of the
  document is `null` or an array that holds `null`, nor when the key
  replaced is `@context` or `@type`. Check 3 asks the keys of a value
  object itself, not those of an object inside it, which expansion does
  not read (`2f073722`).
- The token scan of `context_edit` (above). An empty gap after a value
  with no comma gets no key slot, as before.
- `Tokens::reaches` (`context_edit.rs` ~:146-151): a parent context with
  no term and `"@propagate": false` can still receive a prefix when the
  child node gets its own non-propagating type- or property-scoped
  context (its `at.previous()` is then set). Rare: the prefix stays
  undefined and the diagnostic shows it. Not fixed in PR 01.

## Validation (16 December 2026)

The checks ran on `56cb5c8a`, one at a time, each test run under
`timeout 120`. Native builds were release builds without LTO, as in CI's
test jobs. The machine's load average was 2 to 4.

| Check | Result |
|---|---|
| `cargo fmt --check`, Clippy on all targets with warnings denied | Passed |
| Library unit tests (`--skip timing_`) | 1,703 passed |
| `timing_` tests, one thread | 65 passed |
| Public interface (`--doc`) | 1 passed |
| The 22 files of `tests/` | 21 files passed. `vocabulary` failed one of its three tests: see below. 136 tests passed in all |
| `chaos` with new seeds, 20,000 iterations | Seed 2334615255 passed. Seed 278230440 failed once: see below (fixed in `2f073722`) |
| The 67 Node files of `npm run test:node`, one at a time | 955 tests: 952 passed, 2 skipped (`real`: no private fixtures; `versions`: `RELEASE_TAG` not set), 1 pending (`invalid-literal:xml-literal`, still failing). No pending test passes |
| `npm run test:latency` | 13 passed |
| `node web/build.mjs` | **Failed on `56cb5c8a`**: see below (fixed in `2a394f57`). With the one-line fix below: passed, engine 3,824,377 bytes gzipped of 3,900,000, four unused-code warnings |
| `web/test/engine.test.mjs` | 45 passed, on the build with the one-line fix |
| VS Code build and its 11 Node test files | 156 passed. The build copied the engine of the build with the one-line fix |
| `test/resources.test.mjs` | 19 passed, the client-process test among them |
| Processes and temporary files after the suites | No `turtle-lsp` process of the runs left; no test folder left in the system temp folder |
| `python3 -I docs/audits/2026-12-15/coverage.py`, the Coverage script below | Both passed: 27 bugs, 5 critical, 3 high, 12 medium and 7 low, in 16 tickets. Each of the 27 IDs is under Unreleased in `CHANGELOG.md` once, `B1/S8/X1` beside `B1/S3/X-1` |
| `bench/perf.mjs` against `main` | Not run here: the maintainer runs it |
| The other `web/test` files (`npm run web:test`), the suite inside VS Code, VS Code for the Web | Not run |

Failures (the first two are fixed since: see "After the validation"):

- **The browser engine does not build.** Ticket 03 (`feebfb00`) imports
  `workspace::without_bom` in `src/extensions/run_query.rs`, which the
  browser build compiles, but `src/workspace.rs` re-exports it only
  outside `wasm32`: `error[E0432]: unresolved import
  crate::workspace::without_bom`. The fix is one line: move
  `without_bom` from the `#[cfg(not(target_arch = "wasm32"))]` re-export
  of `disk` to the one above it. With it, the engine builds and
  `cargo fmt --check` and native Clippy pass; it is not committed here.
  CI's Browser and VS Code for the Web jobs fail until it lands.
- **The JSON-LD completion sweep found a case.**
  `CHAOS_SEED=278230440 CHAOS_ITERS=20000 CHAOS_ONLY=10371`, shard 3
  (`jsonld_completions_keep_the_document_3`): node keywords (`@id`,
  `@graph`, ...) are offered at a key of an object that is the value of an
  ignored `@`-key (`"@languexample.com/vocab/indexMap"`) inside a value
  object. The oracle takes the value object, whose span holds the cursor,
  as the object the cursor is in, so this may be a limit of the oracle
  and not a bug of completion. It is not investigated or fixed here. The replay line names no shard: with `CHAOS_ONLY`,
  the other three shards fail with "no item was accepted".
- **`tests/vocabulary.rs`** (`three_corpus_files_get_only_the_listed_unknown_terms`)
  reads a local `test/corpus/brick.ttl` of 18 October. Its SHA-256
  (`6631d217…`) is the one `4a121a22` replaced in
  `tools/corpus/sources.tsv` (now `f665c93e…`, the republished Brick
  1.5.0), and the test's expectations are for the new file. This branch
  does not touch the test or the vocabulary. `npm run corpus` refreshes
  the copy; it was not run (network).

### After the validation

- `2a394f57` makes the browser engine build: `without_bom` is re-exported
  for `wasm32` too.
- `2f073722` settles the sweep's case. It was a limit of the oracle, not a
  bug of completion: the object under a key that expansion drops (JSON-LD
  1.1 expansion, step 13.4) is no part of the value object around it, and
  check 3 now asks the value object's own keys. With `CHAOS_ONLY` the
  other shards pass, so a replay line replays alone.
- A review of the whole PR (head `2f073722`) found three bugs, fixed with
  a red test each where one can be written:
  - `8d2f1539`: an open view of a query file (`q.rq?rev=1`) was listed with
    the workspace's SPARQL documents, so references, the reference lens and
    a rename of an RDF term counted or edited the view beside its file.
  - `7b34fd7e`: `Tokens::reaches` took a context that defines no term to
    reach every place, so a parent context with `"@propagate": false` and
    no term took the prefix (B2/T2/T2-07 again), and it counted an escaped
    keyword key (`"\u0040vocab"`) as a term. The sweep reads both inputs.
  - `3cbc28d2`: `Staged::new` closes the temporary file before a failed
    write removes it. The review's sharing violation on Windows was not
    reproduced (the standard library opens files there with
    `FILE_SHARE_DELETE`), and no test can force that write to fail on
    every platform.
- Checks on the head with these fixes, release builds without LTO:
  `cargo fmt --check` and Clippy passed; 1,706 library unit tests, the
  public interface test and the 71 `chaos` tests passed (default seed and
  seed 60606); the completion sweep passed with seeds 60606 and 2026121701
  at 20,000 iterations; `node web/build.mjs` passed (engine 3.8 MB gzipped
  of 3.9 MB); the Node files `jsonld`, `cli`, `cli-stdin`, `sparql-rename`,
  `query-lsp`, `lens`, `protocol-errors` and `prefix-import` passed.

## Coverage

27 distinct bugs: 5 critical, 3 high, 12 medium, 7 low, plus 1 merged
duplicate (`B1/S8/X1`, with `B1/S3/X-1`). `A1/A5/A5-1` counts as low (the
maintainer's correction; the TSV still says critical). Checked with the
script below, run from the repository root: it builds the expected set from
ROOT-CAUSE-PLAN.md (the F1, F2, F3 and F5 lists, cut to old PRs 1, 3, 4 and
5 by the counts of section 4), reads the Findings column of this table, and
fails when an ID is missing, is in two tickets, or is not a row of
`all-bugs.tsv`.

<details><summary>The script (the same in both wave A READMEs; the argument names the PR)</summary>

```sh
python3 - 01-data-safety <<'PY'
import csv, re, sys
from collections import Counter
A = "docs/audits/2026-12-15/"
rows = {f"{r['audit']}/{r['report']}/{r['id']}": r["severity"]
        for r in csv.DictReader(open(A + "all-bugs.tsv"), delimiter="\t", quoting=csv.QUOTE_NONE)}
rows["A1/A5/A5-1"] = "low"  # the maintainer's correction
# Old PR of ROOT-CAUSE-PLAN.md section 4 -> (foundation, C/H/M/L of section 4, bugs).
OLD = {
  1: ("F1", "2/0/1/2", "A1/A5/A5-1 B2/T3/b2-T3-5 A1/S2/S2-7 A1/S5/S5-5 A1/S9/S9-2"),
  3: ("F2", "2/1/3/1", "B2/T6/b2-T6-7 B2/T1/b2-T1-11 A1/A5/A5-10 A1/S9/S9-1 A1/A5/A5-12 B2/T5/b2-T5-8 B1/S3/X-2"),
  4: ("F3", "1/0/2/0", "B1/S3/X-1 B2/T6/b2-T6-11 B2/T6/b2-T6-16"),
  5: ("F5", "1/2/6/3", "B2/T2/T2-01 A1/A2/A2-12 B2/T2/T2-10 A1/S3/S3-09 A1/A2/A2-11 B2/T2/T2-07 B2/T2/T2-11 "
                       "B2/T3/b2-T3-4 B2/T3/b2-T3-8 A1/S3/S3-14 A1/S3/S3-15 B1/S3/S3-N4"),
  2: ("F4", "2/4/2/0", "B2/T10/b2-T10-7 B2/T10/b2-T10-8 B2/T10/b2-T10-4 B2/T10/b2-T10-9 B2/T10/b2-T10-10 "
                       "B2/T10/b2-T10-11 B2/T10/b2-T10-19 B2/T10/b2-T10-20"),
  11: ("F4", "0/3/6/2", "B2/T10/b2-T10-3 B2/T10/b2-T10-12 B2/T10/b2-T10-13 B2/T10/b2-T10-2 B2/T10/b2-T10-5 "
                        "B2/T10/b2-T10-16 B2/T10/b2-T10-17 B2/T10/b2-T10-18 B2/T10/b2-T10-22 B2/T10/b2-T10-21 A1/S10/S10-4"),
}
PRS = {"01-data-safety": [1, 3, 4, 5], "02-browser-save": [2, 11]}
DUPS = {"B1/S8/X1": "B1/S3/X-1"}
ID = re.compile(r"(?:A1|B1|B2)/[A-Za-z0-9]+/[A-Za-z0-9-]+")
plan = open(A + "ROOT-CAUSE-PLAN.md").read()
sec2 = plan.split("## 2. The 12 Foundations")[1].split("## 3. Built on the Foundations")[0]
parts = re.split(r"^### (F\d+) — ", sec2, flags=re.M)
found = {parts[i]: set(ID.findall(parts[i + 1].split("- **IDs closed")[1].split("- **Property test")[0]))
         for i in range(1, len(parts), 2)}
tsv = {k: r["severity"] for k, r in ((f"{r['audit']}/{r['report']}/{r['id']}", r) for r in
       csv.DictReader(open(A + "all-bugs.tsv"), delimiter="\t", quoting=csv.QUOTE_NONE))}
order = ["critical", "high", "medium", "low"]
slug = sys.argv[1]
expected = []
for n in PRS[slug]:
    f, counts, ids = OLD[n]
    ids = ids.split()
    assert all(i in rows for i in ids), [i for i in ids if i not in rows]
    assert set(ids) <= found[f], (n, set(ids) - found[f])
    c = Counter(tsv[i] for i in ids)  # section 4 counts use the TSV's severities
    assert "/".join(str(c[s]) for s in order) == counts, (n, c)
    expected += ids
table = [l for l in open(f"docs/tickets/audit-fix-{slug}/README.md") if re.match(r"\| \d\d \|", l)]
seen = Counter()
for l in table:
    cell = l.split("|")[3]
    for i in ID.findall(cell):
        if i in DUPS:
            assert DUPS[i] in ID.findall(cell), f"{i} is not with its primary"
        else:
            seen[i] += 1
assert not [i for i, n in seen.items() if n > 1], "in two tickets"
assert set(seen) == set(expected), (set(expected) - set(seen), set(seen) - set(expected))
c = Counter(rows[i] for i in seen)
print(slug, len(seen), "bugs:", ", ".join(f"{c[s]} {s}" for s in order), "| tickets:", len(table))
PY
```

</details>

Last run, 16 December 2026: `01-data-safety 27 bugs: 5 critical, 3 high, 12 medium, 7 low | tickets: 16`.

The whole plan (all 12 PRs, each open bug in exactly one ticket) is checked by
`python3 -I docs/audits/2026-12-15/coverage.py`; its last output, the PR waves
and the files shared between PRs are in [the map](../audit-fix/README.md).
