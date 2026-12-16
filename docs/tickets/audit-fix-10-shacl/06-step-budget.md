# 06: A large valid workspace is not cut by the step budget

**What to build:** spec decision 6. Finding: `B1/S7/B1-S7-5`. Every shape
check spends one step of a fixed 40 million (`Run::check`,
`src/shacl/validate.rs` ~:1277; `Budget::default` ~:905-915), so 1,000,000
nodes with 45 property shapes stop validation, and an exhausted run stops
every later root (`report_known` ~:2186, ~:2216-2228; message in
`src/shacl/validate/meter.rs`, `Run::spend` ~:136-152).

**Decision 10-B (local; the maintainer confirms): recommended "an
allowance of shape checks per root focus node".** The allowance is reset
before each root focus node; using it up is one `Cut` failure on that root
shape, and the loop goes on with the next focus node and the next shapes.
Path steps and `charge` keep the global budget. Then linear work is never
cut and an exponential ladder is still cut, per focus node. If the
maintainer chooses "a budget that grows with the number of focus nodes",
then `Budget::default` becomes a function of the root count and the
"stops only itself" half stays the same. The plan's "bill only super-linear
work" is not taken: recursion through `sh:property` alone calls `check`
with known, uncached answers, and the CLI has no cancel
(`src/batch.rs` ~:688).

**Blocked by:** 05 (same lines of `check` and `report_known`).
**Status:** todo. **Size:** M.

Files: **`src/shacl/validate.rs`** (`check` ~:1274-1280, `Budget` ~:894-915, root loop ~:2186-2229), `src/shacl/validate/meter.rs` (~:136-152), **`src/shacl/validate/tests.rs`**.

- [ ] Red first: `a_large_valid_input_is_not_cut_by_the_step_budget` in `src/shacl/validate/tests.rs` beside `results_before_the_step_budget_ran_out_are_kept`: 1,000 instances against a shape with 45 `sh:property [ sh:path ex:pK ; sh:maxCount 1 ]`, then a second shape with one `sh:minCount` violation, `Budget { steps: 10_000, .. }`: 1 result and no `Cut` failure. Fails on the base (a "steps" failure, 0 results).
- [ ] `an_exhausted_root_stops_only_itself`: an exponential ladder as the first shape and a plain shape after it: one `Cut` failure on the ladder's root, and the plain shape's result.
- [ ] Class test: the rows Node, Property, Not, And, Or, Xone and Qualified of `every_constraint_loop_is_metered` change from `Charge` to `Poll` (a linear input finishes), and `timing_shape_checks_over_many_focus_nodes_are_linear` (500 and 1,000 focus nodes with 45 property shapes, `t(2N) <= 2.2 * t(N)`).
- [ ] Budget, pass or fail: the audit's input (1,000,000 nodes with 45 property shapes) validates with no "steps" failure; run once by hand and recorded in the README, not a CI test.
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, `test/shacl-validate.test.mjs`.
