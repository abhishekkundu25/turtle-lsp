# 02: Repeat marking after a large subject; triple terms in queries

**What to build:** spec pattern 7. A6-5: one `clear_small(&mut set)` in
`src/rdf/graph.rs` that replaces the set past 256 entries (the overlay branch's
guard, ~:521-527), used by both branches of `Graph::mark_repeats` (~:493-500)
and by `once_each` in `src/analysis.rs` (~:143-148). A6-1:
`Graph::triple_term(&Node) -> Option<Id>`, a lookup by content through `ids`
(blank nodes through `term_base`), called from `Index::internal` and the
`quads` lookup in `src/rdf/dataset.rs` (~:65-124), so constant lookups and
`VALUES`/`TRIPLE()` joins match triple terms.

**Blocked by:** none. **Status:** ready-for-agent

Files: `src/rdf/graph.rs`, `src/rdf/dataset.rs`, `src/analysis.rs` (`once_each` only), `src/query/tests.rs` (new tests beside the triple-term tests only).

- [ ] `src/rdf/graph.rs` tests: `timing_` test, one hub subject with 200,000 distinct objects first, then 100,000 subjects with 2 triples each, `Graph::new` within a loose bound (well under the baseline time; record both).
- [ ] `src/query/tests.rs`: `ASK { ex:s ex:p <<( ex:a ex:b ex:c )>> }` is true over data holding that triple; a `VALUES` join on a triple term finds the row.
- [ ] fmt, clippy, lib unit tests (skip `timing_`), the `timing_` test alone, `cargo test --test w3c_sparql_eval`.
