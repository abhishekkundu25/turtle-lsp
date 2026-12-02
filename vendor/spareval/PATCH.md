# spareval 0.2.7, patched

This folder holds spareval 0.2.7 as published on crates.io (oxigraph commit
`0e81a29d`, `lib/spareval`), with two changes: one to `src/eval.rs` and one
to `src/dataset.rs`. Both `Cargo.toml` files use it through
`[patch.crates-io]`. spareval is licensed
MIT OR Apache-2.0; we use it under MIT (`LICENSE-MIT`, from the same commit).

## Cancellation in joins

`cancellation-in-joins.patch` is the diff of `src/eval.rs` against the
published crate.

- Unpatched, the evaluation checks its `CancellationToken` only when it reads
  the dataset. A join combines rows it has already read without reading
  anything, so a cross product, or two property paths joined without a
  shared variable, can run for minutes after the token is canceled.
- The patched cross product, hash join and hash left join check the token
  for each probe row and every 1024 rows they combine. When the token is
  canceled, they return `QueryEvaluationError::Cancelled` once and then end.
- MINUS (`MinusIterator`, both with and without a key) counts a step for
  each left row and each right row it compares it with, checks the token
  every 1024 steps, and returns `Cancelled` once and ends, as the hash join
  does. Unpatched, a left side held in memory (a sorted subquery) whose rows
  each meet every right row ran for seconds past the time limit.
- `CancellationToken::with_check` makes a token that is also canceled once a
  function returns `true`. turtle-lsp uses this for its time limit. It works
  in the browser build too, which has no thread to cancel the token at the
  deadline.
- `CancellationToken::with_max_kept_tuples` also cancels once the evaluation
  holds more than a number of tuples in memory at once: the cross product,
  hash join, hash left join and MINUS builds, ORDER BY, DISTINCT, GROUP BY
  groups and each value a DISTINCT aggregate keeps (`COUNT(DISTINCT …)`,
  `COUNT(DISTINCT *)`, `SUM`, `MIN`, `GROUP_CONCAT` … with DISTINCT:
  `accumulate` takes the group's `KeptTuples`) count theirs until the buffer
  is dropped.
  `kept_too_many()` stays true once the limit was passed. turtle-lsp uses it
  for `query.maxBufferedRows`.
- Once the token is canceled, a dataset read returns the cancellation once
  and ends, instead of an error for every remaining quad (which GROUP BY,
  ORDER BY and join builds kept).
- ORDER BY returns the cancellation instead of sorting what it gathered once
  the token is canceled (sorting tens of millions of rows took seconds).

The rule for any change to `eval.rs`: every loop over user data ticks. A
loop that reads no data and does more than one step per row it reads
(compares or combines each row with a buffer) checks the token through a
`Ticker`, a step per row and per row it meets. Every buffer or set that
grows with the data counts each entry on a `KeptTuples` held as long as
the buffer. Check a new operator, and each upstream loop when the vendored
copy moves, against it. Known gaps, not yet patched: the sets of property
paths (`transitive_closure`, `hash_deduplicate`), of CONSTRUCT
(`already_emitted_results`) and of DESCRIBE (`nodes_described`) are not
counted; a join's matches for one probe row (`buffered_results`) are not
counted; the ORDER BY sort does not tick.

## Equality of directional language strings

`dir-lang-string-equality.patch` is the diff of `src/dataset.rs` against the
published crate.

- An RDF 1.2 literal with a base direction (`"x"@en--ltr`) is an
  `ExpressionTerm::DirLangStringLiteral`. Unpatched, `ExpressionTerm`'s
  equality has no case for two of them and reaches `unreachable!()`, so
  `FILTER(?o = "x"@en--ltr)` over such a literal panics.
- The patched equality holds when the value, the language tag and the
  direction are all equal, as for the other literals.
- The test is `equality_of_directional_language_strings_is_answered` in
  `src/query/tests.rs`.

## Removing the patches

Once a spareval release has both changes, delete this folder and the
`[patch.crates-io]` entries in `Cargo.toml` and `web/engine/Cargo.toml`, then
run `cargo update -p spareval` in both places. The tests that cover the
cancellation checks are
`a_join_in_memory_stops_*`, `a_hash_join_in_memory_stops_at_the_time_limit`,
`a_join_in_memory_checks_the_watch_as_it_combines_rows`,
`timing_a_minus_in_memory_stops_at_the_time_limit` and
`a_query_that_keeps_too_many_rows_stops` (its DISTINCT aggregates too) in
`src/query/tests.rs`,
`tests/query_budget.rs`, `tests/query_cancel.rs`, the wall-clock bounds in
`tests/query_latency.rs`, and the in-memory join test in
`web/test/engine.test.mjs`.
