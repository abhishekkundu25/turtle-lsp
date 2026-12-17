# 03: The RDF/XML guards read what the scanner reads

**What to build:** Track X, spec decision 2 "Guards read tokens", RDF/XML.
Findings: `A1/A2/A2-13`, `B2/T1/b2-T1-10`.

- **A2-13.** `attlist_default` (`src/rdfxml/rename.rs` ~:138-151) finds
  `<!ATTLIST` by substring, so an example in a comment blocks every
  rename. The scanner's internal-subset reader (`src/rdfxml/xml.rs`
  ~:1360-1375, "ELEMENT, ATTLIST, NOTATION: not read") records the offset
  of the first ATTLIST declaration that gives a default value, in a new
  field of `Prolog` (~:243-256). `unedited` (~:121-133) reads the field;
  `attlist_default` is deleted.
- **b2-T1-10.** `names` (~:173-182) looks for spellings of `old` in a
  broken text with `unescaped` (~:239-290), which decodes the five
  predefined entities and short character references only. A local name
  built with a declared entity or a longer reference is missed, and the
  broken file is left half renamed. `names` reads the scanner's events up
  to the end of the text (the scanner reads on past errors) and tests the
  decoded attribute values and character data; `unescaped` and
  `predefined` (~:277) are deleted.

**Blocked by:** 02 (same file), 01a (the oracle harness), and 01b for the
lines of `plan` both touch. **Status:** done. **Size:** M (net
deletion).

Files: **`src/rdfxml/rename.rs`** (~:115-182, ~:239-290 and tests), **`src/rdfxml/xml.rs`** (~:243-256 `Prolog`, ~:1360-1375; PR 06 adds one function beside `Scanner`), `test/resolve-rename.test.mjs`.

- [ ] Red first: `src/rdfxml/rename.rs` test `an_attlist_example_in_a_comment_does_not_block_a_rename`, beside `attribute_defaults_block_a_rename` (~:1662), which passes unchanged (a real default still blocks). Fails on the base.
- [ ] Red first: in the same file, `a_broken_file_that_builds_the_name_with_an_entity_blocks_the_rename` (the b2-T1-10 input of `SP/audit3/batch2/T1.md`: a declared entity, and a 7-digit character reference), beside `a_use_from_an_entity_or_with_character_references_is_refused` (~:1314). Fails on the base.
- [ ] `a_broken_text_with_wide_characters_after_an_ampersand_is_read` (~:1644) passes unchanged.
- [ ] `grep -n "fn attlist_default\|fn unescaped\|fn predefined" src/rdfxml/rename.rs` finds nothing.
- [ ] `tests/rename_oracle.rs`: one case, a workspace with the broken file and a Turtle file: the rename is refused and no file changes.
- [ ] fmt, clippy, lib unit tests, the 02 `timing_` tests alone (still green), `test/resolve-rename.test.mjs`, `cargo test --test chaos`, `cargo test --test w3c_conformance`.
