# 05: A recursive shape gives one answer, in linear work per focus node

**What to build:** spec decision 5. Findings: `A1/S7/S7-1`,
`B1/S7/B1-S7-1`. Both are in `Run::conforms` (`src/shacl/validate.rs`
~:1184-1204) and `Run::check` (~:1264-1323).

- S7-1: an answer for an inner pair, computed while an outer pair was
  assumed to conform (the `stack.contains` rule at ~:1281), is cached for
  good, although the outer pair may fail later. The result then depends on
  the order of the shapes. `Run` keeps a provisional log: an answer that
  used an assumption goes into the cache and into the log; when the frame
  that was assumed ends with a verdict other than "conforms", the answers
  logged since its push leave the cache. The log is cleared when the stack
  is empty. (The plan names a counter: "cache only when no assumption
  was used". By reading the code, that caches nothing in a cyclic valid
  graph and makes B1-S7-1 worse; this was not run. The two red tests
  below decide: the smallest mechanism that passes both is taken, and the
  README records which.)
- B1-S7-1: past `MAX_DEPTH` every nested answer is unknown and nothing
  keeps it, so cyclic data repeats the same walks until the 40 million
  steps are gone and the shapes after it are not validated. `Run` keeps a
  set of the pairs whose answer was unknown, for the time of one root focus
  node: a hit answers "unknown" at once. `report_known` (~:2169-2233) clears
  it before each root focus node, so an unknown answer still never crosses
  focus nodes (`the_depth_limit_is_reported_and_never_cached` keeps
  passing).

The memo makes the ladder of `doubled_node_chain` linear. Two pinned tests
lose their premise and are rewritten, never ignored:
`shape_checks_stop_at_the_step_budget` (asserts that the ladder ends with a
depth failure and no false `sh:not` result) and
`cancelling_stops_inside_shape_checks` (gets an input that still runs long,
as in `timing_a_closure_from_every_node_of_a_20k_chain_stops_at_the_step_budget`).

**Blocked by:** none (lane of its own in `validate.rs`: `Run`, `conforms`,
`check`). **Status:** done. **Size:** M (about 60 source lines; three tests
rewritten).

Files: **`src/shacl/validate.rs`** (`Run` ~:940-985, its initialiser ~:2131-2156, `conforms` ~:1184-1204, `check` ~:1264-1323, the root loop ~:2211), **`src/shacl/validate/tests.rs`**.

- [ ] Red first, `src/shacl/validate/tests.rs` beside `the_depth_limit_is_reported_and_never_cached`: `recursive_shapes_give_the_same_results_in_any_order` (`audit2/repro/fable-S7/rec1/a.ttl` with shape A before C, and C before A: 3 results both ways; base 1 and 3) and `a_recursive_shape_over_cyclic_data_does_not_exhaust_the_budget` (600 persons with 3 `ex:knows` each plus a second shape, `Budget::default()`: the second shape's result is there and no failure says "steps"; base: no result and "took more than 40000000 steps"). Both fail on the base.
- [ ] Class test: `recursive_results_do_not_depend_on_statement_order`, a seeded shuffle of the statements of three mutually recursive inputs (rec1, the deep chain, the ring): the sorted result lists are equal for 50 seeds.
- [ ] `recursion_and_cancellation` still gives 0 results; the two rewritten tests are listed in Departures with what they assert now.
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, `cargo test --test w3c_shacl`.
