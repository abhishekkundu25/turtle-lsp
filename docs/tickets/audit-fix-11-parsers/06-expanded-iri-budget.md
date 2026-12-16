# 06: The IRIs a JSON-LD parse makes are charged to a budget

**What to build:** spec decision 6. Finding: `A1/A2/A2-14` (high). A
160 KB document with 8,000 compact IRIs under one 8 KiB namespace makes
8,000 full strings two times (the expansion cache,
`src/jsonld/expand.rs`, `expand_kind` ~:396-429, and the IRI interner in
`src/jsonld/to_rdf.rs`, `Rdf::iri` ~:168-190): 158 MB of resident memory.
RDF/XML and OWL have a budget for this (`text.len() * 16 + 1 MiB`, one
error once; `src/rdfxml/grammar.rs`, `intern` ~:842-866); JSON-LD has
none. `Expander` (~:305-323) gets the same budget, with the constants of
ticket 01, charged where the string is made: at the cache miss and in the
document-relative branch of `expand_kind`. Charging only at the interner,
as the plan says, would not bound the expansion strings, which are alive
at the same time. Past the budget the value is dropped with one
`jsonld-context` error for the document, and it must not take the
"mapped to null" path of ticket 05.

**Blocked by:** 01 (constants, counter), 05 (the same `None` path).
**Status:** todo. **Size:** S (about 80 lines).

Files: **`src/jsonld/expand.rs`** (`Expander` ~:305-323, `expand_kind` ~:396-429), **`src/jsonld/mod.rs`** (tests).

- [ ] Red first: `expanded_iris_a_parse_makes_are_bounded` in `src/jsonld/mod.rs` tests beside `what_json_ld_drops_is_recorded`, in the shape of `the_iris_a_parse_makes_are_bounded` (`src/rdfxml/grammar/tests.rs`): `{"@context":{"ex":"http://example.org/<unique>/<8 KiB>/"},"urn:p":[{"@id":"ex:00000"}, … 20,000 ids]}`: the IRI bytes the parse keeps are at most `text * 16 + 1 MiB`, and there is exactly one error. Fails on the base (every IRI is kept, no error).
- [ ] Class test: the allocated bytes of that parse (counter of ticket 01) at N and 2N ids grow at most 2.2x; and a document under the budget (the bench's `jsonld-people` data) gets no error and the same triples as on the base.
- [ ] Budget, pass or fail: the audit's input (N = 8,000) run through `turtle-lsp check` has a peak resident memory under 64 bytes per input byte plus 16 MiB (measured once by hand with `/usr/bin/time -l`, recorded in the README; today 158 MB for 160 KB).
- [ ] `cargo test --test w3c_jsonld`, `cargo test --test jsonld_budget` and `cargo test --test memory_growth` pass.
- [ ] fmt, clippy, lib unit tests.
