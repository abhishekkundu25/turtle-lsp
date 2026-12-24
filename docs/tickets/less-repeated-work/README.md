# Tickets: less repeated work

Spec: [docs/specs/less-repeated-work.md](../../specs/less-repeated-work.md).
Integration branch: `perf/less-repeated-work`. There are no lock files: no two
tickets edit the same file.

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [serde_json writes the answers](01-json-writer.md) | B15-1 | done (bcd1606d) | — | `src/server/wire.rs`, `src/server/tests.rs` |
| 02 | [The index keeps each fact once](02-index-facts.md) | B13-1, B13-2 | done (64b12f1f) | — | `src/knowledge.rs`, `src/knowledge/{counts,facts,update,read,mirror,tests}.rs` |
| 03 | [OWL documents are mapped in one pass](03-owl-one-pass.md) | B06-1, B06-5 | done (55a69b36) | — | `src/ofn/`, `src/owx/`, `src/syntax/names.rs` |
| 04 | [An embedded query is proved once](04-embedded-proof.md) | B03-1 | done (993cd027) | — | `src/features/embedded.rs`, `test/shacl-sparql-editor.test.mjs` |
| 05 | [The browser clients keep no second text](05-browser-text.md) | B16-2, B16-3 | done (e2c0e60d) | — | `web/app/{editor,editor-lsp}.js`, `web/test/`, `editors/vscode/src/web/`, `editors/vscode/test/` |
| 06 | [Catalogs are scanned when an import needs one](06-lazy-catalog.md) | B14-1, step 1 | done (bcb4ff98) | — | `src/imports/{worker,catalog}.rs`, `bench/perf.mjs` |
| 07 | [Close-out](07-close-out.md) | — | done (this close-out) | 01-06 | `CHANGELOG.md`, `ARCHITECTURE.md`, the spec, this README |

## Waves

1. **01-06** together.
2. **07**: the full validation and the benchmark against `main`, on a machine
   that builds nothing else.

Each ticket lands as its own commit, so each gain can be attributed.

## Departures

- **01:** `encode` is gone, not kept as one call: `server::json` was already
  the one door for answers.
- **02:** the audit named the wrong new subject. A nested node with only
  `skos:definition` was a subject before. The new case is an IRI with only
  `owl:deprecated` and no statement of its own. One false entry of the change
  set is gone: an IRI that lost `owl:deprecated true` and `false` in one edit
  was listed, though it was deprecated neither before nor after.
- **03:** the first form kept the guesses in a map of the defined IRIs. It
  held 0.1 to 0.4 MB more on the OBO files, so the spec's form (two sets and a
  list of guesses) replaced it.
- **04:** the ticket refused every deletion. A rename from `ex:prices` to
  `ex:price` is one, so a rename may delete, but not between two quote
  characters.
- **05:** also `web/app/index.html`: the page no longer preloads
  `lsp-host.js`, which only the worker reads.
- **06:** a pass that a newer one overtakes during the walk now loads one
  import before it stops.
- **Review:** no fault found. An empty completion list no longer proves the
  literal, and three comments were false.

## Numbers

Measured 24 December 2026 on darwin-arm64 against the build of `c8be5baf`,
shipped profile, in alternating runs. **The machine was not quiet** (load 7 to
19), so only differences larger than the spread count.

| What | Before | After | Runs | Limiter |
|---|---|---|---|---|
| `check-imports`: 5,000 folders, all imports local | 176 ms | 94 ms | 9 | the one walk left, which finds the files |
| Completion in a `sh:select` of 12 KB, 200 items | 1.26 ms | 0.30 ms | 3 of 40 requests | making the items; it no longer depends on the query |
| The same, 0.5 KB | 0.59 ms | 0.29 ms | 3 of 40 | the same |
| `documentSymbol`, 100,000 triples | 48.8 ms | 39.5 ms | 9, ranges overlap | building the symbols |
| Allocations for each edit, OWL/XML of 3,300 classes | 347,924 | 275,295 | exact | the reader's own strings |
| Browser engine, gzipped | 3,967,675 B | 3,936,749 B | exact | |

- **No row of the 16 scenarios run is slower beyond the spread.** The keystroke
  rows do not move: the parse and the lints take almost all of their time.
- **Memory held** (counting allocator, embedded server, OWL Functional and
  OWL/XML documents of 800, 3,300 and 10,000 classes, after the open and 20
  edits): lower in all six, by 0.03 to 0.44 MB, and so is the peak.
- **Resident memory** of one benchmark row rose: `big-owlxml` 47 to 54 MB,
  `big-functional` 116 to 126 MB (30 runs). It is where the allocator puts its
  blocks, not data. At eight other sizes the difference goes both ways (OWL/XML
  -18 to +5 MB, Functional -10 to +15 MB), the first moved with the change of
  the JSON writer, which no parse runs, and the bytes held are fewer. The peak
  that `big-file-peak` checks is the same at most sizes and moves both ways at
  the others.
- Not measured: a keystroke in the browser.
