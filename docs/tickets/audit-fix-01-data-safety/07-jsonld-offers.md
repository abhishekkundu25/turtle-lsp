# 07: A key slot offers only keys that fit the object

**What to build:** spec part 4 (B2/T2/T2-10, B2/T2/T2-11, A1/A2/A2-12).
Three cases where an offered key breaks valid data. All three are filters
on the candidates of `complete_cut` (`src/features/completion/jsonld.rs`
~:150-215), read from ticket 06's path:

- T2-10: a key that another member of the same object already has is not
  offered (decoded keys; the member being edited does not count). Today the
  items are compared with one another only (`Seen`, ~:359-375), so
  accepting `name` beside `"name":"one"` hides `one` under a duplicate key.
  The filter runs before the long lists are cut (`fits`, ~:148), so the cut
  list is still full.
- T2-11: in a value object (an object with `@value` or an alias of it
  among its keys) only `@type`, `@language`, `@direction`, `@index` and
  their aliases are offered: no property, no other keyword.
- A2-12: inside the value of a term whose type is `@json`, nothing is
  offered: it is a JSON literal with no RDF properties. Expansion records
  the span of each `@json` value in the `SourceIndex`
  (`Builder`, `src/jsonld/source.rs` ~:299; the value is read in
  `src/jsonld/expand.rs`), and completion returns no items when the cursor
  is in one. `context_edit::objects_in` (~:226) already keeps the context
  edit out of such a literal; this is the main edit.

**Blocked by:** 06. **Status:** todo. **Size:** M.

Files: **`src/features/completion/jsonld.rs`** (the candidates only), `src/jsonld/source.rs`, `src/jsonld/expand.rs`.

- [ ] Red, T2-10: `src/features/completion/jsonld.rs` test
  `a_key_the_object_has_is_not_offered`, through `complete`:
  in `{"@context":{"name":"…/name","na":"…/nameAlt"},"name":"one","na|":"two"}`
  the items do not include `name`; with the first member removed they do.
  Fails on `main` (the repro prints `json-duplicate-key`, `newValues ["two"]`).
- [ ] Red, T2-11: in the same file,
  `a_value_object_offers_only_its_keywords`: in `{…,"@value":"v","|@language":"en"}` the items are
  value-object keywords only. Fails on `main` (`name` is offered).
- [ ] Red, A2-12: in the same file,
  `nothing_is_offered_inside_a_json_literal`: a term `data` with `"@type":"@json"`; in
  `"data":{"@context":{"keep":1},"rdfs:lab|":0}` no item is offered. Fails
  on `main` (the repro `$SP/audit2/repro/astra-A2/completion.mjs literal`
  edits the literal).
- [ ] `the_cut_lists_give_the_items_the_whole_lists_give` (~:939) and
  `labels_are_built_only_for_the_terms_kept` (~:911) pass unchanged.
- [ ] fmt, clippy, lib unit tests, `test/jsonld.test.mjs`.
