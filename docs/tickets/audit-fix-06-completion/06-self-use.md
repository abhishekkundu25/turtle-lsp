# 06: The reference being typed is not a candidate

**What to build:** spec decision 4. Findings: `A1/S6/S6-4`, `B1/S4/S4b-4`
(with its duplicate `A1/S4/S4-7`). The knowledge index holds what the
parse of the open document reads at the cursor, so the half-typed IRI, or
the document base for an empty value, comes back as a term. One filter in
`src/features/completion.rs`, in `finish` (~:642-682), which the Turtle,
SPARQL, RDF/XML, OWL/XML and OWL Functional lists all go through: a
candidate whose IRI is the IRI of the reference that holds the cursor is
dropped unless the knowledge describes that IRI somewhere else (another
statement of this document, another source, a bundled vocabulary).
`completion/rdfxml.rs::iris` (~:579-668) and `elements` (~:314), and
`completion/owx.rs::iri` (~:265-333), pass the reference at the cursor; the
filter is not repeated in each.

**Blocked by:** none. **Status:** done. **Size:** S.

Files: **`src/features/completion.rs`** (`finish` ~:642-682 and one test; tickets 07 and 08 and PR 07 edit other functions), **`src/features/completion/rdfxml.rs`** (the two call sites), **`src/features/completion/owx.rs`** (one call site), `test/rdfxml-completion.test.mjs`.

- [ ] Red first: `src/features/completion/rdfxml.rs` test `the_value_being_typed_is_not_offered`: `rdf:resource="http://example.org/Purch|"` in a document that describes `http://example.org/Purchase` offers `Purchase` and not `http://example.org/Purch`. Fails on the base (the typed IRI is first).
- [ ] Red first: `an_empty_about_does_not_offer_the_document` (`rdf:about="|"`).
- [ ] Red first: the Turtle twin in `src/features/completion.rs` tests (`ex:s ex:p ex:Purch|` where `ex:Purch` is used nowhere else and `ex:Purchase` is described: `ex:Purch` is not offered) and the OWL/XML twin in `src/features/completion/owx.rs` tests (`IRI="http://example.org/Purch|"`).
- [ ] A term that the cursor's reference names and another statement describes is still offered.
- [ ] fmt, clippy, lib unit tests, `test/rdfxml-completion.test.mjs`, `test/completion-ranking.test.mjs`, `cargo test --test chaos`.
