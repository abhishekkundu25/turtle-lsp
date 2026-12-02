# 04: Range requests seek; embedded queries are found by a seek

**What to build:** spec "Per-analysis lazy facts" (A3-13, A2-12, A2-5's
rest). Two `OnceLock` slots on `Analysis` beside `tokens` (~:55) and
`embedded_queries` (~:83): `query_literals` (query triples sorted by literal
start) and `semantic_facts` (`type_objects`, implied kinds, whole-document).
`embedded::holding` (`src/features/embedded.rs` ~:412-418) checks the string
token first, then binary-searches `query_literals`; `Queries.ix` is built only
when prefixes are asked for (~:174-186). `src/features/semantic.rs` (~:118-187)
seeks tokens and `prefix_uses` with `partition_point` (check `prefix_uses` is
sorted) and reads the cached facts; a forward-only cursor maps offsets in the
embedded token loop. Callers: `src/features/completion.rs` (~:131),
`src/features/hover.rs` (~:49), `src/ide/edit.rs` (~:39),
`src/features/shacl_lint/sparql.rs` (~:31).

**Blocked by:** none in phase 2. **Status:** ready-for-agent

Files: **`src/analysis.rs`** (the two slots only), `src/features/embedded.rs`, `src/features/semantic.rs`, **`src/features/completion.rs`** (~:131 only), `src/features/hover.rs` (~:49 only), `src/ide/edit.rs`, `src/features/shacl_lint/sparql.rs`.

- [ ] `src/features/semantic.rs` test beside `range_keeps_tokens_overlapping_it_and_tokens_never_overlap`: class and `rdfs:domain` at the top, uses at the bottom: range tokens equal full tokens cut to the range; a `cfg(test)` pass counter: two range requests make one pass over the triples.
- [ ] `src/features/embedded.rs` test with a scan counter: completion and hover in a plain label make 0 scans; inside a `sh:select` one lookup.
- [ ] fmt, clippy, lib unit tests, `cargo test --test chaos`, `test/semantic*.test.mjs` or the protocol file for semantic tokens.
