# 04: The OWL guards read tokens and joined text

**What to build:** Track X, spec decision 2 "Guards read tokens", OWL.
Findings: `A1/A3/A3-2`, `A1/A3/A3-14`, `B1/S5/S5b-3`.

- **S5b-3.** `owl::spells` (`src/features/navigation/owl.rs` ~:338-359)
  runs `alone(text, …)` over the whole text of a Functional document, so
  a keyword, a comment word or a string equal to the local name blocks a
  rename when the file has a syntax error. It lexes the text (the
  Functional lexer is linear and reads on past errors) and looks only at
  `PName` and `FullIri` tokens: a full IRI equal to `old`, or a prefixed
  name whose prefix (declared in the text, or of Table 2) gives `old`.
- **A3-2.** `owx::spells` (`src/features/navigation/owl/owx.rs` ~:67-91)
  searches raw text, and checks single XML events only when the file
  holds an ampersand. It reads the joined character data of `IRI` and
  `AbbreviatedIRI` elements as the reader joins it
  (`src/owx/reader.rs` ~:723-760), also inside axioms the reader
  discarded.
- **A3-14.** `may_spell` (~:312-331) needs a quoted absolute namespace or
  a whole local name; under a relative `<Prefix IRI="…">` neither occurs.
  It tests suffixes of `old` against the resolved namespaces in
  `parsed.prefixes`.

**Blocked by:** 01a (the oracle harness). It calls `rdfxml::rename::names`,
whose signature 02 and 03 keep. **Status:** todo. **Size:** M.

Files: `src/features/navigation/owl.rs` (~:312-359 and tests), `src/features/navigation/owl/owx.rs` (~:67-91 and tests), `test/ofn-editor.test.mjs`, `test/owx-editor.test.mjs`.

- [ ] Red first: `src/features/navigation/owl.rs` test `a_keyword_or_comment_word_of_a_broken_functional_file_blocks_nothing` (a Turtle term `ex:Class`; a broken `.ofn` file with `Declaration(Class(…` and a comment that says `Class`: the rename is planned). Fails on the base.
- [ ] A broken `.ofn` file that does write `ex:Class` as a name still blocks, beside `a_broken_document_that_may_spell_the_iri_is_not_edited` (~:520).
- [ ] Red first: `src/features/navigation/owl/owx.rs` tests `a_use_in_a_broken_axiom_blocks_the_rename` (A3-2: the IRI text split by a comment inside an axiom the reader dropped) and `a_use_under_a_relative_prefix_blocks_the_rename` (A3-14), beside the absolute-prefix test at ~:521.
- [ ] `tests/rename_oracle.rs`: one case per finding in a workspace with a Turtle file: refused where a use would be missed, planned where none exists.
- [ ] fmt, clippy, lib unit tests, `test/ofn-editor.test.mjs`, `test/owx-editor.test.mjs`, `test/owl-editor.test.mjs`, `cargo test --test chaos`.
