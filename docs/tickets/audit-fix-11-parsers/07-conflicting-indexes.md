# 07: Two different `@index` values for one node are an error

**What to build:** spec decision 7. Finding: `A1/A2/A2-17`. JSON-LD says
a node with two different `@index` values is a "conflicting indexes"
error. Expansion checks that `@index` is a string and keeps nothing
(`src/jsonld/expand.rs`, `keyword` ~:919-928), and an index container
gives each item an index that is dropped too (`index_map` ~:1183). So
`check` accepts the document. `Map` (~:289-303) and `NodeObject`
(~:110-127) keep the index value and its span; `Rdf::node`
(`src/jsonld/to_rdf.rs` ~:251-352) keeps the first index per (graph,
subject) and reports one `jsonld-context` error "conflicting indexes" at
the second value. `@index` still makes no triple.

**Blocked by:** 05 (lock: `keyword`); runs beside 06 (separate hunks).
Builds on PR 07 (its ticket 11 edits `to_rdf.rs` ~:102-128 and
~:323-343). **Status:** todo. **Size:** S (about 60 lines).

Files: **`src/jsonld/expand.rs`** (~:110-127, ~:289-303, ~:919-928, ~:1183, `finish` ~:1329), `src/jsonld/to_rdf.rs` (`Rdf` ~:143-155, `node` ~:251-352), **`src/jsonld/mod.rs`** (tests), `tests/w3c_jsonld.rs`.

- [ ] Red first: `conflicting_indexes_for_one_node_are_an_error` in `src/jsonld/mod.rs` tests beside `expansion_errors_carry_the_w3c_code`: `[{"@id":"urn:s","@index":"a","urn:p":1},{"@id":"urn:s","@index":"b","urn:p":2}]` gives one error on the second `@index` value; the same index two times gives none; two nodes with different indexes give none. Fails on the base (0 errors).
- [ ] The same through an index container (`"@container": "@index"` with one node under two keys).
- [ ] Class test: `tests/w3c_jsonld.rs` runs the W3C flatten tests that expect an error code (the "conflicting indexes" test is one of them; the vendored expand and toRdf suites have none), checking only the error code.
- [ ] The errors of a document keep their order by position (the first error path in `to_rdf`).
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_jsonld`, `test/jsonld.test.mjs`.
