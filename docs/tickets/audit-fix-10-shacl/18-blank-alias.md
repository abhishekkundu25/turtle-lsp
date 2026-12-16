# 18: The SHACL blank-node alias exists only in SHACL queries

**What to build:** spec decision 18. Finding: `A1/A1/A1-01`.
`rdf::dataset::Index::internal` (`src/rdf/dataset.rs` ~:64-86) reads every
IRI that starts with `urn:x-shacl:blank:` as a blank node, for every
caller. An ordinary query (`query::run`, `src/query/mod.rs` ~:315) then
matches a blank node through such an IRI, and a real IRI in that namespace
matches nothing. `Index` gets a flag, off in `Index::new` and set by a
builder `with_blank_alias`; only the SHACL run turns it on
(`src/shacl/validate.rs` ~:2129). With the flag on, a label that is not a
blank node number falls through to the ordinary IRI lookup.
`src/query/mod.rs` is not edited.

**Blocked by:** none. **Status:** todo. **Size:** S (about 15 lines).

Files: `src/rdf/dataset.rs` (~:34-86), **`src/shacl/validate.rs`** (~:2129, one line), `src/query/tests.rs`.

- [ ] Red first: `an_iri_in_the_shacl_blank_namespace_is_an_ordinary_iri` in `src/query/tests.rs` beside `ask_true_and_false`: over `[] <urn:p> 1 . <urn:x-shacl:blank:real> <urn:q> 2 .`, `ASK { <urn:x-shacl:blank:real> <urn:q> 2 }` is true (base false), and `ASK { <urn:x-shacl:blank:gN> <urn:p> 1 }` is false for N in 0..4 (base: true for the blank node's number). Fails on the base.
- [ ] Class test, same file: `the_shacl_namespace_is_no_special_case_in_a_query`: for the query fixtures, renaming every `urn:x-shacl:blank:` IRI in data and query to `urn:other:` gives the same answers.
- [ ] The SHACL-SPARQL tests that bind a blank focus node pass unchanged (`cargo test --test w3c_shacl`, `test/shacl-sparql.test.mjs`).
- [ ] fmt, clippy, lib unit tests, `cargo test --test query_budget`.
