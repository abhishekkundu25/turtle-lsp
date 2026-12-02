# Tickets: audit performance (phase 2)

Spec: [docs/specs/audit-performance.md](../../specs/audit-performance.md).
Lock files in **bold**. Integration branch: `fix/audit-essentials`.

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [Benchmarks that show each P2 defect](01-bench.md) | all P2 | ready | — | `bench/perf.mjs`, `bench/web-track.mjs` |
| 02 | [RDF/XML interns each name once per parse](02-rdfxml-names.md) | A4-2 | ready | phase 1: 06 | **`src/rdfxml/grammar.rs`**, `src/rdfxml/grammar/tests.rs` |
| 03 | [TriG splices past statement 64](03-trig-splice.md) | A1-9, A1-10 | ready | — | `src/syntax/splice.rs`, **`src/analysis.rs`** (`LineStarts`), **`src/workspace/tests.rs`** |
| 04 | [Range requests seek](04-analysis-facts.md) | A3-13, A2-12, A2-5 | ready | — | **`src/analysis.rs`** (slots), `src/features/embedded.rs`, `src/features/semantic.rs`, **`src/features/completion.rs`** (~:131), `src/features/hover.rs`, `src/ide/edit.rs`, `src/features/shacl_lint/sparql.rs` |
| 05 | [Completion cuts before it builds](05-completion-cut.md) | A2-14, A2-15, A2-13 | ready | — | **`src/features/completion.rs`** (selection), **`src/features/completion/jsonld.rs`**, **`src/features/completion/ranking.rs`**, `src/syntax/names.rs`, `src/sparql/features/completion.rs` |
| 06 | [Lens resolves read a fresh-enough list](06-lens-refresh.md) | A8-14 | ready | phase 1: 19 | `src/workspace/sparql_files.rs`, **`src/ide/navigation.rs`**, `src/ide/display.rs` |
| 07 | [The browser tracks line starts per change](07-browser-lines.md) | A10-11, A10-10 | ready | phase 1: 14, 15 | `web/app/{text,lsp-host,editor-lsp,worker}.js`, **`editors/vscode/src/web/layers.ts`**, `web/test/{host,app-modules}.test.mjs` |
| 08 | [Close-out, phase 2: the numbers](08-close-out.md) | A6-5 measured | ready | 01-07 | `CHANGELOG.md`, the spec, this README |

## How the lock files stay apart

- **`src/analysis.rs`**: 03 edits `LineStarts` (~:871-901); 04 adds two slots
  (~:55, ~:83). Separate hunks.
- **`src/features/completion.rs`**: 04 edits the embedded call (~:131); 05
  edits the candidate selection (~:230-634).
- Each fix lands as its own commit, so each gain is attributable.

## Waves

1. **01** (runs in phase 1's wave B; `bench/` only).
2. **02-07** together, after phase 1's close-out.
3. **08**.

## Departures

## Numbers
