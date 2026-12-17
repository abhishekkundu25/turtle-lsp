# 13: A triple with an undeclared prefix describes nothing

**What to build:** spec decision 7, "Unresolved triples". Finding:
`A1/A1/A1-16`. For a name with an undeclared prefix the parser stores the
raw spelling as the IRI and marks the triple unresolved
(`src/syntax/parser.rs` ~:1809-1840, `flagged_iri`).
`Analysis::with_document` (`src/analysis.rs` ~:327-393) still feeds such
triples to the label, type and superclass indexes, so `urn:x rdfs:label
"L"` written as `urn:x` with `urn` undeclared labels the real IRI `urn:x`.
The indexes skip unresolved triples, as the graph does
(`src/rdf/graph.rs` ~:299-307).

**Blocked by:** none. **Status:** done. **Size:** S.

Files: `src/analysis.rs` (~:372-393 and one test).

- [ ] Red first: `src/analysis.rs` test `an_unresolved_triple_feeds_no_index` (the A1-16 input of `SP/audit2/astra/A1.md`: after it, `label`, `types` and the superclasses of the absolute IRI are empty). Fails on the base.
- [ ] Red first: `test/display.test.mjs` "hover on an IRI shows no label taken from an undeclared name".
- [ ] The `undeclared-prefix` diagnostic and its fix are unchanged (`test/cli.test.mjs`, `test/unknown-term.test.mjs` pass unchanged); `turtle_lsp::oracle` still agrees (`cargo test --test chaos`).
- [ ] fmt, clippy, lib unit tests, `test/display.test.mjs`, `test/knowledge.test.mjs`.
