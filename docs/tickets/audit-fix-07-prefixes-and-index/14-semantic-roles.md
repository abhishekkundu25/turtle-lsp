# 14: Quoted triples and JSON-LD value objects keep their roles for colour

**What to build:** spec decision 7, "Roles". Findings: `B2/T4/b2-T4-9`,
`B1/S1/b1-S1-2`.

- **b2-T4-9.** Inside `<< … >>` and `<<( … )>>` the parser records every
  reference with `Role::Quoted` (`src/syntax/parser.rs` ~:1343-1350
  `P::verb`, ~:1384-1395 `P::object`, ~:1507-1511 `P::rdf_literal`), so
  `semantic::raw_tokens` (`src/features/semantic.rs` ~:106-201) colours
  the predicate, the datatype and the class as individuals, and `facts`
  (~:348-353) sees only outer triples. The reference keeps its grammatical
  role beside the fact that it is quoted (the smallest form that fits
  `Role`: an inner role on the `Quoted` case, or a flag on `Ref`). Display
  reads the inner role; nothing treats a quoted triple as an assertion.
  The README (~:1697-1705) states the token types; it is checked, not
  changed.
- **b1-S1-2.** `jsonld_tokens` (~:212-246) uses only `c.mods` of what
  `classify_iri` returns and colours every `UseRole::Type` as a class. It
  uses `c.ty` when known, so the `@type` of a value object is a datatype.

**Blocked by:** none. **Status:** done. **Size:** M (the `Role` change
reaches every `match` on it; the compiler lists them).

Files: `src/syntax/parser.rs` (~:1343-1350, ~:1384-1395, ~:1507-1511), `src/syntax/mod.rs` (`Role`), `src/features/semantic.rs` (~:106-246, ~:348-353 and tests), other files only where a `match` on `Role` must name the new form, `test/lsp.test.mjs` (the semantic-token cases).

- [ ] Red first: `src/features/semantic.rs` test `terms_in_a_quoted_triple_keep_their_colour` (`<< ex:s ex:p "1"^^xsd:integer >> ex:q ex:C .` and the `<<( )>>` form: `ex:p` is a property token, `xsd:integer` a datatype token). Fails on the base.
- [ ] Red first: `the_type_of_a_jsonld_value_object_is_a_datatype` (`{"ex:p": {"@value": "1", "@type": "xsd:integer"}}`).
- [ ] A quoted triple adds no triple to the graph, no label and no type: the tests of `src/rdf/graph.rs` and `src/analysis.rs` pass unchanged; references and rename still find the terms inside `<< >>` (`test/lsp.test.mjs`).
- [ ] If the `Role` change must touch a file another wave-C PR owns (`src/features/navigation.rs`, `src/features/completion.rs`), the arm is one line and is listed in the README's Departures.
- [ ] fmt, clippy, lib unit tests, `test/lsp.test.mjs`, `test/jsonld-syntax.test.mjs`, `cargo test --test chaos`, `cargo test --test w3c_conformance`.
