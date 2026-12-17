# 16: SHACL messages on a JSON-LD file use the file's prefixes

**What to build:** spec decision 16. Finding: `B1/S7/B1-S7-8`. SHACL
result messages and shape-lint messages shorten IRIs with
`Analysis::prefix_map`, which is empty for JSON-LD, so every IRI is
written in full although the context has the prefix. The three sites call
`curation::prefixes_of` instead (`src/features/curation.rs` ~:91, the
helper the other features use): `Placer::name` and `Placer::path_name`
(`src/features/shacl_validate.rs` ~:896-906) and `Ctx::name`
(`src/features/shacl_lint.rs` ~:68-71). `prefixes_of` gives the prefixes a
JSON-LD document writes in compact IRIs; a document that declares a prefix
and writes only full IRIs keeps full IRIs (recorded in Follow-ups).
RDF/XML has no prefix map by design and is not changed.

**Blocked by:** 08, 15 (lock: `shacl_validate.rs`), 10 (lock:
`shacl_lint.rs`). **Status:** done. **Size:** S (about 6 lines).

Files: **`src/features/shacl_validate.rs`** (~:896-906), **`src/features/shacl_lint.rs`** (~:68-71).

- [ ] Red first: `jsonld_results_name_iris_with_the_documents_prefixes` in `src/features/shacl_validate.rs` tests beside `jsonld_results_on_the_key_value_id_or_brace`: `{ "@context": { "ex": "http://example.com/" }, "@id": "ex:b", "@type": "ex:C", "ex:p": [ {"@id": "ex:y"}, 5 ] }` against `sh:maxCount 1` on `ex:p`: `ex:p of ex:b: expected at most 1 value(s)`. Fails on the base (full IRIs in angle brackets).
- [ ] Red first: the lint twin in `src/features/shacl_lint.rs` tests beside `a_sub_property_is_no_known_class` (a JSON-LD shapes file with `"sh:class": "ex:Missing"`: the message says `ex:Missing`). Fails on the base.
- [ ] Class test: the same shape and data written in Turtle, JSON-LD and OWL Functional give the same message text.
- [ ] fmt, clippy, lib unit tests, `test/shacl-validate.test.mjs`, `test/jsonld.test.mjs`.
