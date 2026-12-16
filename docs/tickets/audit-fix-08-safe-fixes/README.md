# Tickets: audit fix 08, fixes that are safe to apply

Spec: [docs/specs/audit-fix-08-safe-fixes.md](../../specs/audit-fix-08-safe-fixes.md).
Findings: [all-bugs.tsv](../../audits/2026-12-15/all-bugs.tsv), by
`audit/report/id`; plan: [ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md)
F6a (old PR 16). Lock files in **bold**. Integration branch:
`fix/audit-08-safe-fixes`, built in PR wave C beside 06, 07 and 09.

Line numbers (`~:N`) are those of the planning tree (`main` 8d0766c5).
Waves A and B land first and move some of them; find each hunk by the
function the ticket names.

Every ticket with findings is red, then green. Each acceptance line that
starts with `Red first` names a test that the implementer shows failing on
the base (`main` at the commit the PR branch is cut from) before the fix,
also where the line does not repeat "Fails on the base". A `Red first`
line that names no file is a test in the file that the `Red first` line
before it names. Then comes the smallest fix at the root cause, then the
class test the ticket or the oracle ticket names.

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [One fix round applies every fix that does not conflict](01-fix-round.md) | `A1/S10/S10-2`, `B2/T3/b2-T3-12` | done | — | **`src/batch.rs`** (~:42, ~:235-240, ~:447-512), `src/cli/check.rs` (~:90-98), `test/cli.test.mjs` |
| 02 | [A fix that does not remove its diagnostic is not applied again](02-fix-progress.md) | `B1/S10/S10b-1` | done | 01 | **`src/batch.rs`** (`fix_all_in`, round end), `src/jsonld/lint.rs` (~:128), **`src/jsonld/source.rs`** (one field), `test/cli.test.mjs` |
| 03 | [`check --fix` fixes only what the run reports](03-fix-filters.md) | `B1/S10/S10b-2`, `B1/S10/S10b-8` | done | 02 | **`src/batch.rs`** (~:44-49, ~:438-452, ~:749-754), `src/cli/check.rs` (~:52-53, ~:114-133), `test/cli.test.mjs`, `test/cli-codes.test.mjs` |
| 04 | [One fixer per query; a stale SPARQL spelling fix does nothing](04-sparql-fixer.md) | `A1/A1/A1-13`, `B2/T3/b2-T3-10` | done | — | **`src/sparql/features/actions.rs`** (~:29-160), **`src/batch.rs`** (~:694-731), `src/sparql/features/mod.rs`, `test/sparql-actions.test.mjs` |
| 05 | [An RDF fix needs the finding it was made for](05-live-finding.md) | `A1/A4/A4-13`, `B2/T3/b2-T3-1`, `B2/T3/b2-T3-2`, `B2/T3/b2-T3-3` | done | `json::path_to` (PR 01, ticket 06) | **`src/features/quickfix.rs`** (~:243-290, ~:505-533), **`src/features/diagnostics.rs`** (~:116-131, ~:181-187, ~:806-836), `test/unknown-term.test.mjs`, `test/label-lints.test.mjs` |
| 06 | [An edit never changes what the file is read as; an empty Extract does nothing](06-kind-and-extract.md) | `B2/T3/b2-T3-6`, `B2/T3/b2-T3-7` | done | — (reads the file-kind table of PR 03) | **`src/features/refactor.rs`** (~:138-164, ~:311-325, ~:431-473, beside ~:627), **`src/features/quickfix.rs`** (~:386-400), `test/refactor.test.mjs`, `test/cli.test.mjs` |
| 07 | [A JSON-LD rename collects each range once, in linear time](07-rename-changes.md) | `A1/A2/A2-15`, `A1/S3/S3-08` | done | — | **`src/features/navigation/jsonld.rs`** (~:108-170) |
| 08 | [Import quick fixes for a whole document in linear time](08-fetch-actions.md) | `B2/T7/b2-T7-14` | done | — | `src/imports/mod.rs` (~:613-640) |
| 09 | [The fix oracle](09-fix-oracle.md) | — | done | 01-06 | `tests/fix_oracle.rs` (new), **`tests/chaos.rs`** (~:1318-1333) |
| 10 | [Close-out, PR 08](10-close-out.md) | — | done | 01-09 | `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, the spec, this README |

Sizes (changed source lines, tests not counted): 01 M, 02 S, 03 S, 04 M,
05 M, 06 S, 07 S, 08 S, 09 tests only, 10 docs only. No L ticket.

## How the lock files stay apart

Inside this PR:

- **`src/batch.rs`**: 01, 02 and 03 all edit `fix_all_in` (~:447-512), a
  65-line function, so they run one after the other (01, then 02, then 03).
  04 edits only `Input::fixes` (~:694-731) and runs beside them. 03 also
  edits the code lists (~:44-49) and `as_fixes` (~:749-754), which no other
  ticket touches. New tests: 01 beside ~:1540 and ~:1573, 02 and 03 beside
  ~:1122, at separate places.
- **`src/features/quickfix.rs`**: 05 edits the `Fixer` fields and
  `written` (~:243-290) and the `unknown-term` and `label-whitespace` match
  arms (~:505-533); 06 edits `edit`/`quick` (~:386-400). Two separate
  hunks; 02 adds a test only.
- **`test/cli.test.mjs`**: 01, 02, 03 (in order) and 06. 06 adds its test
  after "format and check --fix: CRLF files stay CRLF" (~:574); 01-03 add
  theirs after "check --fix: a file whose name a URI must escape is fixed
  too" (~:218).

Shared with other PRs of wave C (each PR on its own branch; the hunks do
not overlap):

- **`src/features/navigation/jsonld.rs`** (PR 09, JSON-LD track): this PR
  edits only `Changes` and `push_spans` (~:108-170) and adds one test at
  the end of the test module. PR 09 edits `use_spans` and
  `definition_location` (~:58-100) and `check_term_renamable` and
  `term_rename` (~:215-320), and does not touch `Changes`.
- **`src/sparql/features/actions.rs`** (PR 07): this PR edits the quick-fix
  half (~:29-160); PR 07 edits `shortenable` and `shorten_all_edits`
  (~:290-415) and the lazy-action test at ~:200-206.
- **`src/features/diagnostics.rs`** (PR 07): this PR edits
  `vocabulary_terms`, `bare_replacement` and `jsonld_term_uses`; PR 07
  edits one call in `undeclared_prefixes` (~:652).
- **`src/features/refactor.rs`** (PR 07): this PR edits `resolve`,
  `extract_edits`, `organise` and adds `keeps_kind` after `apply` (~:627-650); PR 07
  edits `leading_block` (~:573-616).
- **`src/jsonld/source.rs`** (PR 09, track J): ticket 02 may add one
  field to `SourceIndex` (a context did not load), set in
  `SourceIndex::finish` or by its caller; PR 09 edits `UseKind` and the
  de-duplication in `finish`. One line each; if the two meet, 02 passes
  the document's errors to `undefined_prefixes` instead and edits no
  file of PR 09.
- **`tests/chaos.rs`** (PR 06): this PR adds one assertion in
  `fix_all_keeps_the_tokens` (~:1318-1333); PR 06 edits
  `xml_completions_keep_the_parse` (~:838-858). PR 09 does not edit the
  file.
- **`CHANGELOG.md`**, **`README.md`**, **`ARCHITECTURE.md`**: each PR's
  close-out adds its own lines under `## Unreleased` and its own rows. The
  PR that merges second rebases its close-out commit only.

Not shared in wave C: `src/batch.rs`, `src/cli/check.rs`,
`src/features/quickfix.rs`, `src/imports/mod.rs`, `src/jsonld/lint.rs`,
`test/cli.test.mjs`.
`test/jsonld.test.mjs` is run here and not edited (PR 09 adds tests
there).

## Ticket waves

1. **A:** 01, 04, 05, 06, 07, 08 (six slices; lock files as above).
2. **B:** 02.
3. **C:** 03.
4. **D:** 09.
5. **E:** 10, after the full validation.

One implementer can take 01, 02, 03 in order; the others are independent.

## Seams this PR builds on

- `jsonld::json::path_to` (PR 01, wave A): decoded sibling keys, for 05.
  If PR 01 lands the function under another name, 05 uses that one.
- The file-kind table (PR 03, wave B) through `Syntax::of`: read by 06,
  not edited.
- `cli::files::write_back` (PR 01 keeps its signature): `check --fix`
  writes through it; no edit here. "The active layer" is PR 01's one
  active source per file in `Knowledge`.

## Departures

- **01, inserts at one offset.** The spec lets any two inserts at one
  offset go in together. Only whole lines do (the text is one line and its
  line break): each fix's insert is made as if it were the only one, and
  the others do not compose. A query without a prologue gets
  `PREFIX p: <ns>` and a blank line per fix, an empty JSON-LD `@context`
  two members with no comma between them, a document without `@context`
  two `@context` members. Those inserts still take one round each, so a
  JSON-LD context with more than 20 undefined prefixes stops at the round
  cap, and the run says how many are left. Turtle and TriG declarations,
  and `PREFIX` lines after the first, are whole lines.
  `inserts_that_are_not_whole_lines_wait_for_the_next_round` pins the
  texts.
- **01, the round cap.** The run that stops at `MAX_FIX_ROUNDS` analyses
  the workspace once more to count `FixOutcome.left` (21 analyses, not
  20). A run that ends by itself does no extra analysis. The cap test uses
  real fixes: 25 undefined JSON-LD prefixes in one context.
- **01, the timing test** runs at 10,000 and 20,000 labels with the 5 ms
  allowance of the other short timing tests, not at a size where a run
  takes 20 ms at least: above about 1 MB of text the analysis itself grows
  by more than 2.2 per doubling on a loaded machine (memory, not the
  fixer). The edits of the round are added and built in linear time at
  every size measured (10,000 to 160,000).

- **04, the `PREFIX` line once per prefix.** Besides the set of current
  findings and "Add all missing prefixes", the base made the `PREFIX` edit
  again for each use of an undeclared prefix (`add_prefix` reads the query
  after the line each time). The fixer keeps it by prefix and namespace,
  as the RDF fixer keeps its declarations; without that the batch path
  stayed quadratic.
- **04, the live set** is made by `sparql::features::diagnostics` with the
  lints turned on, and is compared by code, range and replacement (the
  function gives ranges, in the fixer's encoding). The `was` text of the
  diagnostic is no longer read.
- **04, one test changed:**
  `quickfix::tests::a_change_to_a_full_iri_keeps_the_operator_apart` made
  its diagnostic by hand, for a term with no finding. It now takes the
  query's own `undescribed-term` finding (a workspace term that no
  prefixed name spells), and asserts the same edit.
- **04, the timing test** has one triple pattern per line and 10,000 and
  20,000 findings. On one 300 KB line, and from about 20,000 lines up, the
  analysis of the query itself (with no fixes asked) grows faster than its
  size; that is not the fixer and not in this PR.

- **05, the live set** is one cell per code (`unknown-term`,
  `undescribed-term`, `label-whitespace`), each filled by the check that
  reports the code and only when a diagnostic of that code is asked: a
  file of label fixes does not pay for the term checks.
- **05, how a JSON-LD spelling is verified.** The index does not say
  whether a string was expanded relative to the document or to `@vocab`.
  `jsonld_spelling` takes every way of the three that gives the use its
  IRI now and requires the new spelling to give the suggested IRI in each
  (as `jsonld::rename::rewrite_use` does with the use's role). Where none
  does (a definition read in another context), only the full IRI is
  written, and only if it reads back in all three.
- **05, `src/features/kept.rs`** (not in the ticket's list, in no ticket of
  waves C and D): `Kept::of` calls the new `diagnostics::term_findings`
  for the choice between `term_uses` and `jsonld_term_uses`, which the
  fixer needs too. 12 lines less there, no behaviour change.
- **05, `bare_replacement`** is gone with its unit test; its cases are
  `a_jsonld_fix_keeps_what_the_spelling_implies`, through the diagnostics.
- **05 changes a test of 01:** the trigger of
  `a_fix_that_writes_the_same_text_is_not_counted` was b2-T3-3 itself (a
  fix that wrote `ex:name` over `ex:name`). After 05 no producer attaches
  such a fix, so the rule is tested on the round's edits directly (the one
  test that reads `EditTransaction`), and the old input is
  `a_term_fix_under_a_prefix_that_holds_its_start_is_applied_once`.

- **06, a round of fixes** (`src/batch.rs`, beyond the ticket's files).
  `keeps_kind` checks each fix alone. Two removals of unused prefixes with
  a blank line between them each keep a `.rdf` file's start Turtle, and
  together leave `<s> <p> <o> .`, read as XML. In a file whose syntax its
  content gives, the round's edits take one fix that edits the start the
  sniff reads (`SNIFF_BYTES`); the next waits a round and is checked
  against the new text. `fixes_never_change_what_a_sniffed_file_is_read_as`
  and the CLI test cover it.
- **06, `keeps_kind` builds the sniffed start only** (64 KB), and nothing
  for edits past it: a large Turtle file under a `.owl` name with
  thousands of fixes is not copied once per fix.
- **06, the protocol test of the kind** asks `textDocument/codeAction`,
  not `codeAction/resolve`: no lazily resolved action (Shorten all,
  Extract prefix) can make Turtle start as XML, so the resolve path has no
  case to show. `resolve` calls `keeps_kind` all the same.

- **07, no field beside the list.** The spec puts a set of ranges per URI
  beside the list in `Changes`. `navigation::rename` (PR 09's
  `src/features/navigation.rs`) builds `Changes { by_uri }` by struct
  literal, so a new field would edit PR 09's file. `Changes::push` takes all
  the edits of one call and makes the range set once per call, seeded from
  the edits already there; `push_spans` calls it once per file, so the URI
  is resolved once. Same lookups, no new field.

- **02, the carrier** is one field of `SourceIndex`, `context_failed`,
  set through `Builder::context_failed` by the expander on every context
  error (`Expander::context_error` in `src/jsonld/expand.rs`, a file this
  ticket did not list: two lines). `finish` is not edited.
- **02, any context that is not applied,** not only one that did not
  load. A context that is invalid (`{"foaf": 5}`, `"@vocab": 5`,
  `"@version": 2`) is dropped whole too, and the fix added a member to it
  that it never read: one per run, so a second `check --fix` was never a
  no-op. PR 11 ticket 03 keeps the good definitions of a context with one
  bad one; then this flag should be set only where a context is dropped.
- **02, the progress rule is by place.** A fix taken in a round is
  remembered by its kind (file, code, message, text replaced, hashed) and
  where its diagnostic starts, mapped through the round's edits
  (`EditTransaction::moves`); offered there again in the next round, it
  did not remove its diagnostic and is not taken again (nor in later
  rounds). A diagnostic whose text an edit rewrote is not remembered. Two
  earlier forms failed: a set of kinds skipped an equal fix that had
  waited a round (a second `rdfs:labl` of Turtle under a `.owl` name, the
  third of three equal `@prefix` lines), and counts per kind took a
  finding that the parser's recovery makes appear once an equal one is
  fixed for a stuck one (chaos seeds 11 and 22).
  `equal_fixes_that_wait_are_applied_in_later_rounds`,
  `a_finding_that_appears_after_an_equal_one_is_fixed_is_fixed_too`.
- **02, the fix that keeps its diagnostic is a test-only source:** no real
  fix has that shape after the context change. `#[cfg(test)]
  tests::with_test_fixes` (called in `Input::fixes`) gives
  `invalid-literal` a fix that inserts a comment;
  `a_fix_whose_diagnostic_stays_is_applied_once` takes it.
- **02, `left`** counts the fixes not applied again as well as those the
  round cap leaves; the CLI line from 01 is unchanged.
- **03, `test/jsonld.test.mjs`** (PR 09 adds tests there; this PR was to
  run it only): "check --fix adds each missing prefix to the @context"
  asserted that the fix is safe. Under D3(b) it is not, so the test now
  asserts `safe: false` and runs `--fix --unsafe-fixes --select
  jsonld-undefined-prefix` (the `--select` keeps the unknown-term rename
  out, as plain `--fix` did). Three lines in one existing test.
- **03, the class table** lists the codes with a fix by hand (nine cases,
  Turtle, JSON-LD and SPARQL): `test/cli-codes.test.mjs` has no list of
  fixable codes to read. Each case fails on the base.
- **03, one predicate** (`shown` in `cli::check::run`) is used by the fixer
  and the report; the report keeps a `shacl-skipped` note whatever
  `--min-severity` says, as before. `code` and `severity` there now take a
  `Diagnostic`.

- **09, the inputs** are the fixtures that "fix all" writes and 14 seed
  texts from this PR's findings (`seeds` in `tests/fix_oracle.rs`): the
  fixtures alone have no case for most of them. Revert checks, each run
  once: without 02's context flag, convergence fails (`remote.jsonld`) and
  so does the syntax check (`invalid.jsonld`); without 04's live check of
  a SPARQL spelling fix, the stale replay fails (`query.rq`, `s:nam`
  deleted); with `keeps_kind` always true (06), the kind check fails
  (`kind.rdf`), and so it does with only Organise prefixes' check off:
  the kind check applies the refactorings too.
- **09, the round cap.** Convergence holds for a run that ends by itself.
  One that stops at `MAX_FIX_ROUNDS` (more than 20 members added to one
  JSON-LD context, the 01 departure) leaves fixes the next run applies,
  and says so; the seed adds 15 members. The chaos assertion asks a
  second run to apply nothing when the first applied fewer than 20 fixes
  (a run stopped by the cap applied one or more in each of 20 rounds).
- **09, a fix the chaos assertion found** (not one of the 15 findings): a
  SPARQL text with no operation can have a prologue declaration after a
  use (`foaf:x` then `VERSION "1.2"`); the undeclared-prefix fix put the
  `PREFIX` line there, where it declares nothing, and the next round
  removed it as unused, on every run. No declaration is offered after its
  use (`no_declaration_is_added_after_its_use`, chaos seed 1592590353,
  iterations 1071 and 1783). Its other findings (seeds 11 and 22) were in
  02's progress rule, fixed there.

## Validation (17 December 2026)

The checks ran on the merge of `main` into this branch (`4cc3169e`).
The close-out changes one source file: a `cfg_attr` on
`FixOutcome::left` and doc comments in `src/batch.rs`. Format, Clippy,
the library unit tests, `--doc`, the web build and engine test, the VS
Code tests, `test:latency` and the tests that read the documents ran
again after that change; the `timing_` tests, the files of `tests/` and
the other Node files ran before it. The checks ran one at a time, each
test run under `timeout 120`. Native test builds were release builds without LTO,
as in CI's test jobs. Other agents' builds loaded the machine: the load
average was 21 to 55 on 12 cores.

| Check | Result |
|---|---|
| `cargo fmt --check`, Clippy on all targets with warnings denied | Passed, again after the source change |
| Library unit tests (`--skip timing_`) | 1,814 passed, again after the source change. Among them `a_clean_check_looks_at_each_file_once`, which `main` brought in the merge |
| `timing_` tests, one thread | 73 passed, `timing_a_clean_check_of_40000_files_is_quick` of `main` among them. Alone, `timing_independent_label_fixes_scale_linearly` was over its bound in 4 of 5 runs: see "Timing under load" below |
| Public interface (`--doc`) | 1 passed, again after the source change |
| The 25 files of `tests/`, one at a time | 161 passed, 1 failed: `chaos` 71 (with the "fix twice" assertion), `fix_oracle` 3, `corpus_edits` 4, `refresh_oracle` 10, `server_lifecycle` 11, `format` 19, and the others. `vocabulary::three_corpus_files_get_only_the_listed_unknown_terms` fails the same way on `main`: the local `test/corpus/brick.ttl` is of 18 October, and the list in the test is of Brick 1.5.0 (9 December). It reports `rdf:Class`, `unit:CentiM_H20_4DEG_C` and `unit:Kilo-FT3`, which the list does not have. `check --select unknown-term` gives the same output for that file from both binaries |
| The 69 Node files of `npm run test:node`, one at a time | 1,021 passed, 3 skipped (`real`: no private fixtures; `versions`: no `RELEASE_TAG`; a Windows-only `nvim-plugin` case), and the one pending (`todo`) test of `invalid-literal` still pending |
| `npm run test:latency` | 13 passed |
| `node web/build.mjs`, `web/test/engine.test.mjs` | 46 passed. The warning "field `left` is never read" is gone. Four other dead-code warnings remain, in `src/server.rs` and `src/server/hovers.rs`, which this PR does not change |
| VS Code: `npm run build` and its Node test files | 194 passed |
| `python3 -I docs/audits/2026-12-15/coverage.py`, and the Coverage script below | Both passed: 15 bugs (5 high, 10 medium) and 1 duplicate. Each ID is under Unreleased in `CHANGELOG.md` once, the duplicate beside its primary |
| The tests that read these documents, on the final files: `test/versions.test.mjs`, `test/release-targets.test.mjs` | 16 passed, 1 skipped (`RELEASE_TAG` not set) |
| Processes and files after the runs | No server of these runs left running, no tracked file changed by a run |

**Timing under load.** `timing_independent_label_fixes_scale_linearly`
(ticket 01; `main` has no such test) passed in the full `timing_` run.
Alone at load 35 to 45 its ratio was over the 2.2 bound in 4 of 5 runs:
20,000 labels took 2.8 to 4.3 times as long as 10,000 in wall time. The work is linear. The instructions that
`check --fix --unsafe-fixes` retires (`/usr/bin/time -l`), which load
does not change, on 10,000, 20,000 and 40,000 labels with spaces: 656,
1,281 and 2,538 million on this branch (1.95 per doubling), against
1,403, 4,429 and 15,439 million on `main`. A plain `--fix` on the same
files, which analyses them once and has no safe fix to apply: 578, 1,132
and 2,242 million. The ratio in the test is wall time under load
(scheduling and memory), not the fixer. The test's 5 ms allowance is
small at those sizes; the maintainer may want a quiet-machine run of it.

**Before and after** (the figures of the CHANGELOG lines). Labels and
SPARQL: the release binaries with LTO of `main` and of this branch,
alternated, five runs each, at load 40 to 50; the wall times are the
range of the runs. `check --fix --unsafe-fixes` on 40,000 labels with
spaces: `main` 1,521 to 5,270 ms, this branch 219 to 533 ms; 15,439 and
2,538 million instructions. `check --format json` on a query with 20,000
findings (10,000 lines): `main` 5,196 to 17,990 ms, this branch 285 to
539 ms; 78,440 and 2,179 million instructions. Import
quick fixes and JSON-LD rename: "before" is the red run of tickets 08 and
07 on the base (a release build without LTO of `int/wave-b`, load above
40); "after" is the same `timing_` test on this branch, which prints its
figures in a copy of the tree: 8,000 imports 2.331 s before, 1 to 3 ms
after; 20,000 uses 0.243 s before, 8 ms after.

**Benchmark.** `node bench/perf.mjs --only
check-cli,undeclared-prefix,cli-format-write`, with the release profile
(fat LTO) of `origin/main` (`7d408706`), of this branch (`4cc3169e`), and
a second copy of the `main` binary as a control (an A/A run). Each binary
ran once first to warm up. Then 8 rounds, the order of the three
rotated each round. The figures are the minimum and the median of the
rounds' p50, in ms. Load average 43 to 55.

| Row | `main` min / median | branch min / median | control min / median | branch / `main` | control / `main` |
|---|---|---|---|---|---|
| `check-workspace` (202 files, 180,000 triples, 1 shape) | 125.7 / 135.9 | 123.8 / 159.8 | 127.0 / 155.8 | 1.18 | 1.15 |
| `format-check-tree` (2,000 unformatted files) | 75.8 / 127.3 | 77.1 / 157.1 | 101.5 / 159.0 | 1.23 | 1.25 |
| `format-write-tree` (2,000 files rewritten) | 573.9 / 948.3 | 529.1 / 1321.2 | 639.9 / 1305.4 | 1.39 | 1.38 |
| `prefix-open` (20,000 lines) | 206.2 / 302.1 | 227.1 / 428.4 | 202.8 / 321.4 | 1.42 | 1.06 |
| `prefix-keystroke` (20,000 lines) | 191.4 / 244.2 | 224.2 / 347.0 | 216.1 / 321.5 | 1.42 | 1.32 |
| `check-prefix` (20,000 lines) | 87.0 / 91.6 | 90.5 / 96.6 | 86.0 / 94.8 | 1.05 | 1.03 |

`prefix-open` was 1.42 against 1.06 for the control, so
`undeclared-prefix` ran again alone, 12 rounds, rotated, load 46 to 55:

| Row | `main` min / median | branch min / median | control min / median | branch / `main` | control / `main` |
|---|---|---|---|---|---|
| `prefix-open` | 217.7 / 261.4 | 158.3 / 262.6 | 189.7 / 321.4 | 1.00 | 1.23 |
| `prefix-keystroke` | 159.5 / 269.1 | 220.9 / 260.4 | 193.7 / 304.4 | 0.97 | 1.13 |
| `check-prefix` | 72.9 / 88.8 | 76.8 / 89.5 | 78.5 / 91.9 | 1.01 | 1.03 |

No row is a regression: in each, the gap between the branch and `main` is
not clearly bigger than the gap between the control and `main`. The first
`prefix-open` figure was noise: with 12 rounds it is 1.00. The control
was up to 1.38 times `main` with the same binary, so this machine cannot
show a regression smaller than that. One figure to watch on a quiet
machine: the minimum of `prefix-keystroke` is the branch's highest in
both runs (224 and 221 ms, against 191 and 160 for `main` and 216 and
194 for the control).

## Open points for the maintainer

The PR ships with these three behaviours. Each one needs a decision; none
is done as a follow-up yet.

- **(a) The round cap: fix twice is not always fix once.** `check --fix`
  stops after `MAX_FIX_ROUNDS` (20) rounds. Inserts at one offset that are
  not whole lines take one round each (01, the departure "inserts at one
  offset"). So with `--unsafe-fixes`, a JSON-LD `@context` with more than
  20 undefined prefixes stops at the cap. The run says
  `N fixable problems left; run check --fix again`, and a second run
  applies more. The fix oracle and the chaos assertion allow this case
  only (09, "the round cap"). The choices: keep it; make inserts into one
  JSON-LD context compose, so that they go in one round; or raise the cap.
- **(b) Any JSON-LD context error hides every `jsonld-undefined-prefix`
  warning of the document.** Ticket 02 sets `SourceIndex::context_failed`
  on each context error, not only when a remote context does not load,
  because an invalid context is dropped whole too. A document with one bad
  term definition in its context gets no undefined-prefix warning and no
  fix. Revisit this when PR 11 merges: its ticket 03 keeps the good
  definitions of a context with one bad one. Then set the flag only where
  a context is dropped whole.
- **(c) The progress test uses a fix source that exists only in tests.**
  No real fix leaves its diagnostic in place after ticket 02. So
  `a_fix_whose_diagnostic_stays_is_applied_once` takes a fix that
  `#[cfg(test)] tests::with_test_fixes` gives to `invalid-literal`
  (called from `batch::Input::fixes`). The choices: keep the hook; or
  delete the test and the hook, and let the fix oracle and the chaos
  assertion cover the rule.

Also seen, outside this PR's files and not changed here:

- `check --help` (`src/cli/mod.rs`) says `--unsafe-fixes` applies "did
  you mean" renames. It does not name the trim of a label's whitespace
  (already so on `main`) nor the JSON-LD prefix fix of D3(b).
- The local `test/corpus/brick.ttl` is older than the list in
  `tests/vocabulary.rs` (see Validation). CI downloads the corpus, so
  only a local run fails.

- From the re-review of the review fixes (not a regression, left as it is):
  a JSON-LD `undescribed-term` diagnostic whose fix would write a key the
  object already has keeps its `data.replace`; the collision is checked
  when the fix is asked for (`Fixer::replaceable`), which every client of
  this repository and `check --fix` go through. A client that applied
  `data.replace` without a code action could still write the key.

## Coverage

15 distinct bugs (0 critical, 5 high, 10 medium, 0 low) and 1 merged
duplicate (`A1/S3/S3-08`, beside its primary `A1/A2/A2-15`), each in
exactly one ticket. Checked by a script over `all-bugs.tsv`: it reads the
Findings column of the table above, compares it with the scope list of old
PR 16 (the F6 ids of ROOT-CAUSE-PLAN.md section 2, split by section 4's
counts), asserts the severity split from the TSV, that no id is in two
tickets, that a duplicate sits with its primary, and that each id is named
in its ticket file
(`python3 -I SP/waveC/coverage.py 08 <tree>`; SP is the planning
scratchpad, the script goes with the PR description).

The whole plan (all 12 PRs, each open bug in exactly one ticket) is checked by
`python3 -I docs/audits/2026-12-15/coverage.py`; its last output, the PR waves
and the files shared between PRs are in [the map](../audit-fix/README.md).
