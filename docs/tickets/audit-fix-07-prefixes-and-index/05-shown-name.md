# 05: Two different IRIs are never shown as one name

**What to build:** spec decision 3. Finding: `A1/A1/A1-07`. `hover::short`
(`src/features/hover.rs` ~:258-269) writes an IRI with the given prefixes,
else with the prefix of its well-known vocabulary. When the given prefixes
bind that same name to another namespace, the two IRIs `schema:name` (the
user's) and `schema:name` (the vocabulary's) are shown alike in query
results, SPARQL hover, the hierarchy and the graph. The vocabulary's prefix
is used only when `prefixes` does not bind that name to another namespace;
else the IRI is written `<…>`. The callers (`src/query/render.rs` ~:29-37,
`src/sparql/features/display.rs` ~:64, `src/features/hierarchy.rs` ~:132,
`src/extensions/graph.rs` ~:462) do not change.

**Blocked by:** none. **Status:** done. **Size:** S (under 10 lines).

Files: `src/features/hover.rs` (~:258-269 and tests), `test/query-request.test.mjs`.

- [ ] Red first: `src/features/hover.rs` test `a_shadowed_vocabulary_prefix_is_not_used` (`prefixes = {schema: http://example.org/s/}`; `short("http://schema.org/name")` is `<http://schema.org/name>`, `short("http://example.org/s/name")` is `schema:name`). Fails on the base (both `schema:name`).
- [ ] Red first: `test/query-request.test.mjs` "a result shows two IRIs under a shadowed prefix apart" (a `turtle/query` whose rows hold both IRIs).
- [ ] With no shadowing the vocabulary fallback still applies (`rdfs:label` with no prefixes).
- [ ] fmt, clippy, lib unit tests, `test/query-request.test.mjs`, `test/query-cli.test.mjs`, `test/display.test.mjs`, `test/graph.test.mjs`.
