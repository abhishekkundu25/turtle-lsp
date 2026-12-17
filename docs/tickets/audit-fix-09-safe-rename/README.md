# Tickets: audit fix 09, a rename that keeps the graph

Spec: [docs/specs/audit-fix-09-safe-rename.md](../../specs/audit-fix-09-safe-rename.md).
Findings: [all-bugs.tsv](../../audits/2026-12-15/all-bugs.tsv), by
`audit/report/id`; plan: [ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md)
F6b and F6c (old PRs 17 and 18). Lock files in **bold**. Integration
branch: `fix/audit-09-safe-rename`, built in PR wave C beside 06, 07 and
08. Two implementers: **track X** (Turtle, TriG, SPARQL, RDF/XML, OWL:
tickets 02-10) and **track J** (JSON-LD: tickets 11-14), on the seam of
ticket 01. Ticket 01 has two parts: 01a, the oracle harness (tests only,
track X writes it first), and 01b, the check (track J). "Blocked by 01a"
means the harness alone; "01" means both parts.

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
| 01 | [A rename is returned only when the workspace reads back as the renamed graph](01-verified-rename.md) | `B2/T1/b2-T1-8`, `B2/T1/b2-T1-9`, `B2/T1/b2-T1-2`, `B1/S3/S3-N1` | done | — (cross-file barrier of PR 03) | part a: `tests/support/rename.rs` (new), **`tests/rename_oracle.rs`** (new), **`tests/rename_oracle_jsonld.rs`** (new); part b: **`src/ide/navigation.rs`** (~:147-168, new function), **`src/features/navigation.rs`** (new `verified` after ~:706), **`src/rdfxml/rename.rs`** (~:330-372, beside ~:445), **`src/features/navigation/owl.rs`** (~:91-131), `src/workspace/contexts.rs` (~:158), **`test/jsonld.test.mjs`** |
| 02 | X: [The broken-file guards of RDF/XML run in linear time](02-guards-linear.md) | `A1/S4/S4-1`, `A1/A2/A2-18` | done | — | **`src/rdfxml/rename.rs`** (~:32-48, ~:100-107, ~:187-228, ~:291-320) |
| 03 | X: [The RDF/XML guards read what the scanner reads](03-rdfxml-guards.md) | `A1/A2/A2-13`, `B2/T1/b2-T1-10` | done | 02, 01a, 01b | **`src/rdfxml/rename.rs`** (~:115-182, ~:239-290), **`src/rdfxml/xml.rs`** (~:243-256, ~:1360-1375), `test/resolve-rename.test.mjs` |
| 04 | X: [The OWL guards read tokens and joined text](04-owl-guards.md) | `A1/A3/A3-2`, `A1/A3/A3-14`, `B1/S5/S5b-3` | done | 01a | **`src/features/navigation/owl.rs`** (~:312-359), `src/features/navigation/owl/owx.rs` (~:67-91), `test/ofn-editor.test.mjs`, `test/owx-editor.test.mjs` |
| 05 | X: [The new name is read as one IRI, and the prepared name reads back](05-new-name.md) | `A1/S8/S8-2`, `A1/A4/A4-07`, `B2/T1/b2-T1-14` | done | 01a | **`src/features/navigation.rs`** (~:505-540, ~:784-830), **`src/sparql/features/rename.rs`** (~:21-34, IRI branch), `test/resolve-rename.test.mjs`, **`test/jsonld.test.mjs`** |
| 06 | X: [A renamed use keeps the form and the prefix it was written with](06-written-form.md) | `B1/S8/B1`, `B1/S8/B8`, `A1/S6/S6-5` | done | 07 | **`src/features/navigation.rs`** (~:764-783, ~:936-964), `src/features/navigation/owl/owx.rs` (~:97-114, ~:183-228), `test/resolve-rename.test.mjs`, `test/owx-editor.test.mjs` |
| 07 | X: [A term rename reaches every use, or is refused](07-every-use.md) | `B1/S8/B2`, `B1/S8/B3`, `B1/S8/B7`, `B2/T1/b2-T1-1` | done | 01 | **`src/features/navigation.rs`** (~:852-950), **`src/features/prefixes.rs`** (~:269-296), **`src/ide/navigation.rs`** (~:250-300), `test/resolve-rename.test.mjs`, `test/shacl-sparql-editor.test.mjs` |
| 08 | X: [A shared prefix is renamed, and found, by its binding](08-shared-prefix.md) | `A1/A4/A4-06`, `B2/T1/b2-T1-5` | done | 01 | **`src/features/navigation.rs`** (~:280-328, ~:387-443, ~:600-706), `src/sparql/features/navigation.rs` (~:108-125, ~:198-215), **`src/ide/navigation.rs`** (~:62-110), `test/prefix-rename.test.mjs`, `test/sparql-navigation.test.mjs` |
| 09 | X: [A SPARQL prefix rename follows the source of the prefix at the cursor](09-sparql-prefix.md) | `A1/A1/A1-05`, `B2/T1/b2-T1-6` | done | 05 | **`src/sparql/features/rename.rs`** (~:21-34 prefix branch, ~:163-232), `test/sparql-rename.test.mjs` |
| 10 | X: [SPARQL scopes and IRIs as the evaluator has them](10-sparql-scopes.md) | `A1/A1/A1-04`, `A1/A1/A1-12` | done | 01a | `src/sparql/structure.rs` (~:397-404, ~:648-660, ~:1865-1881), `src/sparql/tests.rs` |
| 11 | J: [The JSON-LD index records every place a term is written](11-jsonld-uses.md) | `A1/S3/S3-06`, `A1/A2/A2-05`, `B1/S3/S3-K3`, `A1/A2/A2-06`, `B1/S3/S3-K1`, `B1/S3/S3-N3` | done | 01 | `src/jsonld/expand.rs` (~:1015-1019, ~:1108-1212), `src/jsonld/source.rs`, **`src/jsonld/to_rdf.rs`** (~:269-284), **`test/jsonld.test.mjs`** |
| 12 | J: [A JSON-LD rename works on the definition that governs the use](12-jsonld-definitions.md) | `A1/S3/S3-01`, `A1/A2/A2-02`, `A1/S3/S3-05`, `A1/S3/S3-03` | done | 01 | **`src/jsonld/rename.rs`** (~:97-160, ~:539-650), **`src/features/navigation/jsonld.rs`** (~:254-273), **`test/jsonld.test.mjs`** |
| 13 | J: [References and definition find JSON-LD terms where rename does](13-jsonld-targets.md) | `B2/T1/b2-T1-3`, `B2/T1/b2-T1-13`, `B1/S3/S3-N2` | done | — | **`src/features/navigation/jsonld.rs`** (~:58-100), **`src/ide/navigation.rs`** (~:333-345), **`test/jsonld.test.mjs`** |
| 14 | J: [The new JSON-LD form is checked in the context where it is written](14-jsonld-new-form.md) | `A1/A2/A2-03`, `A1/S3/S3-04`, `A1/A2/A2-04`, `A1/A2/A2-01`, `B2/T1/b2-T1-4` | done | 01 | **`src/jsonld/rename.rs`** (~:327-430, ~:480-510), **`src/features/navigation/jsonld.rs`** (~:215-229), **`test/jsonld.test.mjs`** |
| 15 | [The rename oracle over a workspace of every syntax](15-rename-oracle.md) | — | done | 01-14 | **`tests/rename_oracle.rs`**, `tests/support/rename.rs` |
| 16 | [Close-out, PR 09](16-close-out.md) | — | done | 01-15 | `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, the spec, this README |

Sizes (changed source lines, tests not counted): 01a tests only, 01b M
(about 180 lines, 60 of them moved), 02 S, 03 M (net
deletion), 04 M, 05 S, 06 M, 07 M, 08 M, 09 S, 10 M, 11 M, 12 M, 13 S,
14 M, 15 tests only, 16 docs only. No single ticket is L. The PR as a
whole is L (about 1,200 changed source lines by these estimates), which is
why it has two tracks; if it must be split for review, the cut is after
track X (01-10 and 15's rows for them), with track J as a second PR on
top.

## The two tracks

- **Track X** owns `src/features/navigation.rs`, `src/rdfxml/rename.rs`,
  `src/features/navigation/owl.rs` and `owl/owx.rs`,
  `src/sparql/structure.rs`, `src/sparql/features/{rename,navigation}.rs`,
  `tests/rename_oracle.rs`, and the Node files `resolve-rename`,
  `prefix-rename`, `sparql-rename`, `sparql-navigation`, `owx-editor`,
  `ofn-editor`, `shacl-sparql-editor`.
- **Track J** owns `src/jsonld/{expand,source,rename,to_rdf}.rs`,
  `src/features/navigation/jsonld.rs`, `tests/rename_oracle_jsonld.rs` and
  `test/jsonld.test.mjs`.
- Two findings the plan counts as JSON-LD are fixed in track X's files and
  sit there: `B2/T1/b2-T1-14` (ticket 05, the new-name reader) and
  `B2/T1/b2-T1-1` (ticket 07, which documents a term rename visits). Their
  red tests are cases in track J's oracle file and, for 05, one test in
  `test/jsonld.test.mjs`; see the lock files below.

## How the lock files stay apart

Inside this PR:

- **`src/ide/navigation.rs`** (both tracks): 01b edits `rename`
  (~:147-168) and adds a private collector after `annotated`; 07 (X) edits `rdf_rename`
  (~:250-300); 08 (X) edits `references` and `sparql_term_references`
  (~:62-110); 13 (J) edits `rdf_term_at` (~:333-345) and nothing in
  `references`. Four separate hunks.
- **`src/features/navigation.rs`** (track X, and one new function from
  01b): 01b adds `verified` after `rename` (~:706) and edits nothing
  else here; 05 edits `prepare_written`, `prepare_iri_rename` (~:505-540) and `renamed_iri`,
  `is_scheme`, `checked_iri` (~:784-830); 08 edits `references`
  (~:280-328), `highlights` (~:387-443) and the prefix branch of `rename`
  (~:600-706); 07 edits the document selection and the use collection of
  `rename_term` (~:852-950); 06, after 07, edits `renamed_iri_at`
  (~:764-783) and the write of each use (~:936-964). Track J edits
  nothing here: `prepare_rename` (~:461-464) already calls
  `check_term_renamable`, which 14 changes in its own file.
- **`src/rdfxml/rename.rs`**: 02 edits `line`, `quoted_prefix_and_alone`
  and the first half of `plan` (~:291-320); 01b, after 02, replaces the
  comparison in the second half of `plan` (~:330-372) with a call and
  adds the shared function beside `renamed` (~:445); 03, after both,
  edits ~:115-182 and ~:239-290.
- **`src/features/navigation/owl.rs`**: 01b replaces the comparison in
  `plan` (~:91-131) with a call; 04 edits `may_spell` and `spells`
  (~:312-359).
- **`src/sparql/features/rename.rs`**: 05 edits the IRI branch of
  `prepare_rename`, then 09 its prefix branch and `rename_prefix`.
- **`src/jsonld/rename.rs`** (track J): 12 edits `iri_edits` (~:97-160)
  and `term_edits` (~:539-650); 14 edits `definition_edits` (~:327-430)
  and the checks (~:480-510).
- **`src/features/navigation/jsonld.rs`** (track J): 13 edits `use_spans`
  and `definition_location` (~:58-100); 14 edits `check_term_renamable`
  (~:215-229); 12 edits the two `Origin` arms of `term_rename`
  (~:254-273).
- **`test/jsonld.test.mjs`**: 01, 11, 12, 13, 14 (track J) and 05 (track
  X, one test). Each adds its tests at the end of the section of its
  request (rename, prepareRename, references, documentHighlight); 05's
  test goes in the prepareRename section, which only 14 also touches, so
  05 lands before 14 or 14 rebases one test.
- **`tests/rename_oracle_jsonld.rs`**: cases are single functions
  appended in ticket order: 01, 05 (X), 07 (X), 11, 12, 14.
  **`tests/rename_oracle.rs`**: 01, 03, 04, 06, 07, 08, 09, 10, then 15.

Shared with other PRs of wave C (each PR on its own branch; the hunks do
not overlap):

- **`src/features/navigation/jsonld.rs`** (PR 08): PR 08 edits `Changes`
  and `push_spans` (~:108-170) and adds one test at the end of the test
  module. This PR edits ~:58-100, ~:215-229 and ~:254-273 and does not
  touch `Changes`.
- **`src/sparql/features/rename.rs`** (PR 07): PR 07 edits
  `sparql_term_edits` (~:299-322); this PR edits ~:21-34 and ~:163-232,
  and `rdf_term_rename` (~:245-298) only if 07 must widen its input.
- **`src/features/prefixes.rs`** (PR 07): this PR edits `recovered_names`
  (~:269-296) only; PR 07 edits `Scope` and `Sweep` (~:17-145),
  `declaration_keyword` (~:386-397) and adds one function after ~:495.
- **`src/jsonld/to_rdf.rs`** (PR 07): this PR edits the references made in
  `node` (~:269-284); PR 07 edits `sort_statements` and the graph ranges
  (~:102-128, ~:323-343).
- **`src/rdfxml/xml.rs`** (PR 06): this PR adds one field to `Prolog`
  (~:243-256) and sets it in the internal-subset reader (~:1360-1375);
  PR 06 adds one function beside `Scanner` (~:312-460).
- **`test/shacl-sparql-editor.test.mjs`** (PR 06): PR 06 adds a completion
  case; this PR a rename case, each at the end of its own section.
- **`CHANGELOG.md`**, **`README.md`**, **`ARCHITECTURE.md`**: each PR's
  close-out adds its own lines.

- **`src/jsonld/source.rs`** (PR 08): PR 08 adds one field to
  `SourceIndex` (a context did not load) and sets it where the error is
  raised; this PR edits `UseKind` and `SourceIndex::finish`.

Not shared in wave C: `src/features/navigation.rs`, `src/ide/navigation.rs`,
`src/rdfxml/rename.rs`, `src/features/navigation/owl*`,
`src/jsonld/{expand,rename}.rs`, `src/sparql/structure.rs`,
`test/jsonld.test.mjs`, `tests/chaos.rs` (not edited by this PR).

## Ticket waves

1. **A:** track X: 01a, then 02. Track J: 13, then 01b (after 02's hunk
   in `rdfxml/rename.rs`). Track X goes on with 04, 05 and 10 as soon as
   01a is in; they do not wait for 01b.
2. **B** (after 01b): X: 03, 07, 08. J: 11, 12, 14.
3. **C:** X: 06 (after 07), 09 (after 05).
4. **D:** 15 (track X writes the workspace and its rows; track J adds the
   JSON-LD targets).
5. **E:** 16, after the full validation.

## Seams this PR builds on

- The cross-file barrier of PR 03 (wave B, its ticket 09): a rename waits
  in `Server::settle_cross_file` (new there, called beside `ensure_indexed`
  in the cross-file request arms) until the files that read a saved `prefixes.ttl` or
  an edited context file are parsed again (`Workspace::settle_contexts`),
  and a `prefixes.ttl` has a saved and a live state (its ticket 08). 01
  compares with those parses; 08 reads the live state for an open prefix
  file. PR 03 adds no `workspace::deps` module, so "which documents read
  through this file" comes from `Session::prefix_file_for` and
  `src/workspace/contexts.rs`, as today.
- `analysis::LineStarts` of PR 03: every refusal's line comes from it
  (02 no longer counts lines by hand per occurrence).
- The document key and one active source per file of PR 01 (wave A, its
  tickets 12 and 13; no `DocKey` type lands, the key is the `String` of
  `workspace::uri::normalize_uri`): the documents a rename visits are the
  active sources; a virtual `?rev=` document is not among them under
  decision D1.
- `jsonld::json::path_to` of PR 01: 12 and 14 may use it to find a key's
  member; `json::value` (already in the tree) is enough for 13.
- `ClientCaps` of PR 04 (wave B, its ticket 08): the change annotations
  of an RDF/XML rename read the client capability as PR 04 leaves it; no
  edit here. Nothing here uses `worker::Latest` (PR 04's ticket 19, which
  is optional and can move to PR 12).

## Coverage

40 distinct bugs (0 critical, 9 high, 25 medium, 6 low) and 5 merged
duplicates, each in exactly one ticket, a duplicate beside its primary:
track X 21 bugs in tickets 02-10 (with `B2/T1/b2-T1-14` and
`B2/T1/b2-T1-1`, 23 ids there), the seam 4, track J 13 in tickets 11-14.
Checked by a script over `all-bugs.tsv`: it reads the Findings column of
the table above, compares it with the scope list of old PRs 17 and 18 (the
F6 ids of ROOT-CAUSE-PLAN.md section 2 minus old PR 16's 15, split by
section 4's counts), asserts the severity split from the TSV, that no id
is in two tickets, and that each id is named in its ticket file
(`python3 -I SP/waveC/coverage.py 09 <tree>`; SP is the planning
scratchpad, the script goes with the PR description).

The whole plan (all 12 PRs, each open bug in exactly one ticket) is checked by
`python3 -I docs/audits/2026-12-15/coverage.py`; its last output, the PR waves
and the files shared between PRs are in [the map](../audit-fix/README.md).

## Departures

- **Known gaps, kept as follow-ups:** an `@index` property is renamed in
  the context file that defines it; when that cannot be done the rename is
  refused, not done: the context is remote, or an inner `@context` gives
  the `@index` value's prefix another IRI at the map (`ctx.json` defines
  `items` with `"@index": "ex:slot"`, and `doc.jsonld` nests a child with
  `"@context": {"ex": "http://other.example/"}` and an `items` map; a
  rename of `http://other.example/slot` from `a.ttl` is refused, test
  `an_index_property_read_in_an_inner_context_is_renamed_or_refused`).
  Renaming it there would need the `@index` read in the map's context. A
  rename started inside a SHACL
  query literal answers "nothing to rename here" (references and renames
  started elsewhere reach the query since 07).
- **Ticket 15:** property 5 also asks that every edit of a rename lie in a
  range the references listed before it. "The same ranges, moved" alone
  passes when references and rename miss the same places. The oracle
  found one bug, fixed in its own commit: references did not list a
  JSON-LD context file's definition of an IRI, which an IRI rename edits.
  Reverts tried: 01 (property 1 fails on `k.jsonld`, the `@vocab` key
  capture), 06 (property 3 fails on the relative individual), 08 (property
  5 fails on the shared prefix). The 05 revert for property 4 was not
  tried; the stricter property 4 of the review fixes (the prepared name
  sent back must change no file) was red on 8 cases before its fix.
- **Files outside the lane list:** `tests/chaos.rs` (07: the oracle reads
  a SHACL query literal as SPARQL tokens), `src/features/embedded.rs` (07),
  `src/syntax/parser.rs` and `mod.rs` (07, `token_iri`), `src/ide/mod.rs`
  (`Session::find_key`, review fixes).
- **Shared with PR 07:** the review fixes rewrite `sparql_term_edits`
  (`src/sparql/features/rename.rs`), the hunk PR 07 edits: the two PRs
  merge in sequence.
- **Behaviour beyond the findings:** references with declarations list
  the term definitions JSON-LD documents write; the no-text rule is for
  RDF's and XSD's IRIs only, so it refuses a rename of `xsd:integer` in a
  workspace whose queries hold a number (`LIMIT 10` too) and of
  `rdf:first` in one whose queries hold a parenthesis.
- **Close-out:** the `editing` scenario of `bench/perf.mjs` has no
  rename row, so the ticket's "rename row beside the parse time" comes
  from the rename scripts of the lanes (below). `test/refactor.test.mjs`
  still asserted that a renamed `<#me>` becomes the `file:` URL of its
  document (the behaviour B1 removes); the close-out updated it in its own
  commit (`3442dc20`).

## Validation (17 December 2026)

The checks ran on `04514ff3`, the merge of `main` (`7d408706`, with PR 03
and PR 04) into the branch, which had no conflict (PR 07, #236, is not on
`main` yet); `test/refactor.test.mjs` ran again on `3442dc20`, its fix.
The close-out commit changes documents only; the coverage scripts and the
tests that read them (`versions`, the VS Code `settings-schema`) ran
again on its text. Each test run was
under `timeout 120`, one file at a time. Native builds for the tests were
release builds without LTO and with 16 codegen units, as in CI's test
jobs. Other agents worked on the machine: the load average was 4 to 43
during the test runs.

| Check | Result |
|---|---|
| `cargo fmt --check`, Clippy on all targets with warnings denied | Passed |
| Library unit tests (`--skip timing_`) | 1,817 passed |
| `timing_` tests, one thread | 75 passed |
| Public interface (`--doc`) | 1 passed |
| The 26 files of `tests/`, one at a time | 198 passed, 1 failed: `vocabulary`'s `three_corpus_files_get_only_the_listed_unknown_terms` (`brick.ttl` gives `unit:Kilo-FT3`, `unit:CentiM_H20_4DEG_C` and `rdf:Class` that the list does not have). It fails the same way on `main` with the same corpus, so it is not this PR's; the likely cause (not checked) is that the linked `test/corpus` is not the version the list was made for. `rename_oracle` 19 and `rename_oracle_jsonld` 21 passed, `chaos` 71 |
| 69 Node files (`test/*.test.mjs` but `latency`), one at a time | 1,022 passed, 3 skipped (a Windows-only `nvim-plugin` case, `versions` without `RELEASE_TAG`, `real` without the private fixtures), 1 pending (`invalid-literal:xml-literal`, still failing, so not to promote; the file is the same as on `main`). `refactor` failed once, see Departures; it passes after its fix |
| `npm run test:latency` | 13 passed |
| `node web/build.mjs` | Passed |
| `web/test/*.test.mjs`, one file at a time, `editor.test.mjs` in four parts by test name (11, 11, 11 and 12 of its 45 tests) | 23 files, 369 passed |
| VS Code: `npm run build` and the 18 Node test files | 194 passed |
| VS Code for the Web (`npm run test:web`, Google Chrome) | 17 of 17 checks passed. VS Code for the Web was copied from another worktree's `.vscode-test/web`, not downloaded |
| `python3 -I docs/audits/2026-12-15/coverage.py`, and the coverage script of this PR | Both passed: 40 bugs (9 high, 25 medium, 6 low) and 5 duplicates, each in one ticket. Each of the 45 IDs is under Unreleased in `CHANGELOG.md` once |
| Processes and temporary files after the runs | No `turtle-lsp` or browser process of these runs left. The first run of `editor.test.mjs`, stopped by `timeout`, left its Chrome profile in the system temp folder; it was removed. No other test folder of these runs was left |

### Benchmark

`main` (`7d408706`) and the branch (`04514ff3`) were built with the
shipped profile (fat LTO), each in its own target folder, and a copy of
the `main` binary served as a control. No build or test ran beside the
benchmark, but the machine was not quiet as AGENTS.md means it (load
average 4 to 9, other agents' work); the control measures that noise.
Twelve rounds, the order of the three binaries
rotated in each round: the rename scripts of the lanes (`ab.mjs`: "one",
a file of 20,000 triples with 20 uses; "many", 200 files of 1,000 triples
with one use each; 30 renames and 30 references per binary and round),
six rounds of `ab2.mjs` ("shapes", 300 SHACL queries that name the term
beside 50 files; "broken", 20,000 triples with one syntax error), and
`node bench/perf.mjs --only editing` against each binary. Each cell is
the median of the rounds' p50 in ms, with the range of the rounds.

| Row | `main` | Branch | Control | Verdict |
|---|---|---|---|---|
| rename, one | 1.27 (1.26-1.35) | 1.29 (1.26-2.94) | 1.27 (1.26-2.09) | Same work, slower by about 0.8%: small but repeatable (see below) |
| rename, many | 6.14 (6.08-6.37) | 6.19 (6.10-6.66) | 6.13 (6.08-6.35) | Same work, slower by about 0.5%: small but repeatable (see below) |
| references, one and many | 0.08 and 0.27 | 0.09 and 0.27 | 0.09 and 0.27 | Parity |
| rename, shapes | 0.10 (0.09-0.13) | 1.02 (1.01-1.03) | 0.09 (0.09-0.14) | New work: the branch renames the 300 queries and checks them, about 3 µs a use. `main` left them |
| references, shapes | 0.08 (0.08-0.10) | 0.30 (0.30-0.32) | 0.09 (0.08-0.10) | New work: the 300 query uses are listed, about 0.7 µs a use |
| rename, broken | 1.25 (1.24-1.36) | 1.44 (1.43-1.61) | 1.27 (1.24-1.27) | New work, +0.19 ms: the names of the statements that error recovery skipped are read (B2) |
| references, broken | 0.08 | 0.08 | 0.08 | Parity |
| `editing`: initialize, index-ready, open, keystroke, the four completions, definition, document-symbol, semantic-tokens, inlay-hint, format, run-query, the two RSS rows | | | | Parity: each branch-to-`main` ratio is within 0.93 to 1.02, and the control's within 0.96 to 1.07. Index-ready: 22.50, 22.85 and 22.75 ms (one sample a run) |

The "one" and "many" renames make the same edits as on `main`. In the
twelve rounds the branch was slower in 9 and 10 of 12 paired rounds, the
control in none. To settle it, 24 more rotated rounds of `ab.mjs` ran
with 60 renames per binary and round (load average 4 to 8):

| Row | `main` p50 (min) | Branch p50 (min) | Control p50 (min) | Branch minus `main`, paired | Control minus `main`, paired |
|---|---|---|---|---|---|
| rename, one | 1.26 (1.24) | 1.27 (1.25) | 1.26 (1.24) | +0.01 ms; p50 higher in 17 of 24 rounds, min in 15 | 0.00 ms; 6 and 7 of 24 |
| rename, many | 6.09 (6.05) | 6.12 (6.08) | 6.09 (6.05) | +0.03 ms; p50 higher in 18 of 24 rounds, min in 21 | +0.01 and 0.00 ms; 13 and 10 of 24 |

The gap is small (0.5% to 0.8%, far below the 6.4 ms parse of a
30,005-line file in the `open` row) but repeatable, and the control's is
not: by the maintainer's rule of no regression, this is a regression of
about 0.01 to 0.03 ms. Its cause was not measured. The lane's profile
(no LTO) put a 0.3 ms gap of the 200-file rename in the lexer's code
generation, and found everything the check adds under 0.05 samples a
rename; it did not look at the shipped profile at this resolution.

The S4-1 input (`blocked-quadratic.mjs` of the audit), one rename each,
shipped profile: at 10,000, 20,000 and 40,000 quotes of the shorter IRI
(1.2, 2.5 and 5 MB), `main` took 1,324, 5,509 and 22,615 ms (quadratic),
the branch 13, 4 and 12 ms. A2-18, a refused RDF/XML rename with 10,000,
20,000 and 40,000 uses (median of 5): `main` 215, 827 and 3,413 ms, the
branch 7.4, 10.6 and 21.5 ms.

The figures of the lanes (rename across SHACL queries 0.5 to 3.7 ms,
about 10 µs a use; references about 2 µs a use; a broken file +0.5 ms)
were measured without LTO on a loaded machine. On the shipped profile on
a quiet machine the same rows are 0.10 to 1.02 ms (3 µs a use), 0.7 µs a
use and +0.19 ms.

## Open points for the maintainer

- **Same-work rename, shipped build (decided: a separate PR after the audit
  series).** After 7a84b086 the server CPU per 200-file rename is equal to
  `main` in the profile (4.54 against 4.57 ms), but the round trip is still
  about 0.9% slower (6.155 against 6.100 ms p50, slower in 20 of 24 rounds;
  the one-file row is one 0.01 ms step). The planned follow-up: lex only the
  statements around each edit in a closed file, not the whole file (about
  4.3 of the 4.5 ms), which makes a rename clearly faster than `main`. The
  final benchmark of all PRs checks this row again.

1. **Rows that do new, correct work.** A rename now reaches the queries
   of SHACL shapes and checks them: on 300 queries, 0.10 to 1.02 ms
   (about 3 µs a use); their references 0.08 to 0.30 ms (about 0.7 µs a
   use). A Turtle file with a syntax error reads the statements error
   recovery skipped: +0.19 ms on 20,000 triples. Accept these, or ask for
   a cheaper form.
2. **A same-work rename row is slower.** A term rename that `main` makes
   the same way is 0.01 ms (one file of 20,000 triples, 0.8%) and 0.03 ms
   (200 files, 0.5%) slower, in most of 24 paired rounds; the control is
   not. The cause was not measured. Decide whether to profile it on the
   shipped profile before the merge, or to accept it.
3. **New refusals for RDF's and XSD's IRIs.** The rule "a document that
   says the IRI with no text refuses the rename" reads a query's tokens:
   a rename of `xsd:integer` is refused while any query of the workspace
   holds a number (`LIMIT 10` too), of `xsd:string` while one holds a
   plain string, and of `rdf:first`, `rdf:rest` or `rdf:nil` while one
   holds a parenthesis (`FILTER (…)` too). The refusal names the file and
   line. A finer rule would read the query's algebra; renaming these IRIs
   is rare.
4. **Follow-ups the lanes listed:**
   - An `@index` property defined in a remote context is refused, not
     renamed.
   - A rename started inside a SHACL query literal answers "nothing to
     rename here"; references and renames started elsewhere reach the
     query.
   - A term rename that the tokens do not prove parses each edited file
     again. Parsing only the statements an edit touches (the splice that
     keystrokes use) would make it cheaper.
   - The 200-file rename spends its time in the lexer of
     `refactor::text_edits`, on `main` too. In the CI profile (no LTO)
     the branch is 0.3 ms slower there, a codegen difference
     (`Syntax::tokens` is not inlined); the shipped profile is at
     parity.
   - The check compares triples in order: a JSON-LD rename that changes
     the order of the triples a document gives would be refused. None of
     the tests does so.
   - `Prolog::expanded` leaves a reference over the expansion budget as
     written, so a broken RDF/XML file that builds a name through an
     entity after an entity bomb does not block the rename. Very rare;
     not fixed.
   - `timing_a_refused_rename_counts_lines_once` failed under load 50 and
     more in the lanes, on the base too; it passed here.
   - `bench/perf.mjs` has no rename row. The scripts used here are
     `$SP/wt/tmp09x/ab.mjs` and `ab2.mjs`; a rename scenario in the
     benchmark would keep these rows.
5. **PR 07 (#236).** It changes `sparql_term_edits` in
   `src/sparql/features/rename.rs`, which this PR also rewrites. Whichever
   lands second merges the other: keep PR 07's indexed scope and
   shortener, and this PR's own-prefix, relative-IRI and no-text rules,
   then run the rename tests. When this README was written, `main` had
   one more commit (#237, CI only), not merged here.
