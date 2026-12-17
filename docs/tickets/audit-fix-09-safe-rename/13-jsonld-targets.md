# 13: References and definition find JSON-LD terms where rename does

**What to build:** Track J, spec decision 3 "One target". Findings:
`B2/T1/b2-T1-3`, `B2/T1/b2-T1-13`, `B1/S3/S3-N2`.

- **b2-T1-13.** `definition_location`
  (`src/features/navigation/jsonld.rs` ~:69-93) checks that the key at the
  recorded span is still the term by comparing raw source bytes with the
  decoded term, so a workspace context key written with an escape is
  dropped from definition and references. It decodes the key slice with
  `json::value` first and keeps the source range.
- **S3-N2.** `use_spans` (~:58-63) reads `index.uses` only; the uses of a
  prefix or term inside `@context` (context strings) are left out of
  references and highlights though rename edits them. It adds the context
  strings whose `prefix` or `term` is the definition, as
  `rename::term_edits` does.
- **b2-T1-3.** For references on a term definition, the RDF half resolves
  the definition through the source index, and the SPARQL half looks for a
  parsed RDF reference at the cursor (`rdf_term_at`,
  `src/ide/navigation.rs` ~:333-345), which a definition does not have.
  `rdf_term_at` returns the definition's IRI for a JSON-LD term under the
  cursor, so `Session::references` (~:62-90, not edited) passes the same
  IRI to both halves.

**Blocked by:** none. **Status:** done. **Size:** S.

Files: **`src/features/navigation/jsonld.rs`** (~:58-100 and tests), **`src/ide/navigation.rs`** (~:333-345 only), **`test/jsonld.test.mjs`**.

- [ ] Red first: `test/jsonld.test.mjs` "references on a term definition list the SPARQL files that use its IRI" (a context term, a document that uses it, a `.rq` file with the IRI). Fails on the base (no `.rq` location).
- [ ] Red first: `src/features/navigation/jsonld.rs` test `an_escaped_context_key_is_found`, beside `an_escaped_prefix_use_covers_the_escape` (~:365): definition and references from a use reach a key written `"name"` in a workspace context file.
- [ ] Red first: `references_and_highlights_of_a_prefix_include_its_context_uses` (`"@context": {"ex": "http://example.org/", "name": "ex:name"}`: the `ex` in `"ex:name"` is listed). The set of ranges equals the set a prefix rename edits, asserted against literal ranges.
- [ ] fmt, clippy, lib unit tests, `test/jsonld.test.mjs`, `test/sparql-navigation.test.mjs`.
