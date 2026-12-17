# 01: A malformed shape parameter is a failure, not a silent drop

**What to build:** spec decision 1, the seam the other compiler tickets
rebase on. Findings: `A1/A4/A4-11` (with its duplicate `A1/S7/S7-9`),
`B1/S7/B1-S7-2`, `B1/S7/B1-S7-3`, `A1/A4/A4-03`. Today a parameter the
compiler cannot read gives `None` and the constraint vanishes
(`src/shacl/validate.rs`, `Compiler::build` ~:645-726), or it is read as
something else: a non-list `sh:in` as the empty list (`let list = ||
g.list(o)`, ~:648), a one-member or cyclic path as a sequence
(`src/shacl/model.rs`, `PathReader::read` ~:286-316).

- The `match` in `Compiler::build` gives `Result<Option<C>, String>`:
  `Ok(None)` is "nothing to check" (`sh:uniqueLang false`), `Err(why)` goes
  once to the existing `Shape::left_out` (~:398-402) as a
  `FailureKind::Constraint` on the parameter triple. The special case inside
  the `Pattern` arm (~:672-688) becomes a `map_err`. A `boolean(id) ->
  Option<bool>` beside `is_true` (~:581-584) tells `false` from `"true"`.
- `number` (~:530-533) reads an `xsd:integer` with the existing
  `shacl::literal::integer` (`src/shacl/literal.rs` ~:114-119, made
  `pub(super)`): `-0` is 0, a count past `u64::MAX` saturates, a negative or
  non-integer value is an `Err`. Call sites: ~:664-665, ~:670-671,
  `Compiler::qualified` ~:879.
- `model.rs` gets `well_formed_list(g, head) -> Option<Vec<u32>>` beside the
  lenient `list` (~:221-247, kept: shape discovery and
  `logical_members_and_cyclic_lists` need it). It is `None` unless the list
  ends at `rdf:nil` with no cycle. `sh:in`, `sh:languageIn`, `sh:and`,
  `sh:or`, `sh:xone` and `sh:ignoredProperties` use it; `Graph::list` is
  `pub` and stays as it is (`tests/w3c_shacl.rs` ~:108 uses it).
- `PathReader::read`: a sequence or `sh:alternativePath` list needs a well
  formed list of two or more members; a path node has exactly one operator.
  Otherwise `Path::Invalid`, which is already a `FailureKind::Path`; the
  message at ~:610-612 names the three new reasons.

**Blocked by:** none. **Status:** done. **Size:** M (about 150 changed
lines; the `Pattern` special case goes).

Files: **`src/shacl/validate.rs`** (`number` ~:530-533, `Compiler::build` ~:645-726, `qualified` ~:879 one call), `src/shacl/model.rs` (~:221-324), **`src/shacl/literal.rs`** (visibility of `integer` only), **`src/shacl/validate/tests.rs`**.

- [ ] Red first, `src/shacl/validate/tests.rs`, each fails on the base: `counts_are_read_as_xsd_integers` beside `a_pattern_that_does_not_compile_is_a_failure` (`sh:maxCount -0` with one value: 1 result, base 0; `sh:minCount 18446744073709551616` with no value: 1 result, base 0; `sh:maxCount 1.0`: one `Constraint` failure, base nothing); `a_list_parameter_that_is_not_a_list_is_a_failure` beside `logical_constraints_use_three_valued_logic` (`sh:languageIn "en"`, `sh:in "a", "b"`, `sh:or ex:A`: 0 results and 3 failures, base 3 violations; `sh:closed true ; sh:ignoredProperties rdf:type`: no `rdf:type` violation); `a_parameter_of_the_wrong_kind_is_a_failure` (`sh:nodeKind sh:NodeShape`, `sh:datatype "xsd:integer"`, `sh:equals "ex:q"`, `sh:lessThan "ex:q"`, `sh:uniqueLang "true"`, `sh:minLength "five"`, `sh:closed "true"`: 7 failures, base 0); `a_malformed_path_is_a_failure_not_a_violation` beside `a_cyclic_path_is_a_failure_that_says_so` (`sh:path (ex:p)`, a cyclic list, two operators on one node: 0 results and one `Path` failure each, base one violation each).
- [ ] `sh:in ()` still makes every value a violation; `sh:uniqueLang false` and `sh:closed false` give no failure.
- [ ] Class test, same file: `malformed_shape_parameters_are_failures_not_results`, a table with one row per parameter of `vocab::PARAMS` and per path form, each with a wrong-kind value: exactly one `Failure`, no result. A parameter added to `PARAMS` without a row fails the test.
- [ ] `src/shacl/model.rs` test beside `a_cyclic_or_too_large_path_is_invalid`; `logical_members_and_cyclic_lists` and `a_cyclic_path_is_read_at_once` (`src/features/shacl_lint.rs`) pass unchanged.
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_shacl`, `test/shacl-validate.test.mjs`, `test/shacl-lint.test.mjs`.
