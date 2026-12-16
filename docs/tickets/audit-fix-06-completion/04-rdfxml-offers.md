# 04: RDF/XML offers only what the grammar accepts

**What to build:** spec decision 2, "RDF/XML offers". Findings:
`A1/A2/A2-07`, `A1/A2/A2-09`, `B2/T2/T2-04`, `B1/S4/S4b-5`.

- **One object per property (A2-07).** `tag_attrs`
  (`src/rdfxml/expected.rs` ~:442-491) and the attribute branch of `at`
  (~:313-318) filter by the attributes present only. They also read the
  property's content (`property_content` ~:375: text, a child node, an
  empty body) and offer no attribute that fixes the object
  (`fixes_object` ~:517) when the content already gives one.
- **Triple terms (A2-09).** The attribute branch applies the same
  triple-count rule as the element branch (~:233-243, `makes_a_triple`
  ~:493).
- **Reserved names (T2-04) and `rdf:li` (S4b-5).**
  `completion/rdfxml.rs::fits` (~:796-818) and `elements` (~:314-455) use
  the grammar's own test for a property element name
  (`src/rdfxml/grammar.rs` ~:576-588, ~:1363-1369, made `pub(crate)`; no
  second list), for ranked terms too; a property slot gets `rdf:li` as a
  node slot gets `rdf:Description`.

**Blocked by:** 01 (same file). **Status:** todo. **Size:** M.

Files: **`src/rdfxml/expected.rs`** (~:233-243, ~:313-318, ~:442-545 and tests), **`src/features/completion/rdfxml.rs`** (~:314-455, ~:796-818 and tests), `src/rdfxml/grammar.rs` (visibility of one function), `test/rdfxml-completion.test.mjs`.

- [ ] Red first: `src/rdfxml/expected.rs` test `a_property_with_a_child_or_text_takes_no_object_attribute`, beside `a_property_with_text_or_property_attributes_takes_no_node_element` (~:1145): `<ex:p |><ex:C/></ex:p>` and `<ex:p |>text</ex:p>` offer no `rdf:resource`, `rdf:nodeID`, `rdf:datatype` conflict. Fails on the base.
- [ ] Red first: `an_attribute_never_adds_a_second_triple_to_a_triple_term`, beside `existing_rdf_description_in_parse_type_triple_is_not_retyped` (~:1225).
- [ ] Red first: `src/features/completion/rdfxml.rs` test `reserved_names_are_no_property_elements_and_rdf_li_is_one`: in a property slot no `rdf:RDF`, `rdf:ID`, `rdf:about`, `rdf:Description`…; `rdf:li` is offered. The list of refused names is the grammar's, asserted against literals from the RDF/XML specification, not against the function under test.
- [ ] Each accepted item of the three cases gives a document with no new error (through `features::completion::complete` and `Analysis`).
- [ ] `test/rdfxml-completion.test.mjs`: the A2-07 case over the protocol.
- [ ] fmt, clippy, lib unit tests, `test/rdfxml-completion.test.mjs`, `cargo test --test chaos`, `cargo test --test w3c_conformance`.
