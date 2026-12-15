# 19: SHACL-SPARQL rows and targets: nothing is dropped without a word

**What to build:** spec decision 19. Findings: `A1/A4/A4-04`,
`B1/S7/B1-S7-7`, `A1/A4/A4-10`, `A1/S7/S7-14`, all in `Run::sparql`
(`src/shacl/validate.rs` ~:1583-1741) and `Run::sparql_target`
(~:1796-1844).

- A4-04: a row is a failure when `?failure` is the boolean true; today
  the string `"true"` counts too (~:1668). The datatype is checked.
  **Local choice 10-G: `"1"^^xsd:boolean` counts as true (recommended; it
  is the same value).**
- B1-S7-7: a `?value` the query computed (a count, `UCASE(...)`) is not a
  term of the graph, so the result loses it and two results merge into one
  with a message that starts with a space. `ValidationResult` (~:63-86)
  gets an added field for a computed value (the `pub` field `value` keeps
  its type; `tests/w3c_shacl.rs` reads it); `component_message`
  (`src/features/shacl_validate.rs` ~:970-1029) writes it with the writer
  of ticket 15, and `result_key` (~:381-423) includes it.
- A4-10: a SPARQL target row whose `?this` is not in the data graph is
  dropped (~:1824). **Local choice 10-C: recommended "one failure that
  says how many nodes are not in the data graph and are not validated".**
  Validating a node the graph does not hold needs graph ids for computed
  terms (L): a follow-up, not this ticket.
- S7-14: a `sh:target` whose node has no `sh:select` of its own (a SPARQL
  target type) selects nothing and says nothing (~:1805). It is a failure
  on the `sh:target` triple; `focus_nodes` (~:1888-1890) passes the triple.

**Blocked by:** 15 (the writer), 02 (lock: `focus_nodes`). **Status:**
todo. **Size:** M (about 90 lines).

Files: **`src/shacl/validate.rs`** (`ValidationResult` ~:63-86 and the literal at ~:1335, `Run::sparql` ~:1617-1675, `sparql_target` ~:1796-1844, `focus_nodes` ~:1888-1890), **`src/features/shacl_validate.rs`** (`result_key` ~:381-423, `component_message` ~:970-1029), **`src/shacl/validate/tests.rs`**.

- [ ] Red first, `src/shacl/validate/tests.rs`, each fails on the base: `a_string_true_in_failure_is_a_result_not_a_failure` beside `a_failure_row_in_a_nested_check_does_not_hide_a_later_violation` (`BIND("true" AS ?failure)`: 1 result, 0 failures; base 0 and 1); `a_target_absent_from_the_data_is_not_dropped_silently` beside `sparql_target` (`BIND(<urn:missing> AS ?this)`: one failure; base nothing; with a triple that mentions `<urn:missing>`: 1 result); `a_target_without_a_query_is_a_failure` (the input of `audit2/repro/fable-S7/t15`: one failure on the `sh:target` triple; base nothing).
- [ ] Red first: `a_computed_sparql_value_is_named_in_the_message` in `src/features/shacl_validate.rs` tests beside `severity_paths_and_skips`: `(COUNT(?x) AS ?value)` and `BIND(UCASE(?n) AS ?value)` give two diagnostics, `3 (ex:a) violates …` and `"ALICE" (ex:a) violates …`. Fails on the base (one diagnostic, `" (ex:a) violates …"`).
- [ ] Class test: a table over `?failure` bindings (`true`, `"true"`, `"1"^^xsd:boolean`, `false`, `1`), and `mentioning_a_computed_term_elsewhere_changes_no_result` (adding an unrelated triple that holds the computed `?this` or `?value` term can turn the failure into a result, and changes nothing else).
- [ ] The failure of S7-14 is shown once with datasets, not once per dataset.
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_shacl`, `test/shacl-sparql.test.mjs`.
