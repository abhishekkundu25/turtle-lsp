# 05: OWL Functional completion follows the ontology's phases

**What to build:** spec decision 3. Findings: `A1/A3/A3-3` (with its
duplicate `A1/S5/S5-2`), `B1/S5/S5b-2`, `A1/A3/A3-12` (with its duplicate
`A1/S5/S5-4`), `B2/T2/T2-17`.

- **Phases (A3-3, S5b-2).** `Frame::Ontology` (`src/ofn/expected.rs`
  ~:240-251) carries the grammar's `Phase` (`src/ofn/grammar.rs`
  ~:440-465, made `pub(crate)`): an `Import(` keeps imports, an
  `Annotation(` moves to annotations, an axiom keyword to axioms; `restart`
  (~:305-328) starts at the phase of the statement it restarts from;
  `items()` (~:294-300, used at ~:454) is filtered by the phase.
  `Frame::Document` (~:453, the `RParen` arm ~:409-418) knows that an
  ontology was closed (then nothing is offered) and whether an `Ontology`
  keyword follows in the text (then `Ontology` is not offered).
- **Inside `<` (A3-12).** `at` (~:363-371, ~:428) returns `None` when the
  token before the word is a `Kind::Bad` that starts with `<` and ends at
  the word's start with no white space between.
- **Snippets (T2-17).** `completion/ofn.rs::snippet` (~:222-232) and its
  caller (~:97-102) use the Functional lexer's next token after the cursor,
  which skips comments, to see an existing `(`.

**Blocked by:** none. **Status:** todo. **Size:** M.

Files: **`src/ofn/expected.rs`** (~:240-470 and tests; `prefixes` ~:520-533 is not edited here, and PR 07 does not edit this file: its ticket 06 changes the caller of `prefixes` in `completion/ofn.rs` ~:63), **`src/features/completion/ofn.rs`** (~:97-102 in `complete`, ~:222-232 and tests; PR 07 edits ~:63 in `complete`, `terms` ~:115-158 and `kinds` ~:264-290), `src/ofn/grammar.rs` (visibility of `Phase`), `test/ofn-completion.test.mjs`.

- [ ] Red first: `src/ofn/expected.rs` test `the_ontology_s_items_follow_its_phase`, beside `the_items_of_the_ontology_and_of_the_document` (~:777): after an axiom no `Import` and no `Annotation`; after an annotation no `Import`; before both, all three. Fails on the base.
- [ ] Red first: `nothing_after_the_ontology_is_closed` and `no_second_ontology`.
- [ ] Red first: `nothing_right_after_a_bare_lt` (`Declaration(Class(<|`).
- [ ] Red first: `src/features/completion/ofn.rs` test `a_snippet_sees_the_paren_after_a_comment`, beside `with_snippets_a_keyword_is_written_with_its_operands` (~:539): `SubClassOf| /* c */ (…)` accepted writes the keyword alone.
- [ ] Each accepted item of the phase cases gives a document `ofn::grammar` reads with no new error.
- [ ] `timing_completion_in_a_large_functional_document_is_a_fraction_of_its_analysis` passes unchanged.
- [ ] `test/ofn-completion.test.mjs`: the A3-3 case over the protocol.
- [ ] fmt, clippy, lib unit tests, `test/ofn-completion.test.mjs`, `cargo test --test chaos`, `cargo test --test ofn_oracle`.
