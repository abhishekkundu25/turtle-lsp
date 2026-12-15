# 17: OWL literals: a language that is not used does not break the literal, and `rdf:langString` keeps its language

**What to build:** spec decision 17. Findings: `B1/S6/S6-N1`,
`B1/S6/S6-N2` (with its duplicate `B1/S5/S5b-4`).

- S6-N1: in OWL/XML a typed literal (`datatypeIRI` = `xsd:integer`) under
  an `xml:lang` in error is dropped with its item, although a typed
  literal does not use the language. `Reader::literal_body`
  (`src/owx/reader.rs` ~:1536-1599) sets the taint before it reads the
  datatype (~:1541-1544); it sets it after, and only when the language is
  used (no datatype, `rdf:PlainLiteral` or `rdf:langString`).
- S6-N2: `datatypeIRI` = `rdf:langString` with `xml:lang="en"` gives
  `"the label"^^rdf:langString` (no language, and no such literal exists
  in RDF). `Mapper::literal` (`src/ofn/rdf.rs` ~:825-863) treats
  `rdf:langString` as it treats `rdf:PlainLiteral` when a language is in
  scope. With no language (always so in Functional syntax,
  `"abc"^^rdf:langString`) it is an error at the string and the item
  gives nothing (`plain_literals` ~:867-913). **Local choice 11-C: an
  error (recommended); the other option is OWL API's reading, which
  splits the text at its last `@`.**

**Blocked by:** 16 (lock: `Mapper::literal` and `lang_literal`).
**Status:** todo. **Size:** S (about 30 lines).

Files: **`src/owx/reader.rs`** (`literal_body` ~:1538-1552), **`src/ofn/rdf.rs`** (`literal` ~:825-863, `plain_literals` ~:867-913), `src/owx/annotation_tests.rs`, `src/ofn/rdf_tests.rs`.

- [ ] Red first, each fails on the base: `a_typed_literal_under_a_broken_xml_lang_maps` in `src/owx/annotation_tests.rs` beside `an_xml_lang_that_is_no_language_tag_is_an_error_at_its_value` (the root `xml:lang="x y"` and `<Literal datatypeIRI="…integer">5</Literal>`: `"5"^^xsd:integer` and one error at `x y`; base: the item gives nothing); `a_literal_with_another_datatype_does_not_use_the_language` gets the case `<Literal xml:lang="en" datatypeIRI="…langString">the label</Literal>` → `"the label"@en` (base: `^^rdf:langString`, which the test pins today and no longer expects); beside `an_invalid_plain_literal_is_an_error_and_gives_nothing` (`src/ofn/rdf_tests.rs`): `AnnotationAssertion(rdfs:label :A "abc"^^rdf:langString)` is one error and no triple (base: no diagnostic).
- [ ] Class test in `src/owx/annotation_tests.rs`: a table over language (none, good, broken) and datatype (none, `rdf:PlainLiteral`, `rdf:langString`, `xsd:integer`): the mapped literal or the one error.
- [ ] fmt, clippy, lib unit tests, `cargo test --test owx_oracle`, `cargo test --test ofn_oracle`, `test/owx-editor.test.mjs`.
