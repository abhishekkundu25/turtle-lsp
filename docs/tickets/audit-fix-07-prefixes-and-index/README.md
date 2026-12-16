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
| 06 | [The terms of a namespace are a range](06-terms-in.md) | `A1/A3/A3-10`, `A1/A3/A3-13`, `B1/S5/S5b-5` | in progress (A3-10, A3-13 done; S5b-5 waits on a seam: see the report) | — | **`src/knowledge/read.rs`** (~:435-449, one new function), **`src/features/completion.rs`** (~:366-412), **`src/features/completion/ofn.rs`** (~:16-19, ~:63, ~:115-158), `test/project.test.mjs` |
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
| 17 | [Close-out, PR 07](17-close-out.md) | — | todo | 01-16 | `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, the spec, this README |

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
