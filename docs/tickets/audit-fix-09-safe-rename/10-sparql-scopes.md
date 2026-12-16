# 10: SPARQL scopes and IRIs as the evaluator has them

**What to build:** Track X. Findings: `A1/A1/A1-04`, `A1/A1/A1-12`. In
`src/sparql/structure.rs`:

- **A1-04.** `resolve_scopes` (~:1865-1881) and `projects` (~:397-404)
  treat `SELECT *` as exporting every variable the subquery mentions.
  SPARQL exports the in-scope variables only: a name that occurs only
  inside `MINUS`, `FILTER` or `EXISTS` of the subquery is private. Both
  checks use the in-scope set, so `rename_var`
  (`src/sparql/features/rename.rs` ~:119-162, read only) no longer edits a
  private `?x`.
- **A1-12.** `resolve` (~:648-660) resolves an absolute IRI with oxiri
  0.3.1, which removes dot segments; the evaluator's parser
  (`src/query/mod.rs` ~:439-458, through spargebra and oxiri 0.2.11) keeps
  them. Rename and references then merge `<http://e/a/../b>` and
  `<http://e/b>` while a query treats them as two IRIs. `resolve` resolves
  as the evaluator's parser does. First choice: call the same function, so
  the two cannot differ. If that needs a change in `vendor/spargebra`
  (PR 11's area), this ticket takes the other route: `resolve` keeps the
  dot segments of an absolute IRI, and the differential test below holds
  the two together until PR 11.

**Blocked by:** 01a (the oracle harness). **Status:** done. **Size:** M.

Files: `src/sparql/structure.rs` (~:397-404, ~:648-660, ~:1865-1881 and tests), `src/sparql/tests.rs`, `test/sparql-rename.test.mjs` (run only; ticket 09 edits it).

- [ ] Red first: `src/sparql/tests.rs` (or `structure.rs` tests) `a_select_star_does_not_export_a_minus_only_variable` (`SELECT * { ?s ?p ?x { SELECT * { ?s ?q ?y MINUS { ?s ?r ?x } } } }`: renaming the outer `?x` leaves the inner one). Fails on the base. The FILTER and EXISTS twins.
- [ ] A variable that the subquery's pattern binds is still exported and renamed together.
- [ ] Red first: differential test `structure_and_evaluator_resolve_iris_alike`: a table of queries with dot segments, a `BASE`, relative references and percent-encoding; each IRI the structure records equals the IRI `query::parse` gives the algebra. Fails on the base for the dot-segment rows.
- [ ] `tests/rename_oracle.rs`: the A1-12 case (two IRIs that differ only in dot segments: renaming one leaves the other; a `turtle/query` before and after returns the same rows under `old ↦ new`).
- [ ] fmt, clippy, lib unit tests, `test/sparql-rename.test.mjs`, `test/sparql.test.mjs`, `cargo test --test w3c_sparql`, `cargo test --test chaos`.
