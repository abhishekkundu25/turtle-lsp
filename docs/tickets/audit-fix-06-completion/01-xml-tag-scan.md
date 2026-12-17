# 01: One start-tag scan for the XML cursor

**What to build:** spec decision 1. An attribute accepted right after a
closing quote is written with a space before it, in RDF/XML and OWL/XML,
and the three hand-written start-tag scans become one. Findings:
`A1/S6/S6-1` (with its duplicate `A1/A2/A2-08`). `src/rdfxml/xml.rs` gets
one `pub(crate)` function beside `Scanner` (~:312-460) that scans a start
tag's attributes from the end of its name: per attribute the name span, the
value span and the white space before it, and how the tag ends (`>`, `/>`,
cut by `<` or the end of the text). Callers move to it and the copies are
deleted in this ticket: `cursor::scan_start_tag`
(`src/rdfxml/xml/cursor.rs` ~:455-503) and the loop of `attr_name_at`
(~:263-300); `expected::scan_tag` (`src/rdfxml/expected.rs` ~:574-637, used
by `end_tags` ~:639); `owx::expected::attribute` (`src/owx/expected.rs`
~:783-812, used by `declarable` and `all_declared` ~:718-782).
`attr_name_at` reports a place for a new name only when white space stands
before the cursor (`offset > ws_start`, today `>=` at ~:277).

**Blocked by:** none. **Status:** done. **Size:** M (about 80 new lines,
about 150 deleted).

Files: **`src/rdfxml/xml.rs`** (one new function and its tests), **`src/rdfxml/xml/cursor.rs`** (~:263-300, ~:455-503), **`src/rdfxml/expected.rs`** (~:574-700), **`src/owx/expected.rs`** (~:718-812), `test/rdfxml-completion.test.mjs`, `test/owx-completion.test.mjs`.

- [ ] Red first: `test/rdfxml-completion.test.mjs` "an attribute accepted right after a closing quote keeps the tag well formed" (`<ex:C rdf:about="x"|>`: either no attribute item, or an item whose edit starts with a space; the accepted text parses with no new error). Fails on the base: `rdf:about="x"rdf:type=""`.
- [ ] Red first: the OWL/XML twin in `test/owx-completion.test.mjs`, under the same title (`<Class IRI="#A"|/>`).
- [ ] `src/rdfxml/xml/cursor.rs` test beside `attribute_names_and_end_tags` (~:815): the cursor at the start of a white-space run is `At::Name`'s neighbour, not a new attribute name.
- [ ] The tests of the three deleted copies (in `cursor.rs`, `rdfxml/expected.rs`, `owx/expected.rs`) pass on the one function, moved beside it; an input on which a copy and the scanner disagreed is listed in the README's Departures with the reading now taken.
- [ ] `grep -n "fn scan_start_tag\|fn scan_tag\|fn attribute<" src/rdfxml src/owx` finds nothing.
- [ ] fmt, clippy, lib unit tests, `test/rdfxml-completion.test.mjs`, `test/owx-completion.test.mjs`, `cargo test --test chaos`, `cargo test --test owx_oracle`.
