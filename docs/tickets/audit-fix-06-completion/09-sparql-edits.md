# 09: A SPARQL item replaces what was typed and nothing else

**What to build:** spec decision 6, edit builder, prologue and sigil.
Findings: `B2/T2/T2-19`, `B2/T2/T2-06`, `A1/A1/A1-06`. In
`src/sparql/features/completion.rs`, `completion_at` (~:79-212):

- **Multiword keywords (T2-19).** Every candidate shares the current
  token's range, also a label of two words. When the items are built
  (~:196-212, from `keywords` ~:220-231), a keyword whose second word is
  the next significant token after the cursor (white space and comments
  skipped) writes only its first word; the text between stays. Embedded
  queries use the same builder (`src/features/embedded.rs` ~:557-604), so
  the rule holds in `sh:select` strings too.
- **Prologue (T2-06).** With the cursor on the label of a `PREFIX` line,
  the prefixed-term branch (~:151-168) does not run: prefix names are
  offered and no item carries an `add_prefix` edit
  (`src/sparql/features/edits.rs` ~:19-40, read only).
- **Variables after an IRI (A1-06).** The sigil test (~:122-136) refuses
  `?` and `$` after `)`, `>` or a name character. `$` always starts a
  variable; `?` does unless the slot there is a predicate's path modifier.

**Blocked by:** none. **Status:** todo. **Size:** M.

Files: **`src/sparql/features/completion.rs`** (~:79-232 and tests; ticket 10 edits ~:330-410 and ~:473-537), `src/features/embedded.rs` (~:557-604, only if the builder's signature changes), `test/sparql-completion.test.mjs`, `test/shacl-sparql-editor.test.mjs`.

- [ ] Red first: `test/sparql-completion.test.mjs` "a multiword keyword is not written twice", beside "a keyword being typed is completed, whatever its case" (~:37): `SELECT * { ?s ?p ?o } ORD| BY ?s` accepted gives `ORDER BY ?s`; with a comment and a line break between `ORD|` and `BY` they are kept. Fails on the base (`ORDER BY BY`).
- [ ] The table of every multiword keyword the module offers (read from its word lists, `QUERY_FORMS`…`MODIFIERS` ~:35-58): each, accepted before its own second word, gives a query `sparql::Document` reads with no new error.
- [ ] Red first: `src/sparql/features/completion.rs` test `a_prefix_label_offers_names_and_no_declaration`, beside `prefixed_names_complete_with_the_prefix_line_in_scope` (~:940): `PREFIX foa|: <http://xmlns.com/foaf/0.1/>` gives no item with additional edits and no item that rewrites the label to a term.
- [ ] Red first: `a_variable_is_offered_after_an_adjacent_iri`, beside `variables_keep_their_sigil_and_skip_the_one_typed` (~:976): `SELECT * { <urn:s>$| }` and `<urn:s> <urn:p>?|` offer the query's variables; `<urn:p>?|` in predicate position (the path modifier) offers none.
- [ ] `test/shacl-sparql-editor.test.mjs`: the multiword case inside `sh:select`.
- [ ] fmt, clippy, lib unit tests, `test/sparql-completion.test.mjs`, `test/shacl-sparql-editor.test.mjs`, `cargo test --test chaos`.
