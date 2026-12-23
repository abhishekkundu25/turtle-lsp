# Tickets: less repeated work

Spec: [docs/specs/less-repeated-work.md](../../specs/less-repeated-work.md).
Integration branch: `perf/less-repeated-work`. There are no lock files: no two
tickets edit the same file.

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [serde_json writes the answers](01-json-writer.md) | B15-1 | ready | — | `src/server/wire.rs`, `src/server/tests.rs` |
| 02 | [The index keeps each fact once](02-index-facts.md) | B13-1, B13-2 | ready | — | `src/knowledge.rs`, `src/knowledge/{counts,facts,update,read,mirror,tests}.rs` |
| 03 | [OWL documents are mapped in one pass](03-owl-one-pass.md) | B06-1, B06-5 | ready | — | `src/ofn/`, `src/owx/`, `src/syntax/names.rs` |
| 04 | [An embedded query is proved once](04-embedded-proof.md) | B03-1 | ready | — | `src/features/embedded.rs`, `test/shacl-sparql-editor.test.mjs` |
| 05 | [The browser clients keep no second text](05-browser-text.md) | B16-2, B16-3 | ready | — | `web/app/{editor,editor-lsp}.js`, `web/test/`, `editors/vscode/src/web/`, `editors/vscode/test/` |
| 06 | [Catalogs are scanned when an import needs one](06-lazy-catalog.md) | B14-1, step 1 | ready | — | `src/imports/{worker,catalog}.rs`, `bench/perf.mjs` |
| 07 | [Close-out](07-close-out.md) | — | ready | 01-06 | `CHANGELOG.md`, `ARCHITECTURE.md`, the spec, this README |

## Waves

1. **01-06** together.
2. **07**: the full validation and the benchmark against `main`, on a machine
   that builds nothing else.

Each ticket lands as its own commit, so each gain can be attributed.

## Departures

None yet.
