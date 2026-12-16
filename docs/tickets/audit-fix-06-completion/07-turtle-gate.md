# 07: Turtle offers nothing in a comment, an open string or a directive's name

**What to build:** spec decision 5, "Gate". Findings: `A1/A4/A4-08` (with
its duplicates `A1/S8/S8-4`, `B2/T2/T2-02`), `B1/S8/B4`, `B2/T2/T2-12`. In
`complete_in` (`src/features/completion.rs`), after the embedded-query
dispatch (~:151-153) the guard (~:157-166) returns for `Kind::String`,
`Kind::Iri` and an open `<` only.

- **Comment and open string (A4-08).** It also returns for a
  `Kind::Comment` token the cursor is in or at the end of on the same
  line, and for an unterminated string (`Fault::UnterminatedString`)
  through its open end.
- **Directives (B4).** With the cursor in a `@prefix`, `PREFIX`, `@base`,
  `BASE` or `VERSION` directive (from the directive token to its `.` or
  line end): at the name, prefix names only, with no import edit; after
  the name, the `<namespace>` of the well-known prefix of that name;
  elsewhere nothing.
- **Literal offers (T2-12).** When the items are literals (the SHACL
  enumeration ranking, `apply_ranking` ~:829-841) and the cursor is at the
  start of a string token, the replace range (~:173-203) covers the whole
  literal with its language tag or `^^` datatype; an item whose
  replacement would span lines is dropped.

**Blocked by:** none. **Status:** todo. **Size:** M.

Files: **`src/features/completion.rs`** (~:150-205, ~:829-841 and tests; ticket 08 edits ~:243-252 and ~:901-943), `test/prefix-import.test.mjs`, `test/shacl-sparql-editor.test.mjs` (run only).

- [ ] Red first: `src/features/completion.rs` tests, beside `other_strings_get_no_completion` (~:1355) and `nothing_is_offered_inside_an_iri` (~:1158): `nothing_is_offered_inside_a_comment` (`# see foaf:na|`), `nothing_is_offered_in_a_string_being_typed` (`ex:s rdfs:label "foaf:na|` with no closing quote, and the long-string form). Each fails on the base (items with a prefix edit).
- [ ] `a_literal_completed_in_a_query_keeps_the_string_it_is_in` (~:1282) and the embedded-query tests pass unchanged: `sh:select` strings still complete.
- [ ] Red first: `a_prefix_declaration_offers_prefix_names_and_no_second_declaration` (`@prefix fo|`, `PREFIX fo|`, `@prefix foaf: |`): no item carries `additionalTextEdits`; after the name the item is `<http://xmlns.com/foaf/0.1/>`.
- [ ] Red first: `an_enumeration_value_replaces_the_whole_literal` (the T2-12 trigger: an `sh:in` list in scope, cursor at the start of `"old"@en`; the accepted text has one string).
- [ ] `test/prefix-import.test.mjs`: the comment case over the protocol (no `additionalTextEdits` reach the client).
- [ ] fmt, clippy, lib unit tests, `test/prefix-import.test.mjs`, `test/shacl-sparql-editor.test.mjs`, `test/lsp.test.mjs`, `cargo test --test chaos`.
