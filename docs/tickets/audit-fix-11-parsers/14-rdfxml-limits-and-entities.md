# 14: RDF/XML: long lists, large entities and unexpanded references

**What to build:** spec decision 14. Findings: `B1/S4/S4b-1`,
`B1/S4/S4b-6`, `A1/S4/S4-5`. All three edit `Scanner`
(`src/rdfxml/xml.rs`).

- S4b-1: a valid list of 126 items written with nested `rdf:rest`
  elements needs 257 levels; `Scanner::start_tag` (~:1819-1828) refuses
  every element past `MAX_DEPTH` 256. The plan says "move the limit to
  triple-term nesting"; that cannot be done as written: the OWL/XML
  reader and its mapper recurse once per XML level and rely on the cap
  (`nesting_at_the_scanner_s_depth_limit`, the `DEEP` cases of the chaos
  tests), and the cap bounds the `end_tag` and `emit` walks. The limit
  becomes a field of the scanner: `Scanner::new` keeps 256 (OWL/XML,
  completion, navigation); the RDF/XML grammar (`read` ~:218-221) raises
  it to 16,384 and bounds `parseType="Triple"` nesting (`in_triple`,
  ~:1508-1515) at 128 with an `rdfxml-syntax` error.
- S4b-6: the entity expansion budget is `text * 16` plus a floor of
  64 KiB (`Scanner::start` ~:712), which a 9 KB document with one 5 KB
  entity used 50 times passes. The floor becomes 1 MiB, the floor of the
  sibling IRI and literal budgets (a larger floor would let a tiny file
  make hundreds of thousands of triples per keystroke).
- S4-5: an external entity that is never used is an error at its
  declaration (`entity_decl` ~:1403-1467); and a reference that was not
  expanded (undeclared, external, or declared through a parameter entity)
  stays in the value as text, so `rdf:about="&ex;Pump"` becomes the
  subject `<file:///…/&ex;Pump>` (`expand` ~:1573-1684, then `iri_value`
  and `id` in `src/rdfxml/grammar.rs` ~:876-911, ~:1119-1152). The
  external entity is reported at its first use, not at its declaration;
  `Refs` (~:143-152) gets `Unexpanded`, set at the four keep-as-written
  sites, and a value with it gives no IRI (the triple is dropped; the
  reference's own error is the report). Reading parameter entities is not
  built.

**Blocked by:** 13 (lock: `grammar.rs`, `xml.rs`); PR 06 ticket 01.
**Status:** todo. **Size:** M (about 120 lines).

Files: **`src/rdfxml/xml.rs`** (consts ~:80-89, module doc ~:52-64, `Refs` ~:143-152, `Scanner` ~:312-361, `new` and `start` ~:680-725, `entity_decl` ~:1403-1467, `expand` ~:1573-1684, `start_tag` ~:1812-1828, test `limits_hold`), **`src/rdfxml/grammar.rs`** (~:218-221, ~:876-911, ~:1119-1152, ~:1508-1515), `src/rdfxml/rename.rs` (the match on `Refs` ~:517-538), `src/rdfxml/mod.rs` (`deep_nesting_is_survived_on_a_small_stack`), **`src/rdfxml/grammar/tests.rs`**, `src/owx/tests.rs` (~:1279, a count).

- [ ] Red first, `src/rdfxml/grammar/tests.rs` beside `nested_entities_keep_their_limits`, each fails on the base: `a_long_list_of_nested_rest_elements_is_read` (`audit3/repro/b1-S4/deep/list126.rdf` and `list249.rdf`: every `rdf:first` triple and 0 errors; base: 125 and 3 errors); `a_long_entity_used_fifty_times_expands` beside `timing_entity_expansion_work_is_bounded` (a 5,000-character entity used 50 times: 50 literals, 0 errors; base: the budget error at use 43); `an_unused_external_entity_is_no_error` and `an_unexpanded_reference_gives_no_iri` (no triple whose subject holds `&x;`).
- [ ] Class tests: `timing_deep_elements_with_stray_end_tags_scan_in_linear_time` beside `timing_long_inputs_parse_in_linear_time` (depth d with d stray end tags, d and 2d, at most 2.2x); over `mutated_corpus_files_are_survived`, no triple holds an IRI with `&name;` in it; `timing_entity_expansion_work_is_bounded` keeps its ladder under the new floor (its `&a11;` case gets more repeats).
- [ ] The pinned tests of the old floor and depth are updated in this ticket and named in Departures: `limits_hold`, `nested_entities_keep_their_limits`, `references_past_the_expansion_limit_break_their_items` (`src/owx/tests.rs` ~:1279), `deep_nesting_is_survived_on_a_small_stack` (its bound is the triple cap). `nesting_at_the_scanner_s_depth_limit` and the chaos `DEEP` cases pass unchanged.
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, `cargo test --test chaos`, `cargo test --test owx_oracle`, `test/rdfxml-completion.test.mjs`.
