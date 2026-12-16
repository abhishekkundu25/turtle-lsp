# 03: Custom components: Core is skipped, every value is checked, messages are inherited

**What to build:** spec decision 3. Findings: `A1/S7/S7-2`, `A1/A4/A4-01`,
`B1/S7/B1-S7-6`, `A1/S7/S7-5`. All four are in the code that reads
`sh:ConstraintComponent` instances and `sh:sparql` constraints
(`src/shacl/validate.rs`).

- `components` (~:290-330) skips a component whose IRI is in the `sh:`
  namespace: the validator already implements those, and `shacl.ttl` with
  DASH declares them again with a validator (S7-2). One line, the same test
  `model.rs` uses at ~:171.
- `Compiler::component_uses` (~:763-845): a component with one parameter
  gets one `Check` per distinct value, each with its own source triple
  (A4-01). Components with several parameters keep the first value of each
  (the specification leaves the combination open; recorded as a follow-up).
- Messages: one helper picks the messages for a SPARQL constraint
  (`sparql_constraint` ~:755) and for a component use (~:822-826).
  `Component` (~:212-219) keeps its own `sh:message` values.
  **Decision 10-A: recommended order "the shape's, else the constraint's or
  the validator's, else the component's"** (SHACL 2.1.5; it is what
  `component_uses` does today). If the maintainer chooses the plan's order
  (constraint, validator, component, shape), then only the helper's order
  and the two expected values of the table test change.

**Blocked by:** 02 (lock: `components`). **Status:** todo. **Size:** M
(about 60 lines).

Files: **`src/shacl/validate.rs`** (`Component` ~:212-219, `components` ~:290-330, `sparql_constraint` ~:737-761, `component_uses` ~:763-845), **`src/shacl/validate/tests.rs`**, `tests/w3c_shacl.rs` (the class test).

- [ ] Red first, `src/shacl/validate/tests.rs`, each fails on the base: `a_core_component_declared_with_a_validator_reports_once` beside `a_pattern_that_does_not_compile_is_a_failure` (the input of `audit2/repro/fable-S7/t12`: 1 result, base 2); `a_component_checks_every_value_of_its_parameter` beside `sparql_target` (`ex:S sh:targetNode 5 ; ex:limit 10, 3 .`: 1 result in both orders of the values, base 0 or 1 by order); `a_component_message_is_used_when_its_validator_has_none` and `a_sparql_constraint_without_a_message_uses_the_shapes` beside `sparql_constraint_with_message_template` (messages `["component message"]` and `["The shape's own message"]`, base `[]`).
- [ ] Class test: `tests/w3c_shacl.rs`, the Core suite run a second time with `shacl.ttl`'s component declarations added to every shapes graph gives the same pass list (declaring Core changes nothing); and a message table over (shape, constraint or validator, component) presence in `validate/tests.rs`.
- [ ] `a_dataset_that_repeats_a_shape_triple` (`src/features/shacl_validate.rs`) still gives one check.
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_shacl`, `test/shacl-sparql.test.mjs`.
