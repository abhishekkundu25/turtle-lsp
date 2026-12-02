# Tickets: audit essentials (phase 1)

Spec: [docs/specs/audit-essentials.md](../../specs/audit-essentials.md).
Findings: [ESSENTIAL-FIXES.md](../../audits/2026-12-02/ESSENTIAL-FIXES.md).
Lock files in **bold**. Integration branch: `fix/audit-essentials`.

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [A deep JSON-LD context fails, not the process](01-jsonld-depth.md) | A5-1 | done (524f54b8) | — | **`src/jsonld/context.rs`** (`Processor` depth), `src/jsonld/context/tests.rs` |
| 02 | [Repeat marking; triple terms in queries](02-rdf-graph.md) | A6-5, A6-1 | done (2376ca7c) | — | `src/rdf/graph.rs`, `src/rdf/dataset.rs`, **`src/analysis.rs`** (`once_each`), **`src/query/tests.rs`** |
| 03 | [Query engine budgets](03-query-budgets.md) | A6-3, A6-9, A6-7, A6-4 (half) | done (d5f100e4) | — | `vendor/spareval/*`, `src/sparql/spargebra_input.rs`, `src/query/mod.rs`, **`src/query/tests.rs`** |
| 04 | [SHACL meter](04-shacl-meter.md) | A7-1, A7-3, A7-10, A7-11 | done (f4eade8a) | — | **`src/shacl/validate.rs`**, `src/shacl/validate/meter.rs`, `src/shacl/validate/tests.rs`, `src/shacl/model.rs`, `src/shacl/sparql.rs`, **`src/features/shacl_validate.rs`** (`Placer`), `src/features/shacl_lint.rs` (test) |
| 05 | [A run that could not do its job fails](05-cli-exit.md) | A9-3, A9-1, A9-9, A9-14, A7-4 | done (ef928a1b) | — | **`src/workspace/disk.rs`** (scan), `src/cli/*`, `src/batch.rs`, `src/main.rs`, **`src/features/shacl_validate.rs`** (dedup), `test/cli.test.mjs`, **`src/workspace/tests.rs`** |
| 06 | [RDF/XML reports what it refuses](06-rdfxml-readers.md) | A4-5, A4-6, A4-7, A4-8, A4-12 | done (5ff42b93) | — | **`src/rdfxml/grammar.rs`**, `src/rdfxml/xml.rs`, `src/rdfxml/grammar/tests.rs` |
| 07 | [Line-based IRIs as written; bad escapes reported](07-turtle-readers.md) | A1-1, A1-5 | done (164ba703) | — | **`src/syntax/parser.rs`** (`resolve_iri`, pname), **`src/syntax/parser/tests.rs`**, **`src/analysis.rs`** (a test) |
| 08 | [One Turtle string encoder](08-turtle-strings.md) | A2-3, A2-5 | done (bf50cee9) | — | `src/syntax/strings.rs` (new), `src/syntax/mod.rs`, **`src/syntax/parser.rs`** (`string_value`), **`src/syntax/parser/tests.rs`**, `src/features/embedded.rs`, **`src/features/completion/ranking.rs`**, `src/query/render.rs`, **`src/features/completion.rs`** (tests) |
| 09 | [One JSON encoder; JSON-LD writes read back](09-json-writes.md) | A2-4, A5-2, A5-3, A5-5, A5-13 | done (171a84ab) | — | `src/jsonld/json.rs`, **`src/jsonld/rename.rs`**, `src/jsonld/source.rs`, **`src/features/completion/jsonld.rs`** (key label) |
| 10 | [One prefix scope](10-prefix-scope.md) | A1-3/A3-1, A3-9, A3-10, A3-7 | done (b61c859a, 8e8c5dcc) | — | `src/features/prefixes.rs`, **`src/features/navigation.rs`**, `src/features/navigation/jsonld.rs`, `src/features/hover.rs`, **`src/features/refactor.rs`**, **`src/features/diagnostics.rs`** (~:655-691), `src/sparql/features/{navigation,completion,display,diagnostics}.rs`, **`src/jsonld/context.rs`** (`prefix_terms`) |
| 11 | [A quick fix edits only the text it described](11-quickfix-current.md) | A3-3, A3-5 | done (607e31fa) | — | **`src/analysis.rs`** (exact position), `src/features/quickfix.rs`, `src/sparql/features/actions.rs`, **`src/features/diagnostics.rs`** (~:118-125), `src/features/lint.rs`, `src/features/curation.rs`, **`src/features/refactor.rs`** (~:138) |
| 12 | [Opening or closing a changed buffer is a data change](12-open-close-data.md) | A8-2 | done (e6322ef7) | — | `src/workspace.rs`, **`src/server.rs`**, `src/server/tests.rs` |
| 13 | [A workspace-diagnostics pass keeps its sweep](13-wsdiag-sweep.md) | A8-11, A8-5 | done (24385e81) | — | `src/server/workspace_diagnostics.rs`, **`src/workspace/disk.rs`** (reindex, effects), `src/server/review_tests.rs`, **`src/workspace/tests.rs`** |
| 14 | [VS Code for the Web refuses an edit for an older text](14-vscode-web-versions.md) | A10-4 | done (028680e8) | — | **`editors/vscode/src/web/layers.ts`**, `editors/vscode/src/web/handler.ts`, `editors/vscode/test/web-layers.test.mjs` |
| 15 | [Browser Editor: one owner for ownership and saves](15-browser-save.md) | A10-1, A10-2, A10-3, A10-5, A10-6 | done (909ae989) | — | **`web/app/editor.js`**, `web/app/{workspace-store,store,search,diff}.js`, `web/test/editor*.test.mjs` |
| 16 | [SHACL has three verdicts](16-shacl-verdict.md) | A7-5, A7-8 | done (cbef36f8) | 04 | **`src/shacl/validate.rs`**, `src/shacl/validate/tests.rs`, `src/shacl/sparql.rs` |
| 17 | [A dataset validates the shared nodes it reaches](17-shacl-dataset-focus.md) | A7-2 | done (cbef36f8) | 16, 05 | **`src/shacl/validate.rs`**, `src/shacl/validate/tests.rs`, **`src/features/shacl_validate.rs`** |
| 18 | [JSON-LD compact-use ranges in source bytes](18-jsonld-ranges.md) | A3-4 | done (35c3be11) | 09 | `src/jsonld/expand.rs`, `src/jsonld/mod.rs`, **`src/jsonld/rename.rs`** (one call), `src/features/inlay.rs`, `src/features/navigation/jsonld.rs` (test) |
| 19 | [Renaming a shared prefix renames every use it governs](19-shared-prefix-rename.md) | A3-2, A6-12 | done (6c2660c8) | 10 | **`src/features/navigation.rs`**, **`src/ide/navigation.rs`**, `src/sparql/features/{rename,mod}.rs`, `test/prefix-rename.test.mjs` |
| 20 | [Completion writes the namespace the term uses](20-completion-namespace.md) | A2-1, A2-2 | done (17955589) | 09, 10, 11 | `src/vocab.rs`, **`src/features/completion.rs`**, `src/features/completion/rdfxml.rs`, **`src/features/completion/jsonld.rs`**, **`src/features/diagnostics.rs`** (~:118) |
| 21 | [Close-out, phase 1](21-close-out.md) | — | done (this close-out) | 01-20 | `CHANGELOG.md`, `ARCHITECTURE.md`, `README.md`, the spec, this README |

## How the lock files stay apart

- **`src/analysis.rs`**: 02 edits `once_each` (~:143); 07 adds one test near
  ~:1187; 11 adds the exact position conversion beside `offset_in`
  (~:812-841). Separate hunks.
- **`src/syntax/parser.rs`** and its tests: 07 edits `resolve_iri` and the
  pname expansion (~:1826-1882); 08 moves `string_value` (~:1956) and its
  caller (~:1446). Separate hunks; new tests at separate places.
- **`src/query/tests.rs`**: 02 adds tests beside the triple-term tests
  (~:1767); 03 beside the budget tests (~:813, ~:887).
- **`src/features/shacl_validate.rs`**: 04 edits `Placer` and its loop
  (~:496-508, ~:679-713); 05 edits the dedup (~:293-316); 17 (after both)
  edits the dataset focus and placement.
- **`src/shacl/validate.rs`**: 04, then 16, then 17, one at a time.
- **`src/workspace/disk.rs`** and **`src/workspace/tests.rs`**: 05 edits the
  scan (~:515-586); 13 edits reindex and effects (~:276-386, ~:470-480).
  New tests at separate places.
- **`src/features/diagnostics.rs`**: 10 moves ~:655-691; 11 edits
  ~:118-125; 20 (after both) edits ~:118-119.
- **`src/features/refactor.rs`**: 10 edits ~:199-205 and ~:449-466; 11 edits
  ~:138.
- **`src/features/navigation.rs`**: 10, then 19.
- **`src/jsonld/context.rs`**: 01 edits `Processor`'s `define`; 10 adds
  `prefix_terms` to `ActiveContext`.
- **`src/jsonld/rename.rs`**: 09, then 18 (one call).
- **`src/features/completion/jsonld.rs`**: 09 (key label after `items()`),
  then 20.
- **`src/features/completion.rs`**: 08 adds tests only; 20 edits the
  imports; phase 2 edits the candidate selection.
- **`src/rdfxml/grammar.rs`**: 06 now; phase 2's A4-2 (`name_iri`,
  `name_ref`) after it.

## Waves

The machine has 12 cores; each wave runs at most 8 slices.

1. **A:** 04, 05, 08, 09, 10, 11, 13, 15 (the seams and the largest).
2. **B:** 01, 02, 03, 06, 07, 12, 14, and phase 2's 01 (benchmarks, `bench/` only).
3. **C:** 16 and 17 (one slice, in order), 18, 19, 20.
4. **D:** 21 after the full validation.

## Departures

- **Wave A ran 8 slices, wave B 8 (with phase 2's benchmark ticket), wave C
  4**; 16 and 17 ran as one slice and landed as one commit.
- **10:** no `Binding::Query` (a SPARQL reference already has its
  `PrefixSource`); `PrefixFile` holds its declaration; `Scope::taken` came
  with its first caller in 20. A `scope_at` shim kept while 11 was live was
  removed after both landed (8e8c5dcc).
- **11:** `vocabulary_terms` gained a `text` parameter so the Replace fix
  can carry `was`; Replace diagnostics now carry `data.was` (the Node tests
  that compare `data` were updated).
- **04:** the lint reports no finding for an invalid path (the ticket
  allowed a test only); validation reports it. SHACL-SPARQL keeps at most
  10,000,000 tuples per query (`sparql::MAX_KEPT`, the query default).
- **05:** `web/engine/src/api.rs` changed one pattern to keep the browser
  engine building.
- **01:** the test runs on a 512 KiB stack: 256 levels need about 330 KiB.
- **03:** the watch check runs after the complexity check, not at the very
  start of `query::run`, so a pre-set cancel still gives `TooComplex`.
- **13:** a deleted folder of queries also stops the running pass; two
  `Effects` expectations in `src/workspace/tests.rs` changed.
- **12:** the reasoning typing timer is cleared too, as on save; a document
  with no disk copy (untitled, outside the roots) is validated on each open
  and close.
- **15:** Search Replace, Compare with Saved and Preview Apply change only
  the editor text, so they go through the ownership check, not the disk
  writer; a conflicting write marks every file of that write as conflicted.
- **18:** a colon written as an escape keeps a compact use (so a prefix
  rename still refuses it) while its display form is a full IRI.
- **19:** `prefixes::uses_of` added beside `used_names` (shared token scan).
- **20:** `Scope::taken` is checked in JSON-LD completion, which covers all
  three entry paths; the `undescribed-term` suggestion in `lint.rs` (same
  bug, found in review) uses the scope at the use.

## Follow-ups

- The Rust server sends unversioned `changes` for multi-file edits other than
  the RDF/XML rename; versioned `documentChanges` would protect other open
  files (M).
- `web/app/editor-lsp.js` applies workspace edits with `versionId:
  undefined`.
- Exit 2 for a bad `turtle-lsp.json` and for skipped SHACL: the maintainer
  decides.
- Lint finding for a cyclic or too-large `sh:path` (04).
- Results of a dataset shape validated without the focus filter can land on
  a shared node the dataset does not mention; they stay in the shared file
  (16-17).
- Query engine loops that still do not count toward `maxBufferedRows` or
  tick: property-path sets, CONSTRUCT and DESCRIBE dedup sets, a join's probe
  buffer (A6-8), ORDER BY (A6-10); listed in `vendor/spareval/PATCH.md` (03).
- Reasoner triples with a triple term holding a blank node get a different id
  than the document's term (02).
- `quickfix::Fixer::flagged` copies the unused-prefix rule; it lexes once for
  all fixes, so moving it to `prefixes::used_names` needs a shared token
  cache (11).
- The JSON-LD IRI rename loses its preferred prefix for an escaped prefix;
  `features::lint::jsonld_prefixes` records the written spelling (18).
- RDF/XML suggestions still use the whole-document namespace map (20).
- The browser Editor's disk check is read-then-write; closing the page does
  not warn about text not kept in the browser (15).

## Phase 1 full validation (2 December 2026)

On `17955589`, with nothing else running, CI build profile (no fat LTO, as
CI's Tests job), each run under 120 s. All green:

| Suite | Result |
|---|---|
| fmt, clippy `-D warnings`, `tools/check-vendor.sh` | clean |
| lib unit tests | 1,558 passed (1,481 at `e45b2821` by the slices' counts) |
| `timing_` lib tests, one at a time | 62 passed |
| integration tests (`tests/*.rs`, 21 files, corpus present) | 132 passed; `owx_robot` passes as a skip without `OWX_ROBOT=1` |
| doc test (public interface) | passed |
| Node tests (66 files) and `test:latency` | 936 passed, 5 pending (`todo`), 2 skipped (private fixtures, release tag) |
| browser tests (`web/test`, 21 files, Chrome) | 277 passed |
| VS Code tests, Node and web | 155 passed; `test:web` passed |
