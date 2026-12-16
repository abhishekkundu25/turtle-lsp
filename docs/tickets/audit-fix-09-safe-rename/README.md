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
| 16 | [Close-out, PR 09](16-close-out.md) | — | todo | 01-15 | `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, the spec, this README |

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

- **Known gaps, kept as follow-ups:** an `@index` property defined in a
  remote context; a rename started inside a SHACL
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
