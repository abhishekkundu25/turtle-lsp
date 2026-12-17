# Tickets: audit fix 07, prefix scopes and the knowledge index

Spec: [docs/specs/audit-fix-07-prefixes-and-index.md](../../specs/audit-fix-07-prefixes-and-index.md).
Findings: [all-bugs.tsv](../../audits/2026-12-15/all-bugs.tsv), by
`audit/report/id`; plan: [ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md)
F7 and F8 (old PRs 15 and 19). Lock files in **bold**. Integration branch:
`fix/audit-07-prefixes-and-index`, built in PR wave C beside 06, 08 and 09.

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
| 01 | [The shortener finds a prefix by lookup](01-shortener-index.md) | `B2/T2/T2-14` | done | — | **`src/syntax/names.rs`** (~:105-138) |
| 02 | [A pass over a query keeps one scope](02-scope-sweep.md) | `A1/S2/S2-1`, `A1/A1/A1-11`, `B2/T1/b2-T1-7` | done | 01 | **`src/features/prefixes.rs`** (~:17-145), **`src/sparql/features/diagnostics.rs`** (~:95-115), **`src/sparql/features/actions.rs`** (~:196-210, ~:296-316), **`src/sparql/features/rename.rs`** (~:299-322) |
| 03 | [One iterator finds the runs of directives](03-directive-runs.md) | `A1/S8/S8-6`, `A1/A4/A4-15`, `B2/T3/b2-T3-11`, `B2/T3/b2-T3-9` | done | — | **`src/features/prefixes.rs`** (new function after ~:495), **`src/features/refactor.rs`** (~:573-616), **`src/features/symbols.rs`** (~:36-49, ~:336-352), `test/display.test.mjs` |
| 04 | [The declaration keyword is found by search, and the message uses it](04-declaration-keyword.md) | `A1/S1/S1-5`, `A1/S8/S8-10` | done | — | **`src/features/prefixes.rs`** (~:386-397), **`src/features/diagnostics.rs`** (~:652) |
| 05 | [Two different IRIs are never shown as one name](05-shown-name.md) | `A1/A1/A1-07` | done | — | `src/features/hover.rs` (~:258-269), `test/query-request.test.mjs` |
| 06 | [The terms of a namespace are a range](06-terms-in.md) | `A1/A3/A3-10`, `A1/A3/A3-13`, `B1/S5/S5b-5` | done (A3-10, A3-13; S5b-5 in PR 06, commit `07/06: OWL Functional completion offers the project's prefixes (S5b-5)`) | — | **`src/knowledge/read.rs`** (~:435-449, one new function), **`src/features/completion.rs`** (~:366-412), **`src/features/completion/ofn.rs`** (~:16-19, ~:63, ~:115-158), `test/project.test.mjs` |
| 07 | [One function says what a type makes its subject](07-term-kind.md) | `B1/S8/B6`, `A1/S10/S10-6`, `A1/A3/A3-4` | done | — | `src/knowledge/facts.rs`, `src/knowledge.rs`, **`src/features/symbols.rs`** (~:13-29), `src/features/hierarchy.rs` (~:44-68), **`src/features/completion.rs`** (~:886-899), **`src/features/completion/ofn.rs`** (~:264-290), `src/extensions/graph.rs` (~:894-903), `src/features/semantic.rs` (~:379-395, optional), `test/hierarchy.test.mjs`, `test/graph.test.mjs` |
| 08 | [The vocabulary data records datatypes](08-vocab-datatype.md) | `A1/S7/S7-15` | done | — | `tools/build-vocab.mjs`, `tools/vocab-lib.mjs`, `data/vocab.tsv`, `src/vocab.rs`, `src/features/shacl_lint.rs` (~:330-361), `test/vocab-build.test.mjs`, `tests/vocabulary.rs`, `test/shacl-lint.test.mjs` |
| 09 | [Type and instance lists are built with a set beside them](09-knowledge-sets.md) | `A1/A5/A5-8`, `B2/T2/T2-15`, `B2/T4/b2-T4-5` | done | — | **`src/knowledge/read.rs`** (~:294-320, ~:520-537), `src/features/completion/ranking.rs` (~:457-464, ~:513-529), `src/knowledge/tests.rs` |
| 10 | [Query rendering and the query request in linear time](10-query-sets.md) | `A1/A1/A1-15`, `B2/T6/b2-T6-15` | done | — | `src/query/render.rs` (~:425-450), `src/extensions/query.rs` (~:196-225) |
| 11 | [The outline is bounded and follows the parse](11-outline.md) | `A1/A4/A4-20`, `A1/A4/A4-16`, `A1/S3/S3-02` | done | 07 | **`src/features/symbols.rs`** (~:90-165, ~:170-240), **`src/jsonld/to_rdf.rs`** (~:102-128, ~:323-343), `test/display.test.mjs`, `test/nquads.test.mjs` |
| 12 | [Inlay hints sit after the term and inside the range asked](12-inlay.md) | `A1/S8/S8-9`, `A1/A4/A4-14` | done | — | `src/features/inlay.rs` (~:24-60), `test/display.test.mjs` |
| 13 | [A triple with an undeclared prefix describes nothing](13-unresolved-triples.md) | `A1/A1/A1-16` | done | — | `src/analysis.rs` (~:372-393), `test/display.test.mjs` |
| 14 | [Quoted triples and JSON-LD value objects keep their roles for colour](14-semantic-roles.md) | `B2/T4/b2-T4-9`, `B1/S1/b1-S1-2` | done | — | `src/syntax/parser.rs` (~:1343-1350, ~:1384-1395, ~:1507-1511), `src/syntax/mod.rs` (`Role`), `src/features/semantic.rs` (~:106-246, ~:348-353), `test/lsp.test.mjs` |
| 15 | [Three lints read the same data wherever it is written](15-lint-readers.md) | `B1/S2/S2b-6`, `A1/S8/S8-7`, `A1/A4/A4-17` | done | 02 | **`src/sparql/features/diagnostics.rs`** (~:72-90), `src/features/curation.rs` (~:300-359), `src/features/skos_structure.rs` (~:149-169), `test/lint.test.mjs` |
| 16 | [The kind table and the name round trip](16-kind-oracle.md) | — | done | 05, 07, 08, 11 | `test/term-kind.test.mjs` (new), `src/features/hover.rs` (tests) |
| 17 | [Close-out, PR 07](17-close-out.md) | — | done | 01-16 | `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, the spec, this README |

Sizes (changed source lines, tests not counted): 01 S, 02 M, 03 M, 04 S,
05 S, 06 S, 07 M (net deletion), 08 S (plus generated data), 09 S, 10 S,
11 M, 12 S, 13 S, 14 M, 15 S, 16 tests only, 17 docs only. No L ticket.
14 is the one with the widest reach (a change of `syntax::Role`); if the
compiler lists more than about 20 sites, it is split into "parser and
`Role`" and "semantic tokens".

## How the lock files stay apart

Inside this PR:

- **`src/features/prefixes.rs`**: 02 edits `Scope` and `Sweep` (~:17-145);
  04 edits `declaration_keyword` (~:386-397); 03 adds one function after
  `declarations_edit` (~:495). Three separate hunks; new tests at separate
  places of the test module.
- **`src/features/symbols.rs`**: 07 edits `kind_for` and `kind_of`
  (~:13-29); 03 edits the `prefixes` symbol (~:36-49) and
  `folding_ranges` (~:336-352); 11, after 07, edits the subject symbols
  and `quad_symbols` (~:90-240).
- **`src/knowledge/read.rs`**: 09 edits `related_by_doc` (~:294-320) and
  `collect` (~:520-537); 06 edits `terms_in` (~:435-449) and adds one
  function after it.
- **`src/features/completion.rs`**: 06 extracts the body of
  `namespace_terms_where` (~:366-412); 07 edits `guess_kind` (~:886-899).
- **`src/features/completion/ofn.rs`**: 06 edits the module doc, the
  prefix map at ~:63 and `terms` (~:115-158); 07 edits `kinds`
  (~:264-290).
- **`src/sparql/features/diagnostics.rs`**: 02 first (the `runs` loop,
  ~:95-115), then 15 (the `uses` closure, ~:72-90).
- **`test/display.test.mjs`**: 03 (folds), 11 (outline), 12 (inlay), 13
  (hover). Each adds its test after the existing test of the same request;
  the four requests have separate sections in the file.

Shared with other PRs of wave C (each PR on its own branch; the hunks do
not overlap):

- **`src/features/completion.rs`** (PR 06): this PR edits
  `namespace_terms_where` (~:366-412, an extraction) and `guess_kind`
  (~:886-899). PR 06 edits `complete_in` (~:150-252), `finish`
  (~:642-682), `apply_ranking` (~:829-841) and `slot_at` (~:901-943, the
  function after `guess_kind`: PR 06's hunk starts at the doc comment of
  `slot_at`, this PR's ends at the closing brace of `guess_kind`).
- **`src/features/completion/ofn.rs`** (PR 06): this PR edits ~:16-19,
  ~:63, ~:115-158 and ~:264-290; PR 06 edits ~:97-102 and ~:222-232.
- **`src/sparql/features/actions.rs`** (PR 08): this PR edits the lazy
  test (~:196-210) and `shortenable` (~:296-316); PR 08 edits the
  quick-fix half (~:29-160).
- **`src/sparql/features/rename.rs`** (PR 09): this PR edits
  `sparql_term_edits` (~:299-322); PR 09 edits `prepare_rename` (~:21-34)
  and `rename_prefix` (~:163-232).
- **`src/features/diagnostics.rs`** (PR 08): this PR edits one call
  (~:652); PR 08 edits ~:116-131, ~:181-187 and ~:806-836.
- **`src/features/refactor.rs`** (PR 08): this PR edits `leading_block`
  (~:573-616); PR 08 edits `resolve`, `extract_edits`, `organise` and adds
  a helper beside `apply` (~:627, 11 lines below this PR's hunk: the
  helper goes after `apply`, not before it).
- **`src/features/prefixes.rs`** (PR 09): PR 09 edits `recovered_names`
  (~:269-296) only; this PR's hunks are listed above.
- **`src/jsonld/to_rdf.rs`** (PR 09): this PR edits `sort_statements` and
  the graph ranges (~:102-128, ~:323-343); PR 09 edits the `TypeUse`
  references in `node` (~:269-284).
- **`CHANGELOG.md`**, **`README.md`**, **`ARCHITECTURE.md`**: each PR's
  close-out adds its own lines.

Not shared in wave C: `src/syntax/names.rs`, `src/knowledge/read.rs`,
`src/vocab.rs`, `data/vocab.tsv`, `src/features/{symbols,hierarchy,inlay,semantic,curation,skos_structure,hover,shacl_lint}.rs`,
`src/extensions/{graph,query}.rs`, `src/query/render.rs`,
`src/analysis.rs`, `src/syntax/parser.rs`. `src/features/navigation.rs`,
`src/features/quickfix.rs`, `src/batch.rs` and `test/cli.test.mjs` are not
edited by this PR.

## Ticket waves

1. **A:** 01, 03, 04, 05, 06, 07, 08 (seven slices).
2. **B:** 02, 09, 10, 11, 12, 13, 14 (seven slices; 02 after 01, 11 after
   07; the others wait only for a free slice).
3. **C:** 15 (after 02), 16 (after 05, 07, 08, 11).
4. **D:** 17, after the full validation.

## Seams this PR builds on

- PR #216 (merged): `Knowledge::in_class_hierarchy`; 07 keeps its uses.
- PR #227 (merged): the organise-prefixes block rewrite; 03 changes only
  how the leading block is found.
- PR 03 (wave B): `analysis::LineStarts`. The scaling tests of this PR
  convert positions through it and need no edit there. If PR 03 landed a
  doubling helper for `timing_` tests, the tickets use it.
- PR 01 (wave A): the document key (`workspace::uri::normalize_uri`,
  still a `String`) and one active source per file in `Knowledge`; the
  index is keyed as PR 01 leaves it, and 06 changes only the namespace
  and term containers.

## Departures

- **01:** `Shortener::split` does not cut the IRI at its last `#`, `/` or
  `:` plus a list of other endings. It tries each distinct namespace length
  that leaves a local name, longest first, in a map from namespace to name.
  The choice is the same as `shorten`'s, with less code. With eight
  namespaces or fewer, it tries them in order, as before: that is faster for
  so few. `Shortener` is generic over owned or borrowed names, so that a
  `Scope` can keep one.
- **02:** a `Scope` makes its owned index at the second `Scope::shorten`,
  not at the first (`f2de8700`). A JSON-LD sweep makes a new scope at each
  use, and the index of such a scope was made for one write. A pass with
  many uses after the declarations still makes the index once.
- **03:** Organise prefixes takes the first run of directives only when the
  run leads the document and has no `@base` or `VERSION` between its
  declarations. A `@base` before the first declaration, also with a comment
  between the keyword and its IRI, keeps it offered.
- **04:** no binary search over the tokens. A Turtle or TriG declaration
  starts with its keyword, and only `@prefix` starts with `@`, so the
  keyword is read from the declaration's first byte. A batch analysis keeps
  no tokens, and it is not made to lex.
- **05:** the protocol test is in `test/query-request.test.mjs`, as the
  ticket says, but it reads the names through the hover of the same query.
  The `turtle/query` answer is SPARQL results JSON, with full IRIs only.
- **06:** `B1/S5/S5b-5` (decision D7c, the project's prefixes in `.ofn`
  completion) moved to PR 06. In the server, the `Analysis::external` of a
  `.ofn` document is always empty: `Workspace::external_prefixes_as` gives
  prefixes to Turtle and TriG only. The fix needs the project's prefixes
  passed from `Session::completion` through `complete_in` to
  `ofn::complete`, which is PR 06's completion seam. The code and its tests
  (`completion/ofn.rs` and `test/project.test.mjs`) went to PR 06 with
  that seam: commit `07/06: OWL Functional completion offers the project's
  prefixes (S5b-5)`. The finding stays in row 06 above, so that the
  coverage scripts still find it in one ticket.
  A3-13 also differs from the ticket: a term goes to every namespace asked
  that holds it, not only to the longest, so the lists stay as they were.
  The colon-ended namespaces that hold terms have an index of their own
  (`Knowledge::colon_namespaces`, kept in `src/knowledge.rs` and
  `src/knowledge/update.rs`, which are not in the ticket's file list), so
  `terms_in` of a namespace that ends in `#`, `/` or `:` stays a lookup
  (`d7317893`).
- **07:** the one table of meta-classes is wider than the four suffix tests
  were: the OWL property characteristics, `owl:Restriction`,
  `owl:DeprecatedClass` and `rdfs:ContainerMembershipProperty` count, so
  `Knowledge::term_kind` gives a kind to more terms. `guess_kind` keeps
  `sh:NodeShape` as a class, as before.
- **08:** the spec's budget "no source URL, version or hash changes" does
  not hold. The frozen extracts of `csvw`, `dcterms`, `dtype`, `hydra`,
  `ical`, `rdf` and `time` give kind `D` to the terms their publishers'
  files type `rdfs:Datatype` (read on 16 December 2026), so the sha256 of
  those seven rows of `data/vocab-sources.tsv` changes. URLs and versions
  stay. `data/vocab.tsv` changes in the kind column of 41 rows only. Two
  behaviour changes follow: `sh:datatype rdf:PlainLiteral` is accepted, and
  a `schema:` type such as `schema:Date` is flagged, because the schema.org
  list has no `D` rows.
- **09:** `push_once` tests membership by a scan while the list has fewer
  than 16 items, and by the set after that. This keeps short lists, the
  usual case on the hot `Knowledge::types` path, free of allocation.
- **11:** the budget "under 100 KB of JSON for the audit's 24 KB file"
  cannot hold: the file has about 1,000 symbols, and a symbol with its two
  ranges takes about 250 bytes. The answer is now 247,561 bytes, against
  11,204,561 on `main` (the shipped binaries of the close-out). The test holds the answer under 300 bytes per symbol and
  linear in the statements. The kind and detail are kept once per subject
  only for a subject with more than three types, so a subject with one
  statement costs what it did.
- **12:** the expectations of the existing test
  `jsonld_hints_follow_an_escaped_prefix` moved after the closing quote.
- **14:** `syntax::Role::Quoted` holds a `syntax::Part`. `Part` is `pub`
  because `Role` is, and it is not in the "Public interface" list of
  `src/lib.rs`, because no consumer names it.
- **15:** the `skos-label-overlap` message names a blank-node concept "A
  blank node".
- **16:** the kind table found one more bug (`d9c19a67`): an untyped term
  that a `SubClassOf` axiom names was offered in every slot of OWL
  Functional and OWL/XML completion. `ofn::kinds` now asks
  `Knowledge::term_kind` for a term with no type.
- **Source size:** the PR adds 863 product lines and removes 371 (net
  +492; tests +1,418). The largest additions are the shortener index (01),
  the query sweep (02), the directive runs (03) and `terms_by_namespace`
  (06). The removed code is named in each commit body.

## Follow-ups

- From the re-review of the review fixes (not regressions, left as they are):
  a JSON-LD value object that expansion drops (`"@value": null`) has no
  datatype reference, so its `@type` is still coloured as a class; and the
  inlay-hint look-back stops at the first reference with no hint, so with
  an `@container: "@type"` map key a range that starts right after the
  key's closing quote can miss the key's hint.

- Ticket 16 saw a closed document's empty diagnostics publish answer the
  next open of the same URI in a test. The test uses one file for each lint
  case; the order of the two publishes is not checked here.
- `quickfix::Fixer::flagged` moving to `features::prefixes` (out of scope
  in the spec, it closes no finding).

## Validation (17 December 2026)

The checks ran on `f6779503` (PR 07 with `origin/main` 7d408706 merged in;
the close-out changes documents only), one at a time, each test run under
`timeout 120`. The test builds were release builds without LTO, as in CI's
test jobs. Other agents' builds kept the load average between 20 and 60 on
12 cores for the whole run.

| Check | Result |
|---|---|
| `cargo fmt --check`, Clippy on all targets with warnings denied | Passed |
| Library unit tests (`--skip timing_`) | 1,824 passed |
| `timing_` tests, one thread | 83 passed, in 30 s |
| Public interface (`--doc`) | 1 passed |
| The 24 files of `tests/`, one at a time | 159 passed, 1 failed: `vocabulary` `three_corpus_files_get_only_the_listed_unknown_terms` (see below). The longest run took 104 s with its build |
| `test/*.test.mjs` but `latency`, one file at a time (70 files, `term-kind` among them) | 1,021 passed, 1 pending (`invalid-literal:xml-literal`, still failing), 3 skipped (a Windows-only test, the private fixtures, and the release tag check without `RELEASE_TAG`) |
| `npm run test:latency` | 13 passed |
| `node web/build.mjs`, then `web/test/engine.test.mjs` | Passed: engine 3.7 MB gzipped (budget 3.9 MB); 46 passed |
| VS Code: `npm run build` and the 18 Node test files | 194 passed |
| `tools/check-vocab.sh` | Passed: the 25 sources were in the cache with their hashes; `data/vocab.tsv` is what they give |
| `python3 -I docs/audits/2026-12-15/coverage.py`, and the wave C coverage script (`coverage.py 07`) | Both passed: 33 bugs (2 high, 18 medium, 13 low) and 1 duplicate, each in one ticket. Each ID but `B1/S5/S5b-5` (moved to PR 06) is under Unreleased in `CHANGELOG.md` once |

`three_corpus_files_get_only_the_listed_unknown_terms` fails the same way
on `origin/main` (built from `git archive`, with the same corpus): the
local copy of `brick.ttl` is newer than the test's list (`rdf:Class` 4
times, `unit:CentiM_H20_4DEG_C` 12 times, `unit:Kilo-FT3` twice). PR 07
does not cause it. No `timing_` test failed, so no rerun was needed.

### Benchmark against `main`

`origin/main` (7d408706) and this branch were built with the shipped
profile (`cargo build --release --locked`, fat LTO), each in its own target
folder; a copy of the `main` binary was the A/A control. `node
bench/perf.mjs --only
typed-completion,near-miss,requests-100k,undeclared-prefix,editing,document-symbol-rss,big-file-peak,big-functional`
ran 10 rounds, with the order of `main`, branch and control rotated each
round. Each cell is the minimum and the median over the 10 runs of the
row's p50 (ms), or of its memory figure. Load average 33 to 58.

| Row | main min / median | branch min / median | control min / median | Verdict |
|---|---|---|---|---|
| initialize (200 files x 200 subjects in workspace) | 4.7 / 12.2 | 3.1 / 7.95 | 5 / 13.05 | same |
| initial index merged (workspace/symbol answered) | 58.5 / 86.8 | 45.8 / 91.4 | 49.6 / 94.45 | same |
| didOpen -> diagnostics (30005 lines) | 10.7 / 14 | 12.3 / 15.35 | 12.9 / 15.9 | same |
| keystroke -> diagnostics | 5.1 / 5.2 | 5 / 5.3 | 5 / 5.3 | same |
| server RSS after indexing + open + edits (MB) | 160 / 164.5 | 158 / 166.5 | 160 / 166 | same |
| completion after 'foaf:' | 0.6 / 1 | 0.5 / 0.75 | 0.6 / 0.8 | same |
| completion at empty position | 0.2 / 0.45 | 0.2 / 0.55 | 0.2 / 0.5 | same |
| completion of a predicate, ranked by type | 1.1 / 1.65 | 1.1 / 1.7 | 1.1 / 1.6 | same |
| completion of an object, ranked by range | 1.3 / 1.8 | 1.3 / 1.75 | 1.7 / 1.95 | same |
| definition of ex:p0 | 0.1 / 0.4 | 0.1 / 0.5 | 0.1 / 0.45 | same |
| documentSymbol | 15.8 / 16.25 | 14.7 / 15.4 | 15.9 / 16.15 | faster |
| semanticTokens/full (30005 lines) | 10.8 / 11 | 10.8 / 11.3 | 10.5 / 10.9 | same, within the difference between two builds (see below) |
| inlayHint (100-line range, labels: all) | 0.3 / 0.55 | 0.4 / 0.65 | 0.4 / 0.6 | same |
| format (30005 lines) | 11.3 / 12.4 | 11.5 / 12.55 | 12 / 12.25 | same |
| run query (join over the workspace) | 37.6 / 39.5 | 35.1 / 39.05 | 36.4 / 38.5 | same |
| server RSS at the end (MB) | 187 / 206.5 | 186 / 210.5 | 181 / 192 | same |
| near-miss: server RSS after indexing a 7000-term namespace (MB) | 25 / 25 | 25 / 25 | 25 / 25 | same |
| near-miss: didOpen -> diagnostics (1000 IRIs vs 7000 terms) | 36.2 / 55.2 | 24.1 / 51 | 30 / 47.75 | same |
| near-miss: keystroke -> diagnostics | 5.4 / 5.7 | 4 / 5.75 | 4.6 / 5.75 | same |
| OWL Functional: didOpen -> diagnostics (3182 classes, 1.2 MB) | 27.9 / 30.9 | 28.8 / 34.65 | 29.3 / 32.9 | same |
| OWL Functional: keystroke -> diagnostics (3182 classes, 1.2 MB) | 29.9 / 45.3 | 20.7 / 36.75 | 29.6 / 40.7 | same |
| OWL Functional: server RSS after the edits (MB) | 104 / 117.5 | 112 / 119.5 | 112 / 120 | same |
| big file: peak memory of format --check (2492901 bytes) (B per input byte) | 54.4 / 54.4 | 54.4 / 54.4 | 54.4 / 54.4 | same |
| big file: peak memory of check --no-shacl (2492901 bytes) (B per input byte) | 41.7 / 41.7 | 41.6 / 41.7 | 41.7 / 41.7 | same |
| typed completion: initial index of 40000 described subjects | 45.4 / 88.8 | 26.9 / 62.75 | 36 / 74.65 | same |
| typed completion: object of ex:partOf (range ex:Widget) | 1.4 / 1.65 | 1.1 / 1.7 | 1.2 / 1.65 | same |
| typed completion: predicate of an ex:Widget | 0.7 / 1 | 0.5 / 1 | 0.7 / 0.9 | same |
| typed completion: a word as object of ex:partOf, 40 more prefixes | 14.3 / 30.5 | 6.7 / 9.45 | 12.1 / 22.65 | faster (about 3 times) |
| typed completion: JSON-LD key ex: over the ex: namespace | 18.8 / 48.95 | 12.6 / 43.8 | 15.4 / 43.25 | same |
| typed completion: JSON-LD key word w under @vocab | 32.9 / 100.15 | 25.6 / 59.5 | 36.6 / 79.15 | same |
| typed completion: SPARQL word as object of ex:partOf | 6.9 / 7.3 | 4.7 / 7.3 | 6.8 / 7.35 | same |
| typed completion: server RSS (MB) | 105 / 170 | 153 / 172 | 121 / 174 | same |
| documentSymbol (100000 triples) | 62.2 / 150.55 | 56.9 / 122.3 | 76.9 / 90.95 | same |
| documentSymbol on a 100k-triple file: RSS before the first request (MB) | 135 / 138.5 | 133 / 137.5 | 134 / 136.5 | same |
| documentSymbol on a 100k-triple file: RSS after 20 requests (MB) | 85 / 139.5 | 93 / 139 | 136 / 139 | same |
| semanticTokens/range of 60 lines (100000 triples) | 0.2 / 0.3 | 0.1 / 0.4 | 0.2 / 0.45 | same |
| completion of a predicate outside any string (100000 triples) | 0.4 / 0.75 | 0.3 / 1.2 | 1 / 1.3 | same |
| hover on a predicate outside any string (100000 triples) | 0.1 / 0.4 | 0.1 / 0.5 | 0.1 / 0.5 | same |
| completion inside an sh:select query (100000 triples) | 2.9 / 4.7 | 2.1 / 4.85 | 4.3 / 4.65 | same |
| undeclared prefixes: didOpen -> diagnostics (20000 lines) | 147.5 / 378.65 | 153.1 / 285.8 | 208.9 / 238.05 | same |
| undeclared prefixes: keystroke -> diagnostics (20000 lines) | 141.2 / 322.15 | 167.2 / 290.6 | 187.1 / 243.45 | same |
| undeclared prefixes: server RSS at the end (MB) | 360 / 376 | 375 / 451 | 355 / 410.5 | same |
| check: 20000-line undeclared-prefix file | 83.8 / 93.05 | 78.7 / 90.9 | 80.9 / 91.05 | same |

Verdicts: "same" means the gap between branch and `main` is no larger than
the gap between the control and `main`, or a rank test over the runs does
not tell them apart. Two rows are faster: the typed completion with 40 more
prefixes (`B2/T2/T2-14`) and `documentSymbol`. `big-file-peak` stays under
the budget of 64 bytes per input byte (54.4 and 41.7). In
`document-symbol-rss` the memory after 20 requests is 1.01 times the memory
before, on both binaries (budget 1.3).

Rows rerun alone, because they looked slower in the 10 rounds:

- `undeclared-prefix` (12 and 15 more rounds, 37 runs of each binary in
  all): the server's memory at the end has medians of 409 MB (`main`), 441
  MB (branch) and 410 MB (control), with runs of each from 277 to 553 MB in
  steps of about 32 MB. A rank test gives z = 0.72 between branch and
  `main` and 0.38 between control and `main`: no difference. Open and
  keystroke times are the same.
- `big-functional` (12 and 15 more rounds, 37 runs): the open of the
  Functional file has medians of 33.0, 34.1 and 33.8 ms in the last 15
  rounds (`main`, branch, control): the same.
- `editing` (15 more rounds): every row the same but
  `semanticTokens/full`, whose median is 11.6 ms on the branch, 11.2 on
  `main` and 11.2 on the control.

`semanticTokens/full` on the 30,005-line file was then measured alone:
one server per binary in the bench's workspace, 100 requests each, 6 to 9
rounds, the binaries in rotation. The branch's median was 0.01 to 0.35 ms
above `main`'s in four runs (0 to 3 %); the control's was 0.08 ms below to
0.03 ms above. The two changes of this PR in that path are
`semantic::meta_type`, which now takes an `Iri` and reads its text up to
five times (ticket 07), and the test for the object of a quoted `rdf:type`
on each reference (ticket 14). Two experimental builds, one with
`meta_type` reading the text once and one also without the quoted test,
did not close the gap in a consistent way: the second does less work than
the branch, and was 0.2 ms slower than it in one run. So a different build
alone moves this row by about the size of the gap, which the A/A control
(a copy of one build) cannot show. The server's CPU time per request,
which the load changes less than the wall-clock time (lane 07b's A/B
script, 25,000 subjects, 60 requests a round, 6 rounds), was 32.7 ms on
`main`, 33.0 ms on the branch, 32.0 ms on the control and 32.5 ms on the
second experiment, each with a spread of about 2 ms. The row is the same,
within the difference between two builds; the final benchmark on the
integration branch of all PRs measures it again.

`keystroke -> diagnostics`, the gated row, measured the same way (55
keystrokes a round, 6 to 9 rounds): medians of 5.22, 5.24 and 5.13 ms
(`main`, branch, control) in one run and 5.21, 5.24 and 5.16 ms in the
next: the same.

`check --format json` on one `@prefix` line and N uses of an undeclared
`foaf:` (`A1/S1/S1-5`), shipped binaries, 3 runs each: N = 20,000 takes
2.0 s on `main` and 0.45 s on the branch; N = 40,000 takes 5.6 to 7.5 s on
`main` and the control, and 0.9 to 1.2 s on the branch. The answer for the
audit's outline input (one subject, 1,000 types, 24 KB) is 247,561 bytes of
JSON, against 11,204,561 on `main`.

After the runs, no `turtle-lsp` or `node` process of them was left, and no
folder of them in the system temp folder (the `turtle-imports-*` folders
there come from other worktrees' tests). The shipped builds and the two
experimental builds stay in `target/hand/` of the worktree (about 2.8 GB).

## Coverage

33 distinct bugs (0 critical, 2 high, 18 medium, 13 low) and 1 merged
duplicate (`A1/A4/A4-15`, beside its primary `A1/S8/S8-6`), each in
exactly one ticket. Checked by a script over `all-bugs.tsv`: it reads the
Findings column of the table above, compares it with the F7 and F8 ids of
ROOT-CAUSE-PLAN.md section 2, asserts the severity split from the TSV,
that no id is in two tickets, that the duplicate sits with its primary,
and that each id is named in its ticket file
(`python3 -I SP/waveC/coverage.py 07 <tree>`; SP is the planning
scratchpad, the script goes with the PR description).

The whole plan (all 12 PRs, each open bug in exactly one ticket) is checked by
`python3 -I docs/audits/2026-12-15/coverage.py`; its last output, the PR waves
and the files shared between PRs are in [the map](../audit-fix/README.md).
