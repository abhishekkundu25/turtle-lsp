# 02: XML IRI values are matched as the reader reads them

**What to build:** spec decision 2, "Typed value". IRIs are offered when
the typed value holds an XML escape, and when it is a relative reference,
in RDF/XML and OWL/XML. Findings: `A1/S4/S4-6`, `B1/S6/S6-K1`,
`A1/S6/S6-2`, `B1/S4/S4b-3`. One `pub(super)` helper in
`src/features/completion/rdfxml.rs`: the typed text decoded as the scanner
decodes a value (character and entity references expanded), cut at the
cursor; a relative reference resolved against the base in scope; the
candidates matched on the result; each offer written as the typed text plus
the rest of the candidate after the resolved typed text, escaped for the
value's quote. `matcher` (~:684-692) is deleted; `values` and `iris`
(~:461-668) and `completion/owx.rs::{iri, full}` (~:265-380) call the
helper. `rdfxml::expected::Expected` (`src/rdfxml/expected.rs` ~:40-62,
filled in `at` ~:153) and the OWL/XML `Expected::Iri`
(`src/owx/expected.rs` ~:61-88, filled in `at` ~:111-250) carry the base in
scope at the cursor (the `xml:base` chain, else the document's URL).

**Blocked by:** 01 (same two `expected` files), 06 (same functions in
`completion/rdfxml.rs` and `completion/owx.rs`). **Status:** done.
**Size:** M.

Files: **`src/features/completion/rdfxml.rs`** (~:461-692), **`src/features/completion/owx.rs`** (~:265-380), **`src/rdfxml/expected.rs`** (~:40-62 and the value arm of `at`), **`src/owx/expected.rs`** (~:61-88 and the value arms of `at`), `test/rdfxml-completion.test.mjs`, `test/owx-completion.test.mjs`.

- [ ] Red first: `src/features/completion/rdfxml.rs` test `a_typed_value_with_an_escape_still_matches`, beside `a_value_with_an_entity_keeps_it` (~:1292): `rdf:resource="http://example.org/a&amp;b|"` offers `http://example.org/a&b…` terms, written with `&amp;`. Fails on the base (no items).
- [ ] Red first: `a_relative_reference_is_completed_relative` (`rdf:about="#Pu|"` in a document that describes `…#Purchase`: the item writes `#Purchase`); the same for `rdf:resource`, `rdf:type` values and `rdf:datatype`.
- [ ] Red first: the OWL/XML twins in `src/features/completion/owx.rs` tests (`IRI="#Pu|"`, `<IRI>#Pu|</IRI>`, an escape in `IRI="…"`), beside `an_iri_element_s_text_only_after_its_start_tag` (~:1443).
- [ ] An `xml:base` on an ancestor is the base used; with none, the document URL.
- [ ] `timing_a_long_typed_value_is_cut_once` (~:2353) passes unchanged.
- [ ] Protocol: one case each in `test/rdfxml-completion.test.mjs` and `test/owx-completion.test.mjs`.
- [ ] fmt, clippy, lib unit tests, the two Node files, `cargo test --test chaos`.
