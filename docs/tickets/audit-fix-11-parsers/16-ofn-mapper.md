# 16: The OWL mapper: budgets in source order, a notice at the error cap, linear time

**What to build:** spec decision 16. Findings: `A1/A3/A3-5`,
`A1/A3/A3-7`, `A1/A3/A3-6`, and two performance items of the plan that
have no row (P7: `Mapper::roles`, issue #136 item 4). All in
`src/ofn/rdf.rs`, the mapper OWL Functional and OWL/XML share.

- A3-5: the declaration pass maps every declared IRI first and clears
  only the limit error (`declarations` ~:1233-1255); the bytes it charged
  stay, so the first axiom of a document with many declarations hits the
  IRI budget. Beside the reset of the limit, the charge, the made set and
  the memo are reset, so the mapping pass charges in source order. (The
  interner may then hold up to two times the budget; the doc of the
  constant says so.)
- A3-7: a pairwise axiom (`SameIndividual` of N individuals) maps its
  annotation once per pair, and each time hashes the whole written IRI
  (`iri` ~:717-755): quadratic with one long IRI. `Mapper` gets a cache
  by tree node, checked first.
- A3-6: errors past 10,000 are cut with no notice (`map_with` ~:372-378),
  while warnings get one. The cut adds the notice; one
  `more_errors(span, code)` in `src/ofn/mod.rs` beside `more_warnings`
  (~:104-111) writes the text in the three places that write it today
  (`src/ofn/mod.rs` ~:177, `src/owx/reader.rs` `finish` ~:596-603, and
  here).
- `Mapper::roles` (~:647-649) is a hash map cleared once per item
  (~:1298, ~:1363); clearing a map costs its capacity, so one huge item
  slows every item after it. One helper replaces an oversized map with a
  new one. (The plan's `Vec` needs a sort: a node can get two roles.)
- `lang_literal` (~:1745-1760) lowercases and interns the language tag
  once per literal; under one long inherited `xml:lang` that is
  quadratic. A one-entry cache keyed by the tag's slice. (The plan says
  "share `xml:lang` as `Arc<str>`" in RDF/XML; RDF/XML has no such cost,
  and no string is cloned.)

**Blocked by:** 01 (lock: the constants in `rdf.rs`; the counter).
**Status:** todo. **Size:** M (about 100 lines).

Files: **`src/ofn/rdf.rs`** (`map_with` ~:354-401, `Mapper` ~:621-686, `iri` ~:717-755, `declarations` ~:1233-1255, ~:1298, ~:1363, `lang_literal` ~:1745-1760), `src/ofn/mod.rs` (~:104-111, ~:171-183), **`src/owx/reader.rs`** (`finish` ~:596-603, the helper call only), `src/ofn/tests.rs`, `src/ofn/rdf_tests.rs`, **`src/owx/timing.rs`** (one test).

- [ ] Red first, each fails on the base: `declarations_do_not_spend_an_earlier_axiom_s_budget` in `src/ofn/rdf_tests.rs` beside `a_source_s_iris_are_charged_to_the_iri_budget` (a 20,005-byte namespace, `SubClassOf(l:First <urn:Super>)`, then 80 declarations: the `SubClassOf` triple is there and the limit error is at a later declaration; base: the error at the axiom, the triple lost); `mapped_errors_past_the_limit_say_so` in `src/ofn/tests.rs` beside `errors_stop_at_the_limit_and_say_so` (10,001 bad annotations: 10,000 errors and the notice; base: no notice); `timing_a_long_annotation_iri_on_a_pairwise_axiom_maps_in_linear_time` beside `timing_abbreviated_iris_with_a_long_namespace_check_in_linear_time` (`SameIndividual` of N individuals with one annotation whose IRI is 16N characters long, N and 2N: both the pairs and the IRI grow, as in the audit's input; at most 2.2x; base about 3.9x); `timing_a_huge_item_does_not_slow_the_items_after_it` (one axiom with M annotations then N small axioms, M and N doubled together, at most 2.2x; base about 4x); `timing_literals_under_a_long_inherited_xml_lang_map_in_linear_time` in `src/owx/timing.rs` beside `timing_a_large_owl_xml_document_reads_within_budget` (a root `xml:lang` of length 1000·s with 1000·s literals, s = 1 and 2, at most 2.2x).
- [ ] Class test: the allocated bytes of the three timing inputs (counter of ticket 01) grow at most 2.2x per doubling; `the_mapping_stays_in_proportion_to_the_text` passes with its bound stated as two times the budget.
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, `cargo test --test ofn_oracle`, `cargo test --test owx_oracle`.
