# Tickets: audit performance (phase 2)

Spec: [docs/specs/audit-performance.md](../../specs/audit-performance.md).
Lock files in **bold**. Integration branch: `fix/audit-essentials`.

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [Benchmarks that show each P2 defect](01-bench.md) | all P2 | done (11dcbf98) | — | `bench/perf.mjs`, `bench/web-track.mjs` |
| 02 | [RDF/XML interns each name once per parse](02-rdfxml-names.md) | A4-2 | done (24a8473c) | phase 1: 06 | **`src/rdfxml/grammar.rs`**, `src/rdfxml/grammar/tests.rs` |
| 03 | [TriG splices past statement 64](03-trig-splice.md) | A1-9, A1-10 | done (dd8696bd) | — | `src/syntax/splice.rs`, **`src/analysis.rs`** (`LineStarts`), **`src/workspace/tests.rs`** |
| 04 | [Range requests seek](04-analysis-facts.md) | A3-13, A2-12, A2-5 | done (baf4a6d1) | — | **`src/analysis.rs`** (slots), `src/features/embedded.rs`, `src/features/semantic.rs`, **`src/features/completion.rs`** (~:131), `src/features/hover.rs`, `src/ide/edit.rs`, `src/features/shacl_lint/sparql.rs` |
| 05 | [Completion cuts before it builds](05-completion-cut.md) | A2-14, A2-15, A2-13 | done (ab890113) | — | **`src/features/completion.rs`** (selection), **`src/features/completion/jsonld.rs`**, **`src/features/completion/ranking.rs`**, `src/syntax/names.rs`, `src/sparql/features/completion.rs` |
| 06 | [Lens resolves read a fresh-enough list](06-lens-refresh.md) | A8-14 | done (66637a8b, b10be57b) | phase 1: 19 | `src/workspace/sparql_files.rs`, **`src/ide/navigation.rs`**, `src/ide/display.rs` |
| 07 | [The browser tracks line starts per change](07-browser-lines.md) | A10-11, A10-10 | done (d0475576) | phase 1: 14, 15 | `web/app/{text,lsp-host,editor-lsp,worker}.js`, **`editors/vscode/src/web/layers.ts`**, `web/test/{host,app-modules}.test.mjs` |
| 08 | [Close-out, phase 2: the numbers](08-close-out.md) | A6-5 measured | done (this close-out) | 01-07 | `CHANGELOG.md`, the spec, this README |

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

- **06:** the first landing read `std::time::Instant` for the 2 s interval;
  it panics in the WebAssembly engine ("time not implemented on this
  platform"), so every browser test that opened a workspace crashed the
  engine. The phase 2 full validation found it; b10be57b reads
  `crate::clock::Instant`. The slice ran only `lens.test.mjs`, not the
  browser tests.
- **04:** A2-5's forward-only cursor was not added: `StringMap` from phase 1
  already maps an offset in O(1) without escapes and by one binary search
  with them; `timing_semantic_tokens_of_a_long_query` passes. The first
  request in any string on a new analysis makes one pass to find the query
  literals; later requests make none.
- **05:** `shorten` keeps its own loop with the same rule and order as
  `Shortener` (a test checks they agree), so the per-call callers (refactor,
  symbols, hover) pay no sort. RDF/XML entity labels past 201 matches were
  cut on the bare local name while `finish` compared the whole label; they
  agree now.
- **07:** the page, the worker and VS Code for the Web needed no edit: they
  get the change through `track`. `text.js` exports a `work` counter for the
  tests.

## Numbers

Measured 2 December 2026 on darwin-arm64, 12 cores. Baseline: the shipped
profile (fat LTO) build of `e45b2821`; fix: the shipped profile build of
`b10be57b`. **The machine was not quiet:** the load average stayed at 1.6
to 2.2 during every run (desktop apps and the agent host, no build or test
of this work); the waits for a load under 1 timed out. The spreads below
are tight, so the comparisons hold, but treat absolute times as loaded.

**`bench/perf.mjs`**, 5 alternating runs per binary (`--only
big-rdfxml,big-trig,requests-100k,typed-completion,lens-resolve,big-file,editing`);
each cell is the median of the 5 runs' p50 (min-max of the 5), ms:

| Row | Finding | n | Baseline | Fix | Gain |
|---|---|---|---|---|---|
| `lens-resolve-walk` | A8-14 | 100 | 2.7 (2.6-2.7) | 0.1 (0.1-0.1) | 27x |
| `lens-resolve-watched` | A8-14 | 100 | 0.9 (0.9-0.9) | 0.1 (0.1-0.1) | 9x |
| `semantic-tokens-range-100k` | A3-13 | 20 | 1.2 (1.2-1.2) | 0.1 (0.1-0.1) | 12x |
| `big-trig-keystroke` | A1-9 | 20 | 12.5 (12.4-12.8) | 4.7 (4.6-4.8) | 2.7x |
| `typed-sparql-word` | A2-14 (SPARQL) | 20 | 4.8 (4.7-4.9) | 2.1 (2.1-2.2) | 2.3x |
| `typed-jsonld-word` | A2-15 | 20 | 11.4 (11.3-11.5) | 6.2 (6.1-6.3) | 1.8x |
| `typed-jsonld-prefixed` | A2-15 | 20 | 5.4 (5.3-5.5) | 3.0 (2.9-3.2) | 1.8x |
| `typed-object-word` | A2-14 | 20 | 5.3 (5.3-5.4) | 4.1 (4.0-4.1) | 1.3x |
| `completion-100k` | A2-12 | 20 | 0.3 (0.3-0.3) | 0.2 (0.2-0.2) | 1.5x |
| `embedded-completion-100k` | A2-12 | 20 | 1.3 (1.2-1.3) | 1.1 (1.1-1.2) | 1.2x |
| `hover-100k` | A2-12 | 20 | 0.1 | 0.1 | at the 0.1 ms resolution |
| `big-rdfxml-keystroke` | A4-2 | 20 | 15.3 (15.1-15.4) | 14.7 (14.5-15.5) | 4%, inside the spread |
| `big-file-keystroke` (guard) | — | 20 | 4.8 (4.7-4.9) | 4.8 (4.7-4.8) | same |
| `keystroke` (guard, editing) | — | 25 | 1.5 (1.5-1.5) | 1.5 (1.5-1.6) | same |

Every other row of those scenarios is within its spread.
`--only big-file-peak`: 54.4 B (format) and 41.7 B (check) committed per input
byte on both builds, under the budget of 64.

**Targeted runs**, 7 alternating runs per binary, wall time of the command,
median (min-max), ms:

| Run | Finding | Baseline | Fix | Gain |
|---|---|---|---|---|
| `query -e 'SELECT (COUNT(*) …)'` on 400,000 triples, one subject with 200,000 first | A6-5 | 671 (655-683) | 276 (275-281) | 2.4x |
| `check --no-shacl` on PATO (20 MB RDF/XML) | A4-2 | 291 (289-305) | 283 (278-292) | 3% |

**`bench/web-track.mjs`**, 2 alternating invocations of 3 runs each (base:
`lsp-host.js` of `e45b2821`), p50 per run of the invocation:

| Row | Finding | Baseline | Fix | Gain |
|---|---|---|---|---|
| 200 keystrokes on the last line of 100,000 lines | A10-11 | 622, 633 ms (3.1 ms a keystroke) | 14.4, 14.5 ms (0.07 ms a keystroke) | 43x |
| one Replace All of 10,000 changes | A10-11 | 16,207, 16,498 ms | 4.8, 4.6 ms | about 3,400x |

**What limits each number:**

- **A4-2 is small end to end.** The parse itself gained 17% on PATO (81-84
  to 66-68 ms, interleaved test binaries, slice 02's count: interner lookups
  566,851 to 92,970). What remains is attribute values: 92,895 of the 92,970
  lookups are `rdf:resource`, `rdf:about` and `rdf:datatype` values, which
  this ticket did not cache. A keystroke and `check` also pay the
  analysis, the indexes and the diagnostics, so the parse gain is a few
  percent of them. Follow-up: a per-parse cache for attribute values (care
  with `xml:base`).
- **A2-12 is small in time** because at 100,000 triples a scan costs about
  0.1 ms. The count test proves the work: a request outside a string makes
  no pass over the triples (2 passes before).
- **The lens rows hit the 0.1 ms resolution** after the fix; the refresh
  counter test shows 100 resolves make 1 refresh (100 before).
- **`big-trig-keystroke` now equals `big-file-keystroke`** (4.7 against
  4.8 ms): the splice path, not the indent scan, bounds it.
- **A10-11:** what is left per keystroke is the copy of the whole text and
  the moved line starts after the change; a change near the top still moves
  every later start.
- **A6-5:** what is left is the graph build itself (Graph::new over 400,000
  triples) and the query.

## Phase 2 full validation

On `b10be57b`, with nothing of this work running, CI build profile, each
run under 120 s: fmt, clippy, `check-vendor.sh` clean; lib 1,577 passed and
62 `timing_` passed one at a time; integration tests 132 passed; doc test
passed; Node tests and `test:latency` 936 passed; every browser test file
passed after b10be57b (the first run found the clock panic above); VS Code 155 passed
and `test:web` 13 of 13 passed, rerun after b10be57b (in the first run, on the
build with the clock panic, one VS Code Node test and `test:web` failed; the
log did not keep which Node test).
