# 09: Vendored spargebra: blank node labels per pattern, and `GROUP BY (?v AS ?alias)`

**What to build:** spec decision 9. Findings: `A1/S2/S2-5`,
`B1/S2/S2b-1`, `B1/S2/S2b-2`. Three faults of the vendored parser
(`vendor/spargebra/src/parser.rs`, spargebra 0.4.7), fixed as patches.

- S2-5: rule `GroupClause` (~:1255-1267) drops the alias when the grouped
  expression is a variable, so `GROUP BY (?s AS ?g)` is "a variable that
  is unbound". When an alias is written, the pair goes to the projections
  and the group is by the alias.
- S2b-1: the parser runs two times on an error; the label sets are never
  cleared for a query (`refuel` ~:1100 resets only the visit count), so
  in the second pass the first `_:b` fails as "already used" and every
  syntax error of a query with a label reads "expected <unreported>".
  `refuel` clears both sets, as `Update_clear` (~:1310-1313) does; and
  `locate` (`src/sparql/validate.rs` ~:162-166) reads `<unreported>` as
  "no expected list".
- S2b-2: `GroupGraphPattern_clear` (~:1514-1518) closes the label scope
  at every brace, also at the braces of `EXISTS` inside a `FILTER`, which
  do not end the pattern around them; a label before and after
  `FILTER EXISTS { }` is a false error. `ExistsFunc` and `NotExistsFunc`
  (~:2383-2385) save the open pattern's labels before the group and
  restore them after it.

Recorded as the repo records a vendor patch: the source, one new file
`vendor/spargebra/blank-node-scopes.patch` and one
`group-alias.patch` (diffs in oxigraph's layout, after
`keyword-boundary.patch`), `vendor/spargebra/PATCH.md` (the count "five
patches" and a section each: what, why, the tests), and the spargebra row
of `CRATES` in `tools/check-vendor.sh` (~:15-16). `Cargo.toml` does not
change. PATCH.md's review rule holds: no new action can fail after it
consumed input.

**Blocked by:** none. **Status:** todo. **Size:** S (about 35 source
lines, plus the patch records).

Files: **`vendor/spargebra/src/parser.rs`** (~:1100, ~:1255-1267, ~:2383-2385), `vendor/spargebra/blank-node-scopes.patch` (new), `vendor/spargebra/group-alias.patch` (new), **`vendor/spargebra/PATCH.md`**, **`tools/check-vendor.sh`** (~:15-16), **`src/sparql/validate.rs`** (`locate` ~:162-166), **`src/sparql/tests.rs`**, **`src/query/tests.rs`**, `tests/w3c_sparql.rs`.

- [ ] Red first, each fails on the base: `group_by_a_variable_as_an_alias_binds_the_alias` in `src/query/tests.rs` beside `select_with_aggregates` (`SELECT ?g WHERE { ?s ?p ?o } GROUP BY (?s AS ?g)`: one row per subject; base: a syntax error); in `src/sparql/tests.rs` beside `a_blank_node_shared_by_two_data_blocks_is_marked`: `a_blank_node_label_does_not_hide_the_expected_tokens` (`ASK { _:b <urn:p> 1 . ?s <urn:q> }` has the message of the same query with `[]`; base: "expected <unreported>") and `a_blank_node_label_on_both_sides_of_filter_exists_is_one_pattern` (`ASK { _:b <urn:p> ?x FILTER EXISTS { ?x <urn:q> 1 } _:b <urn:q> 2 }`: no diagnostic; a label inside the `EXISTS` group and outside it is still an error).
- [ ] Class tests: a table of every `GroupCondition` form (a variable, `(?v AS ?a)`, `(expr AS ?a)`, a built-in call, a function call): each parses and the alias is in scope; and the DAWG `syntax-sparql4` blank-label tests (`syn-blabel-cross-*`) are added to the syntax suite of `tests/w3c_sparql.rs`.
- [ ] `tools/check-vendor.sh` passes (it downloads the crate: run it where the network is allowed, as CI's audit job does); `parsed_queries_match_the_golden_record` passes unchanged.
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_sparql`, `cargo test --test w3c_sparql_eval`, `cargo test --test query_cancel`, `test/sparql.test.mjs`.
