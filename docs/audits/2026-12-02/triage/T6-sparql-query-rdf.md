# Triage: A6 (sparql, query, rdf)

| ID | Verdict | Verified | Corrected severity | One-line reason | Effort |
| --- | --- | --- | --- | --- | --- |
| A6-1 | MUST | yes | high | RDF 1.2 triple terms internalize as `STerm::Other` instead of `STerm::Id`, causing ground lookups and `VALUES`/`TRIPLE()` joins to miss. | M |
| A6-2 | SHOULD | yes | low | Ordinary queries should not decode SHACL's `urn:x-shacl:blank:` sentinel; gating it to SHACL in `Index` is trivial even though real data will not use that URN. | S |
| A6-3 | MUST | yes | high | `DISTINCT` aggregate sets (`COUNT(DISTINCT ...)`, `SUM(DISTINCT ...)`, etc.) grow without charging `kept`, bypassing `query.maxBufferedRows`. | S |
| A6-4 | SHOULD | yes | medium | With reasoning off, `query::run` builds the full O(N) graph before the first `watch.check_now()`; bounded delay, not an unstoppable hang, and worth fixing. | M |
| A6-5 | MUST | yes | high | Whole-graph `Graph::mark_repeats` calls `seen.clear()` after high-degree subjects, causing O(H × S) clearing on every query and SHACL graph build. | S |
| A6-6 | SKIP | yes | low | Collides only if user data literally stores the internal sentinel `<urn:x-shacl:shapes-graph>` as subject/object in SHACL-SPARQL; too contrived to complicate `STerm`. | S |
| A6-7 | SHOULD | yes | medium | `spargebra_input::width` ignores `GraphPattern::Group.aggregates`, so `EXISTS` inside an aggregate bypasses `MAX_JOIN_WIDTH`; 5-line fix. | S |
| A6-8 | SKIP | yes | low | Per-probe `buffered_results` is bounded by `built.len() <= max_buffered_rows` (total ≤ 2–3× cap, never unbounded); not worth expanding vendored `spareval` join iterators. | M |
| A6-9 | MUST | yes | medium | `MINUS` probe loops lack a `Ticker`, so unkeyed or skewed-bucket `MINUS` over large/materialized inputs runs O(M × N) checks ignoring timeout and cancel. | S |
| A6-10 | SKIP | yes | low | `ORDER BY` already checks cancellation before sorting and is bounded by `max_buffered_rows` (320k rows sort in ~0.2s); custom interruptible sort in vendored `spareval` is not worth the patch cost. | M |
| A6-11 | SHOULD | yes | medium | Update validation blanks every recorded `PREFIX`/`BASE`/`VERSION` after the first operation keyword, silently hiding illegal declarations inside `{ ... }` or mid-update. | S |
| A6-12 | SHOULD | yes | low | `declared || r.prefix != Some(PrefixSource::External)` makes the external-prefix guard dead code when locally redeclared later in an Update; 5-line fix. | S |
| A6-13 | SHOULD | yes | medium | `Index::quads` ignores O(1) row lengths (`by_s`, `by_o`, `by_p`), scanning broad rows on patterns like `(?s, rare_p, true)` or `(hub_s, _, rare_o)`; 10-line fix. | S |
| A6-14 | SHOULD | yes | medium | Cloning `SparqlParser` on every external prefix causes O(P²) `HashMap` copies per SPARQL keystroke; small prefix maps are fine, large `prefixes.ttl` suffers; 10-line fix. | S |
| A6-15 | SHOULD | yes | low | Lexing `PREFIX:` followed by whitespace as keyword `PREFIX` + `:` breaks empty-local-name uses of a prefix named `prefix`; 5-line fix matching the lexer's own doc. | S |
| A6-16 | SKIP | yes | low | Quadratic only in distinct predicates on one subject during CONSTRUCT/DESCRIBE Turtle rendering (capped at 1,000 rows in LSP/browser); rare in real RDF and off the hot path. | S |
| A6-17 | SKIP | yes | low | Only affects standalone bare `\r` (classic Mac) line endings in `QueryError::Syntax` formatting; LF and CRLF work and LSP positions already handle bare `\r`. | S |

## MUST FIX

### A6-1 — Ground triple terms fail constant matching
- **Problem**: `Index::internal` has no arm for `Term::Triple`, so any triple term supplied by SPARQL (ground pattern, `VALUES`, or `TRIPLE()`) becomes `STerm::Other`, while stored triple terms are emitted as `STerm::Id`. Lookup rejects non-`Id` subjects/objects, so valid RDF 1.2 queries silently return false or no rows.
- **Evidence**: `src/rdf/dataset.rs:65-101` (fallthrough at `:98`), `src/rdf/dataset.rs:119-124`, `src/rdf/dataset.rs:146-153`, and `vendor/spareval/src/eval.rs:2845-2865`.
- **Fix**: Add a lazy triple-term lookup on `Graph` (mirroring `Graph::literal` / `LiteralIds`, matching nested IRIs, literals, and shifted `blank_base` blank nodes) and resolve `Term::Triple` to `STerm::Id` in `Index::internal`. Add tests for ground `ASK`, `VALUES`, and `TRIPLE()` joins.

### A6-3 — Distinct aggregate state escapes the buffered-row limit
- **Problem**: `Group` charges `kept` once per `GROUP BY` key (and zero for the implicit no-`GROUP BY` group), but never charges the `seen` hash sets inside `CountDistinctTuple`, `CountDistinctInternal`, and `DistinctExpression`. Ordinary `COUNT(DISTINCT ...)` or `GROUP_CONCAT(DISTINCT ...)` queries can hold unbounded distinct values or full tuples past `query.maxBufferedRows`.
- **Evidence**: `vendor/spareval/src/eval.rs:1752-1782`, `vendor/spareval/src/eval.rs:2442-2504`, and `src/query/mod.rs:514-516`.
- **Fix**: Charge the implicit group and pass `&mut kept` into `AccumulatorWrapper::accumulate`, calling `kept.keep()` whenever `seen.insert(...)` returns `true`, and break out of the accumulation loop once `dataset.cancellation_token.is_cancelled()` trips (the existing `kept.hold(...)` releases all charges on drop). Update `vendor/spareval/cancellation-in-joins.patch` and add a `max_buffered_rows` test.

### A6-5 — A high-degree subject makes later small rows expensive to index
- **Problem**: In `Graph::mark_repeats`, the whole-graph (`None =>`) branch reuses one `FxHashSet` across all subject rows via `seen.clear()`. Because `hashbrown`'s `clear()` zeroes control storage proportional to capacity, one high-degree subject (H triples) leaves a large table that every later subject with 2+ triples clears, causing O(H × S) graph-build time for both queries and SHACL.
- **Evidence**: `src/rdf/graph.rs:492-508` (line `:500`), whereas the overlay branch at `src/rdf/graph.rs:521-527` already resets `seen` when `seen.capacity() > 256`.
- **Fix**: Replace `seen.clear()` at `src/rdf/graph.rs:500` with the same `if seen.capacity() > 256 { seen = FxHashSet::default(); } else { seen.clear(); }` guard used in the overlay branch, and add a skewed-degree regression test.

### A6-9 — MINUS can scan buffered candidates without checking cancellation
- **Problem**: `Minus` builds its right side with `kept` accounting, but neither probe branch (`keys.is_empty()` or keyed bucket lookup) uses `Ticker` while checking compatibility against buffered right rows. When `left` comes from an in-memory operator (`ORDER BY`, `GROUP BY`, `VALUES`) or `right` has a large bucket, `MINUS` can run O(M × N) comparisons without checking timeouts or cancellation.
- **Evidence**: `vendor/spareval/src/eval.rs:1370-1423` (probe `.filter(...)` at `:1380-1391` and `:1409-1420`), alongside `Ticker` at `vendor/spareval/src/eval.rs:4921-4953`.
- **Fix**: Wrap both `MINUS` probe branches in a small iterator holding `Ticker::new(cancellation_token.clone())` and `KeptTuples` that ticks per left row and per right-candidate check, returning `Some(Err(QueryEvaluationError::Cancelled))` once and ending on cancel (matching `HashJoinIterator`). Update `vendor/spareval/cancellation-in-joins.patch` and add a cancellation test.
