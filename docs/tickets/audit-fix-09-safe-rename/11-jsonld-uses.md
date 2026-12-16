# 11: The JSON-LD index records every place a term is written

**What to build:** Track J, spec decision 3 "The index knows every use".
Findings: `A1/S3/S3-06` (with its duplicates `A1/A2/A2-05`,
`B1/S3/S3-K3`), `A1/A2/A2-06` (with its duplicate `B1/S3/S3-K1`),
`B1/S3/S3-N3`.

- **S3-06.** A map key that is an alias of `@none` is read through
  `expand_iri` and no `Use` is recorded (`src/jsonld/expand.rs`
  ~:1015-1019 language maps, ~:1108-1212 index, id, type and graph maps).
  Renaming the alias then leaves those keys, and a language map entry gets
  a language tag. Every map key that expands to `@none` through a term
  records a `Use` of kind alias (`src/jsonld/source.rs`, `UseKind`).
- **A2-06.** For a property-valued `@index` the expansion assigns the
  predicate to the map key's span (~:1142-1172, `key: ispan`), so the
  rename index has no use at the definition, and the map key counts as a
  spelling of the property (hover, references and rename act on it). The
  use is recorded at the `@index` value in the term definition; the
  synthetic property of a map entry makes no reference on the key.
- **S3-N3.** One `TypeUse` per value at the same span (~:1195-1210) gives
  equal references (`src/jsonld/to_rdf.rs` ~:269-284), so
  `documentHighlight` returns a range twice. `to_rdf` drops equal
  `(span, iri, role)` references after its sort.

**Blocked by:** 01. **Status:** done. **Size:** M.

Files: `src/jsonld/expand.rs` (~:1015-1019, ~:1108-1212), `src/jsonld/source.rs` (`UseKind`, `finish`), **`src/jsonld/to_rdf.rs`** (~:269-284 only; PR 07 edits ~:102-128 and ~:323-343), `src/jsonld/rename.rs` (tests only), **`test/jsonld.test.mjs`**.

- [ ] Red first: `tests/rename_oracle_jsonld.rs` case `an_alias_of_none_is_renamed_as_a_map_key` (language map, index map and `["@graph", "@id"]` map; after the rename the graph is unchanged). Fails on the base (a literal gains a language tag).
- [ ] Red first: `an_index_property_is_renamed_at_its_definition` (IRI rename of the property named by `"@index": "prop"`: the definition changes, the map keys do not, the graph is `old ↦ new`); and `a_map_key_is_no_use_of_the_index_property` (hover, references and prepareRename on the key do not act on the property).
- [ ] Red first: `test/jsonld.test.mjs` "documentHighlight gives each range once" (a `@type`-map key that holds several nodes).
- [ ] `cargo test --test w3c_jsonld` and `cargo test --test jsonld_oracle` pass unchanged: the triples do not change.
- [ ] fmt, clippy, lib unit tests, `test/jsonld.test.mjs`, `tests/rename_oracle_jsonld.rs`, the two JSON-LD integration files, `cargo test --test chaos`.
