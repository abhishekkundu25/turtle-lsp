# 10: Many short property paths with `FILTER` or `BIND` between them are not "too large"

**What to build:** spec decision 10. Finding: `B1/S2/S2b-3`. The guard
against a property path too long to check counts the `/` and `|` of one
run (`too_complex`, `src/sparql/lexer.rs` ~:943-1047). A run ends at
`.`, `;`, `,`, at a `{` outside a parenthesis, or at the group's `}`. A
`FILTER(…)` or `BIND(…)` between two triples ends nothing, so 2,001 short
paths with a `FILTER` between each, and no `.`, are refused as "more than
2000 steps in one property path". The run also ends at the keyword
`FILTER` or `BIND` outside a parenthesis (one condition at ~:984; the
other keywords are followed by a `{`, which ends it already).

**Blocked by:** none. **Status:** todo. **Size:** S (about 3 lines).

Files: `src/sparql/lexer.rs` (~:984-990), `src/sparql/tests.rs`.

- [ ] Red first: `paths_between_filters_and_binds_are_separate_chains` in `src/sparql/tests.rs` beside `many_short_chains_are_no_long_chain`: 2,100 times `?s ex:a/ex:b ?oI FILTER(?oI != 1)`, the same with `BIND(1 AS ?bI)`, and with `ex:a|ex:b`: no diagnostic. Fails on the base ("too large to check").
- [ ] Class test: a table of every keyword that can stand between two triples (`FILTER`, `BIND`, `OPTIONAL`, `MINUS`, `GRAPH`, `SERVICE`, `VALUES`, a subquery) with 2,100 short paths: none is refused; and one path of 2,001 steps is still refused (`too_complex_names_a_long_chain_for_callers_outside_documents` passes unchanged).
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_sparql`, `test/sparql.test.mjs`, `test/shacl-sparql-lint.test.mjs` (the SHACL lint calls `too_complex`).
