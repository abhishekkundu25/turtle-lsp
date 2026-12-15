# 13: RDF/XML: the grammar reports what the specification refuses, and keeps what it keeps

**What to build:** spec decision 13. Findings: `A1/S4/S4-2`,
`A1/S4/S4-3`, `A1/S4/S4-4` (with its duplicate `A1/A2/A2-10`),
`B1/S4/S4b-2`. All in `src/rdfxml/grammar.rs`.

- S4-3: `rdf:Description` written as an attribute becomes a property
  attribute (`attrs` ~:1011-1016 refuses `aboutEach`, `aboutEachPrefix`,
  `bagID`, `li`, `RDF` only). One `const NOT_ATTRIBUTES` beside
  `RESERVED_ELEMENTS` (~:576) with the six names; `attrs` and
  `expected::fixes_object` (`src/rdfxml/expected.rs` ~:528-538, which
  repeats the list) both read it.
- S4-4: attributes on `rdf:RDF` are dropped without a word (`start`
  ~:1187-1193). The arm calls the existing `refuse` (~:734-744) for every
  `rdf:` slot and reports each property attribute. **Local choice 11-B:
  an error, as the specification says (recommended; no file of
  `test/corpus` or of the W3C suite has such an attribute); the other
  option is a warning, because an error blocks rename.**
- S4b-2: a comment inside `rdf:parseType="Literal"` is dropped from the
  XML literal, and a processing instruction is written raw. `Scanner`
  gets a three-line accessor for its comment spans
  (`src/rdfxml/xml.rs`, beside `finish` ~:727-730); `read` (~:218-241)
  appends a comment to an open literal in order; `pi` (~:1744-1755)
  writes target, one space, data. No new event kind (it would touch nine
  exhaustive matches).
- S4-2: **Decision D7(a): recommended "follow RDF/XML 1.2".** Text under
  an inherited `its:dir` gets the direction, and `its:dir=""` clears it
  and is no error. `own_dir` (~:1082-1092) tells "no attribute" from
  `""`; `State::Prop::dir` (~:414-421) and the `dir` parameter of
  `text_literal` (~:1693-1709) are deleted; the element's environment
  carries the direction. The case moves from
  `rdf_12_terms_read_as_oxrdfxml_reads_them` to the `oxrdfxml_departures`
  table, and `its:dir=""` joins the module's list of texts oxrdfxml
  rejects (~:30-38). **If the maintainer chooses to stay with oxrdfxml,**
  S4-2 is closed as "by design": the module doc says so in one sentence,
  the pinned test stays, and nothing else of this part is built.

**Blocked by:** PR 06 ticket 01 (the one start-tag scan; it edits
`src/rdfxml/xml.rs` and `src/rdfxml/expected.rs` ~:574-700 first) and
ticket 04 there (`expected.rs`). **Status:** todo. **Size:** M (about 150
lines).

Files: **`src/rdfxml/grammar.rs`** (module doc ~:14-65, ~:414-421, ~:576, ~:975-1032, ~:1082-1092, ~:1187-1243, ~:1339-1343, ~:1464-1479, ~:1626-1647, ~:1693-1755, `read` ~:218-241), `src/rdfxml/expected.rs` (`fixes_object` ~:517-542), **`src/rdfxml/xml.rs`** (one accessor), **`src/rdfxml/grammar/tests.rs`**.

- [ ] Red first, `src/rdfxml/grammar/tests.rs`, each fails on the base: `("Description", "x")` added to the table of `withdrawn_rdf_attributes_are_errors` (one `rdfxml-syntax` error, no triple; base: the triple `rdf:Description "x"`); `attributes_on_rdf_rdf_are_errors` beside it (`rdf:about` and `ex:p` on `rdf:RDF`: 2 errors; base 0); `xml_literals_are_exclusive_canonical_xml` expects `<!-- c -->` in the literal, and `<b>a</b><!-- kept? --><?pi  two  spaces ?><i/>` gives `<b>a</b><!-- kept? --><?pi two  spaces ?><i></i>` (base: no comment, the PI raw); `inherited_its_dir_reaches_text_and_empty_clears_it` beside `rdf_12_terms_read_as_oxrdfxml_reads_them` (`audit2/repro/fable-S4/ws/its-dir.rdf`: `"inherited"@ar--rtl`, `"B"@ar`, no error; base: no direction, and "its:dir must be ltr or rtl").
- [ ] Class test: `every_rdf_name_is_refused_where_the_syntax_refuses_it`: each `rdf:` name of section 6.2.5 (core syntax terms, `Description`, `li`, the old terms) as a property attribute and on `rdf:RDF`, with the expected error or triple. The comment and direction cases are rows of `oxrdfxml_departures`.
- [ ] `rdfxml_w3c_suite`, `corpus_graphs_are_oxrdfxml_graphs` and `oxrdfxml_reads_what_this_parser_reports` pass (the last gets the `rdf:RDF` case if oxrdfxml reads it without an error).
- [ ] Budget: `node bench/perf.mjs --only big-rdfxml` (rows `big-rdfxml-keystroke`, `big-rdfxml-open`) does not move outside the spread.
- [ ] fmt, clippy, lib unit tests, `cargo test --test chaos`, `test/rdfxml-completion.test.mjs`.
