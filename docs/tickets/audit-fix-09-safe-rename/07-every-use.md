# 07: A term rename reaches every use, or is refused

**What to build:** Track X, spec decision 2 "Every use". Findings:
`B1/S8/B2`, `B1/S8/B3`, `B1/S8/B7`, `B2/T1/b2-T1-1`. `rename_term`
(`src/features/navigation.rs` ~:852-964) reads `other.refs_of(old)` of the
documents `k.docs_referencing(old)` lists.

- **B2.** References exist only for parsed statements. In a Turtle-family
  document with a syntax error, the `PName` and `Iri` tokens of the
  statements error recovery skipped are read too
  (`prefixes::recovered_names`, `src/features/prefixes.rs` ~:269-296,
  yields both kinds), each expanded with the scope at its offset and
  renamed when it is `old`.
- **B3.** The embedded queries of Turtle and TriG documents (`sh:select`,
  `sh:ask`, …) are analysed for display only.
  `Session::rdf_rename` (`src/ide/navigation.rs` ~:284-287) passes the
  embedded analyses of each RDF document to
  `sparql_features::rdf_term_rename`, with spans mapped back to the file
  through `syntax::strings::StringMap`, and the new text escaped for the
  string's delimiter (`syntax::strings::escape`). `term_references`
  gets the same documents.
- **B7.** A use with no text cannot be renamed: `a` for `rdf:type`
  (`Form::A`, filtered out at ~:945-948) and the datatype a plain literal
  or a numeric shorthand implies. The rename is refused, naming the first
  such place, as `owl::plan` refuses.
- **b2-T1-1.** A JSON-LD literal typed by a term's `@type` coercion has no
  reference span, so `docs_referencing` does not list its document and the
  refusal in `jsonld::rename::iri_edits` (`src/jsonld/rename.rs`
  ~:109-121) is not reached. `rename_term` also visits the JSON-LD
  documents whose triples have a literal of datatype `old`.

**Blocked by:** 01. **Status:** todo. **Size:** M.

Files: **`src/features/navigation.rs`** (~:852-950 and tests), **`src/features/prefixes.rs`** (~:269-296 only; PR 07 edits other functions), **`src/ide/navigation.rs`** (~:250-300), `src/sparql/features/rename.rs` (`rdf_term_rename` ~:245-298 only if its input type must widen), `test/resolve-rename.test.mjs`, `test/shacl-sparql-editor.test.mjs`.

- [ ] Red first: `tests/rename_oracle.rs` case `a_use_in_a_skipped_statement_is_renamed` (the B2 input of `SP/audit3/batch1/S8.md`: after the rename no token of the file spells `old`). Fails on the base (half renamed, no message).
- [ ] Red first: `test/shacl-sparql-editor.test.mjs` "a term rename reaches the queries of a shape" (the property inside `sh:select """…"""` and inside a short string with escapes is renamed; the Turtle string still parses and the query still reads).
- [ ] Red first: `src/features/navigation.rs` test `a_term_named_without_text_refuses_the_rename` (`ex:s a ex:C .` renaming `rdf:type` from another use; `"1"` renaming `xsd:string`; `1` renaming `xsd:integer`).
- [ ] Red first: `tests/rename_oracle_jsonld.rs` case `a_datatype_from_a_coercion_is_seen` (b2-T1-1: the rename is refused or the definition's `@type` is rewritten; the graph after is `old ↦ new` in every file either way). Fails on the base (the JSON-LD file keeps the old datatype, no message).
- [ ] References: `test/resolve-rename.test.mjs` "references list the uses in embedded queries".
- [ ] fmt, clippy, lib unit tests, the Node files, the two oracle files, `cargo test --test chaos`.
