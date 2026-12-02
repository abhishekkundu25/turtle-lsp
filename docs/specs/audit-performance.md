# Audit performance: bound first, then build

Status: in progress. Tickets:
[../tickets/audit-performance/](../tickets/audit-performance/README.md).
Phase 2 of 2; phase 1 is [audit-essentials.md](audit-essentials.md).
Fixes the P2 items of the audit of `e45b2821`
([ESSENTIAL-FIXES.md](../audits/2026-12-02/ESSENTIAL-FIXES.md)) and measures
the regression fix A6-5 from phase 1. Every finding was checked again against
the code (2 December 2026); all are real.

## Problem Statement

On paths that run per keystroke or per scroll, the server does whole-file
work for a small request (pattern 5 of the audit):

1. Each RDF/XML parse builds and interns every name's IRI again, about 300,000
   string builds and interner locks for a 20 MB ontology, on every keystroke,
   because RDF/XML is not spliced (A4-2).
2. TriG stops splicing after statement 64 of a graph block: a check runs
   before the loop that would find the indent, so every later edit is a full
   parse (A1-9). A UTF-16 column scan walks whole ASCII lines (A1-10).
3. Semantic tokens for a range scan the whole file three times per scroll
   (A3-13).
4. Every Turtle completion, hover and embedded-query check scans all
   triples for embedded queries before it checks that the cursor is in a
   string (A2-12); a query literal's offsets rescan from its start (A2-5).
5. Unqualified completion shortens every described IRI with every prefix
   before filtering (A2-14); JSON-LD completion builds every namespace
   candidate before keeping 200 (A2-15); `sh:in` literals deduplicate
   linearly (A2-13); SPARQL completion has the same order.
6. Each `codeLens/resolve` refreshes the SPARQL file list on the main loop:
   a `stat` per file per lens, or a folder walk per lens without watchers
   (A8-14).
7. The browser counts lines from the start of the file twice per change,
   in the page and in the worker, and VS Code for the Web does the same; a
   Replace All of K changes costs 2K scans (A10-11). The page splits lines on
   LF only, while the engine also splits on CR (A10-10).
8. Repeat marking pays a large hash set's capacity for every subject after
   one large subject (A6-5, fixed in phase 1).

## Solution

**Gate, seek and bound first, then build.** Each request first checks
whether it applies, seeks to its range with the indexes the analysis already
keeps or caches once per analysis, cuts candidates with `Best` and `Fits`
before it builds items, and builds only what is kept. Each fix shows a
measured gain against the baseline build of `e45b2821`.

## User Stories

1. As a user editing a 20 MB RDF/XML ontology, I want each keystroke's parse to skip rebuilding the same names, so that diagnostics come sooner.
2. As a TriG user with a large graph block, I want edits after its 64th statement spliced like the first 64, so that typing stays fast.
3. As a user scrolling a 100,000-triple file, I want semantic tokens for the visible range to cost a seek, not a file scan.
4. As a user completing or hovering outside any string, I want no scan for embedded queries.
5. As a SHACL author completing inside a `sh:select`, I want the query found by a seek.
6. As a user with many described terms, I want completion of a word to filter before it shortens IRIs, so that it answers in milliseconds.
7. As a JSON-LD user with a large vocabulary, I want completion to keep the best candidates without building all of them.
8. As a SPARQL user, I want completion to cut candidates the same way.
9. As a user with reference lenses and many `.rq` files, I want lens resolves not to stat or walk the folders each time.
10. As a browser-Editor user, I want a keystroke and a Replace All in a large file to cost work proportional to the change.
11. As a VS Code for the Web user, I want the same.
12. As a user of files with lone CR line breaks, I want the browser to count lines as the engine does.
13. As a maintainer, I want each gain measured against the baseline with its run count, spread and limiter, so that the numbers mean what they say.

## Implementation Decisions

- **Benchmark first.** New `bench/perf.mjs` scenarios, each showing the
  defect on the baseline binary (`TURTLE_LSP_BIN`) before its fix starts:
  `big-rdfxml` (open and 20 keystrokes on a 2.4 MB RDF/XML file; keystroke
  gated), `big-trig` (the big document inside one graph block; keystrokes
  past statement 64), `requests-100k` (20 `semanticTokens/range` requests of
  60 lines, completion and hover outside strings, completion inside one
  `sh:select`), `typed-completion` rows for a typed object word with 40 more
  prefixes, a typed JSON-LD prefixed name and word, and a typed SPARQL word,
  and `lens-resolve` (1,000 `.rq` files, `codeLens` then 100 resolves, with
  and without watched-file registration). The browser path gets
  `bench/web-track.mjs`, which imports the pure tracking code: a
  100,000-line document, 200 edits on its last line, and one Replace All of
  10,000 changes. A6-5 is measured by its `timing_` test and a targeted run.
- **A4-2:** a per-parse cache from namespace text and local name to the
  interned IRI, keyed by content (safe when a scope pops or a prefix is
  rebound), and a second for the interned prefix. A miss interns (and keeps
  the budget); `None` is never cached; a hit still runs the absolute-IRI
  check.
- **A1-9:** the indent scan runs with a limit and falls back only when it
  found no indent past the limit. **A1-10:** the column check runs before
  the ASCII line skip.
- **Per-analysis lazy facts** (`Analysis`, beside the existing `tokens` and
  `embedded_queries` slots): the query literals sorted by start, and the
  semantic facts (`type_objects`, implied kinds). Implied kinds stay
  whole-document (a schema link anywhere classifies a term in view) and are
  cached, not cut to the range. Semantic tokens for a range seek the tokens
  and prefix uses with `partition_point`. `embedded::holding` checks the
  string token first, then binary-searches the query literals; the query
  index is built only when prefixes are asked for. A forward-only cursor maps
  offsets in the token loop (A2-5's remainder).
- **Cut first in completion:** the unbounded candidate wrappers go;
  callers pass `Option<Best>` and a `Fits`; the two copies of the selection
  merge into one `keep_best_by`. A per-request `Shortener` keeps only
  PN_PREFIX names in `shorten`'s order and splits by borrowing; fuzzy
  matching runs on the borrowed local name, and labels are built only for kept
  rows (`shorten` becomes a wrapper). JSON-LD computes the predicates first,
  moves every post-filter (slot fit, "not seen", the `@vocab` rule) into
  `Fits` before the cut, and dedupes namespaces as OWL Functional and RDF/XML
  do. SPARQL completion ranks before it collects. `sh:in` literals dedupe
  through a hash set (A2-13).
- **A8-14:** the SPARQL file list has a freshness mode. Lenses read the
  cached list: with watchers, no stat sweep; without watchers, at most one
  rescan per interval. References and rename keep the disk check.
- **A10-11 + A10-10:** one line-start helper in `web/app/text.js` with the
  engine's LF, CRLF and lone-CR rules; `track` keeps each document's line
  starts and updates them per change; ranged changes in descending order
  without overlaps apply in one pass. The page, the worker and VS Code for
  the Web use it.
- **Non-functional budgets (pass/fail):**
  - every new scenario's row improves on the baseline by more than the spread
    of 5 alternating runs, or the ticket explains the limiter that stops it;
  - the keystroke rows of `editing` and `big-file` (`big-file-keystroke`) do
    not get worse by more than the spread;
  - `--only big-file-peak` stays under 64 bytes per input byte;
  - the timing unit tests stay green when run alone.

## Testing Decisions

- Each fix starts with a failing count or parse-path assertion, not a time:
  a parse-path test expecting `Spliced` (prior art `src/workspace/tests.rs`
  `ParsePath`), a `cfg(test)` pass counter (prior art `PARSED` in
  `features::embedded`), a label count in completion (prior art the
  long-list test in `features::completion`), a refresh counter for lenses,
  and equality tests that the fast path gives what the slow path gives
  (range tokens equal full tokens cut to the range; a Replace-All-shaped
  change equals the changes applied one by one; full completion list against
  cut list).
- RDF/XML caching: one namespace bound under two prefixes and an inner
  rebinding give the expected triples; an invalid IRI used twice gives two
  errors.
- The benchmark compares `TURTLE_LSP_BIN=<baseline>` against the fix build
  in one quiet session, alternating, with `--compare`; the load average is
  recorded (`meta.load1`), and a run above load 1 is reported as such.

## Out of Scope

- A9-9 and A9-10 (CLI quadratic steps): A9-9 is closed in phase 1, A9-10
  stays a SHOULD item.
- RDF/XML splicing; a parallel parse.
- A8-12 and A8-13 (other lens and startup costs).

## Further Notes

- The baseline binary is the shipped-profile build of `e45b2821`, kept
  outside the repository for the session.

## Principles

- **explain-the-number:** every gain names its run count, spread, load and
  limiter; a gain smaller than the spread is not claimed.
- **fix-root-causes:** the order of work (gate, seek, cut, build) is fixed
  where the requests start, so hover and the embedded-query check gain with
  completion; SPARQL completion moves to the same cut.
- **subtract-before-you-add:** the unbounded wrappers and the duplicate
  selection go before the cut is added.
- **foundational-thinking:** the per-analysis slots are the data shape the
  range requests need; the benchmark ticket comes first.
- **build-the-lever:** `bench/web-track.mjs` and the new `perf.mjs`
  scenarios are the rerunnable proof of each gain.
- **separate-before-serializing-shared-state:** `bench/perf.mjs` is owned by
  one ticket; each fix's commit is separate so each gain is attributable.
