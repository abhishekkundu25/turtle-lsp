# 20: An embedded query's prefixes: the declared ones win, and are found by subject

**What to build:** spec decision 20. Findings: `A1/A1/A1-08`,
`B2/T4/b2-T4-6`, both in `src/features/embedded.rs`.

- A1-08: when one `sh:prefixes` source cannot be read,
  `Queries::prefixes` (~:229-252) adds every `@prefix` of the file after
  the SHACL declarations, and the last one wins: hover on `e:p` shows the
  file's namespace, not the declared one, and a `@prefix` written after
  the query counts. The order becomes: the Turtle scope at the literal
  (`features::prefixes::Scope::at`, `src/features/prefixes.rs` ~:34)
  first, then the SHACL declarations. `prefixes` takes the literal's
  offset; its second caller is `src/features/shacl_lint/sparql.rs` ~:71.
- b2-T4-6: `declarations_in` (~:125-157) scans all triples for each
  distinct `sh:prefixes` node and again for each part, so highlighting N
  queries with their own prefix nodes is quadratic. The by-subject
  `embedded::Index` (~:86-113) exists and `prefixes` builds it (~:233);
  `declarations_in` takes it, and an index of another document is built
  once per request, only when a query asks. Both full scans are deleted.

**Blocked by:** 17 (lock: `shacl_lint/sparql.rs`). **Status:** done.
**Size:** M (about 90 lines).

Files: `src/features/embedded.rs` (~:125-289), **`src/features/shacl_lint/sparql.rs`** (~:71, one call), `test/shacl-sparql-editor.test.mjs`.

- [ ] Red first: `test/shacl-sparql-editor.test.mjs`, "hover in an embedded query uses the declared prefix": `@prefix e: <urn:file:> . <urn:P> sh:declare [ sh:prefix "e" ; sh:namespace "urn:declared:" ] . <urn:S> sh:prefixes <urn:P>, <urn:missing> ; sh:select "SELECT ?s WHERE { ?s e:p ?o }" .`: hover on `e:p` shows `urn:declared:p` (base `urn:file:p`); with only `<urn:missing>` and a second `@prefix e: <urn:last:>` after the query, it shows the first namespace (base `urn:last:`). Fails on the base.
- [ ] Red first: `timing_semantic_tokens_of_queries_with_their_own_prefix_nodes_scale_linearly` in `src/features/embedded.rs` tests beside `timing_semantic_tokens_of_a_long_query`: N queries each with its own `sh:prefixes` node, N = 1,000 and 2,000, one warm call each, `t(2N) <= 2.2 * t(N)`; a second size with the declarations in another document. Fails on the base (about 3.9x).
- [ ] Class test: a table over the source sets (declared; declared and missing; missing only; a later `@prefix`) with the expected namespace.
- [ ] `a_request_outside_a_query_makes_no_pass_over_the_triples` passes unchanged.
- [ ] Budget: `node bench/perf.mjs --only requests-100k` (rows `embedded-completion-100k`, `hover-100k`) does not move outside the spread.
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone, `test/shacl-sparql-editor.test.mjs`.
