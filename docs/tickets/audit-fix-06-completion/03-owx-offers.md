# 03: OWL/XML offers what the reader accepts, and declares prefixes outside entities

**What to build:** spec decision 2, "OWL/XML offers". Findings:
`A1/A3/A3-1` (with its duplicates `A1/S6/S6-3`, `B1/S6/S6-K2`,
`B2/T2/T2-05`), `B2/T2/T2-16`, `A1/A3/A3-11`, `B1/S6/S6-N4`.

- **One text run (A3-1).** The `At::Text` arm of `owx::expected::at`
  (`src/owx/expected.rs` ~:212-234) checks that the run is the first one.
  It also returns `None` unless the run ends at the element's end tag: a
  comment, a processing instruction or a CDATA section after it continues
  the IRI the reader joins (`src/owx/reader.rs` ~:723-760).
- **`versionIRI` (T2-16).** `ontology_attrs` (~:290-295) offers
  `versionIRI` only when the tag has `ontologyIRI`, as the reader requires
  (`reader.rs` ~:1774-1782).
- **Where a `<Prefix>` goes (A3-11, S6-N4).** `declare` (~:670-706) takes
  the end of the last parsed prefix. When that prefix came from an entity
  reference (its span is the reference's), the new element goes before the
  reference; when only white space and one comment follow it on its line,
  after that comment.

**Blocked by:** 01 (same file). **Status:** todo. **Size:** S.

Files: **`src/owx/expected.rs`** (~:212-234, ~:290-295, ~:670-706 and tests), `src/features/completion/owx.rs` (tests only), `test/owx-completion.test.mjs`.

- [ ] Red first: `src/features/completion/owx.rs` test `no_whole_value_item_where_markup_splits_the_iri_text`: `<IRI>http://example.org/|<!-- c -->Tail</IRI>`, the same with `<![CDATA[Tail]]>` and with a processing instruction: no item. Fails on the base (an item that leaves `Tail`).
- [ ] Red first: `src/owx/expected.rs` test `version_iri_needs_an_ontology_iri`, beside `ontology_children_respect_elements_after_the_cursor` (~:1274).
- [ ] Red first: `a_prefix_is_declared_outside_an_entity_and_after_a_trailing_comment`, beside `a_prefix_is_declared_after_the_others_or_first_in_the_ontology` (~:1360): the two triggers of `SP/audit2/astra/A3.md` (A3-11) and `SP/audit3/batch1/S6.md` (S6-N4); the edited document reads with the new prefix declared once and no new error.
- [ ] `test/owx-completion.test.mjs`: the split-text case over the protocol.
- [ ] fmt, clippy, lib unit tests, `test/owx-completion.test.mjs`, `cargo test --test chaos`, `cargo test --test owx_oracle`.
