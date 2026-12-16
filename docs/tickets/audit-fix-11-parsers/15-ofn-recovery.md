# 15: OWL Functional: one typing mistake costs one error and loses one item

**What to build:** spec decision 15. Findings: `A1/S5/S5-1`,
`B1/S5/S5b-1`, `A1/S5/S5-3`, `A1/A3/A3-9`, `A1/A3/A3-8` (with its
duplicate `A1/S5/S5-6`). All in `src/ofn/grammar.rs`.

- First, the class test, because the four recovery fixes change the
  trees recovery builds: `ofn::signature::check`
  (`src/ofn/signature.rs` ~:547-575) checks that a tree fills its
  signatures; today it runs only on clean texts. A property test runs it
  on trees built from broken texts (see the acceptance). A
  `debug_assert!` would never run: all tests are release builds.
- S5-1: a construct keyword with no `(` makes its `)` close the ontology;
  every later axiom is lost. `construct_body` (~:593-597) counts the
  missing `(`; `recover` (~:518-540) reads that many `)` at its own level
  before it returns.
- S5b-1: an axiom written before `Ontology(` makes the parser skip the
  ontology (`document` ~:257-294, the `_` arm). The arm reads the one
  stray item for its errors and continues the loop.
- S5-3 and A3-9, the same lines of `ontology` (~:369-403) and
  `header_iri` (~:405-416): `Ontology(ex: …` is reported three times; the
  token is read once and the slot loop stops. And a malformed prefixed
  name as the version IRI (`owl:bad.`) leaves the broken header and its
  imports in the graph: the header is broken by any bad token that looks
  like an IRI, not only one that starts with `<` (~:387). No lexer
  change.
- A3-8: `check_expansion`'s cache is keyed by the spelling (~:730-736),
  so after `Prefix(owl:=<…>)` is bound again inside the ontology an
  invalid IRI written with it is accepted. `declare` (~:351-353) drops
  the cached entries of that prefix when its IRI changes (one line; a key
  that holds the prefix IRI would hash a long namespace on every use).

**Blocked by:** none. Builds on PR 06 (ticket 05 edits
`src/ofn/expected.rs`, which keeps its own paren stack "as the grammar's
recovery does": its completion oracle, ticket 11 there, must still agree).
**Status:** todo. **Size:** M (about 120 lines).

Files: `src/ofn/grammar.rs` (`Parser` ~:105-131, `document` ~:257-294, `declare` ~:325-367, `ontology` and `header_iri` ~:369-416, `item` ~:486-491, `recover` ~:518-540, `construct_body` ~:593-597), `src/ofn/tests.rs`, `src/ofn/rdf_tests.rs`, `test/ofn-editor.test.mjs`.

- [ ] First, the class test, green on the base for the inputs it can already pass and red for the rest: `recovered_trees_fill_their_signatures` in `src/ofn/tests.rs` beside `every_tree_the_grammar_builds_fills_its_signatures`: the 78 W3C functional-syntax texts and `EVERY_KEYWORD`, each with one seeded edit (a `(`, a `)`, a keyword or a token deleted or doubled; 2,000 edits): `signature::check` is `Ok`, the mapping does not panic, and every axiom that the edit does not touch is still mapped.
- [ ] Red first, each fails on the base: `a_missing_open_paren_costs_one_error` in `src/ofn/tests.rs` beside `each_typo_is_one_error_and_the_rest_is_read` (`SubClassOf :A :B)` and the nested form, then `Declaration(Class(:C))`: one error and `:C` is declared; base: a second error and `:C` lost); a case of `the_document_has_one_ontology_after_its_prefixes` and a mapping test beside `an_item_with_an_error_gives_nothing` (`src/ofn/rdf_tests.rs`) for an axiom before `Ontology(` (1 error, 3 mapped statements; base: 0 triples); `Ontology(ex: Declaration(Class(ex:A)))` has one error at `ex:` (base: three); `"<http://example.org/o> owl:bad."` and `"ex:bad."` added to the header loop of `an_item_with_an_error_gives_nothing` (base: the header, the import and the label are mapped); `a_rebound_standard_prefix_checks_its_names_again` beside `abbreviated_iris_are_checked_as_their_expansion` (the second `owl:X` is an error and `<http://example.org:X>` is not in the graph).
- [ ] Red first, through the protocol: `test/ofn-editor.test.mjs`, "an axiom before the ontology does not hide the ontology": `documentSymbol` lists the ontology's classes. Fails on the base (no symbol).
- [ ] `timing_abbreviated_iris_with_a_long_namespace_check_in_linear_time` passes unchanged; every mapped IRI of the mapping tests is a valid absolute IRI.
- [ ] fmt, clippy, lib unit tests, `cargo test --test ofn_oracle`, `cargo test --test chaos`, `test/ofn-editor.test.mjs`, `test/ofn-completion.test.mjs`.
