# 03: Query engine budgets: DISTINCT aggregates, MINUS, aggregate width

**What to build:** spec pattern 4. Vendor hunks in
`vendor/spareval/src/eval.rs`: A6-3, `accumulate` takes `&mut KeptTuples`
and keeps one per new entry of `CountDistinctTuple`, `CountDistinctInternal`
and `DistinctExpression` (~:2437-2504, call ~:1780); A6-9, the two `MINUS`
filters (~:1380-1391, ~:1409-1420) tick a `Ticker` per left row and per right
candidate and end with `Err(Cancelled)` once, as `HashJoinIterator` does.
Fold the hunks into `vendor/spareval/cancellation-in-joins.patch` (the whole
diff of `eval.rs`); add the bullets, the rule ("every loop over user data
ticks") and the tests to `vendor/spareval/PATCH.md`; the
`tools/check-vendor.sh` row stays; run the script. A6-7: the join-width
check in `src/sparql/spargebra_input.rs` (~:92) visits `Group.aggregates`.
A6-4 (cheap half): `watch.check_now()?` at the start of `query::run`
(`src/query/mod.rs` ~:302).

**Blocked by:** none. **Status:** ready-for-agent

Files: `vendor/spareval/src/eval.rs`, `vendor/spareval/cancellation-in-joins.patch`, `vendor/spareval/PATCH.md`, `src/sparql/spargebra_input.rs`, `src/query/mod.rs`, `src/query/tests.rs` (new tests beside the budget tests only).

- [ ] `src/query/tests.rs`: `SELECT (COUNT(DISTINCT ?s) AS ?n) WHERE { ?s ex:next ?o }` added to `a_query_that_keeps_too_many_rows_stops`; a `timing_` MINUS test in the form of `a_minus_cut_short_by_the_time_limit_is_an_error_in_every_form` with a left side held in memory (`ORDER BY` subquery) gives `Err(Timeout)`; `EXISTS` inside an aggregate past the join width is refused.
- [ ] `tools/check-vendor.sh` passes.
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_sparql_eval`, `cargo test --test w3c_sparql`, `test/query-cli.test.mjs`.
