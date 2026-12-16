# 08: A prefix is added to the context in force

**What to build:** spec part 4 (A1/A2/A2-11, A1/S3/S3-15, B2/T2/T2-07,
B2/T3/b2-T3-8). Accepting `rdfs:label` where the context has no `rdfs`
adds the prefix member. The rule from the audit-essentials spec holds here
too: a written name must read back as the target IRI. Four cases break it:

- A2-11: `Tokens::member_value` compares the raw key bytes
  (`src/jsonld/context_edit.rs` ~:48-52, ~:70), so `"\u0040context"` is
  not found and a second `@context` is written before it. Compare
  `json::value` of the key.
- S3-15: with two `@context` members, `member_value` returns the first
  (~:56-79); JSON-LD reads the last (`Object::get`, `src/jsonld/json.rs`
  ~:130). Return the last.
- T2-07: the member goes to the nearest `@context` in the text, also when
  that context does not reach the cursor's object (`"@propagate": false` on
  a parent). When the nearest context is not the cursor's own object's and
  does not propagate, add a `@context` to the cursor's own object.
- b2-T3-8: the `jsonld-undefined-prefix` quick fix lists the missing
  prefixes by name for the whole file (`src/features/quickfix.rs`
  ~:670-694), so of two objects that each need `rdfs` only one gets an
  action. Deduplicate by the edit's place and text.

Completion takes its objects from the index, as the quick fix does: the
edit closure (`src/features/completion/jsonld.rs` ~:229-245) calls
`context_edit` with `objects_in(index, text, offset)` (~:226), not with the
objects of the token scan.

**Blocked by:** 06 (same file; uses its path). **Status:** todo. **Size:** M.

Files: `src/jsonld/context_edit.rs`, **`src/features/completion/jsonld.rs`** (the edit closure only), `src/features/quickfix.rs` (~:464-486, ~:670-694).

- [ ] Red, A2-11: `src/jsonld/context_edit.rs` test
  `a_member_joins_the_context_object_that_is_there`, beside
  `a_null_context_keeps_its_reset` (~:334): beside
  `"\u0040context":{"name":"urn:name"}` the member goes into that object.
  Fails on `main` (a second `@context`).
- [ ] Red, S3-15: in the same file,
  `with_two_contexts_the_member_joins_the_last`: with two `@context` members the member goes into the
  second. Fails on `main`.
- [ ] Red, T2-07: `src/features/completion/jsonld.rs` test
  `a_prefix_is_added_where_the_key_can_see_it`, beside
  `adds_the_prefix_to_the_nearest_context` (~:804): in the audit's text
  (`"@propagate":false` parent, `"child":{"foaf:na|":"v"}`), after the
  item and its additional edit are applied, the document has no
  `json-duplicate-key` and no `jsonld-undefined-prefix`, and hover on the
  key gives the item's IRI. Fails on `main`.
- [ ] Red, b2-T3-8: `src/features/quickfix.rs` test
  `each_object_with_an_undefined_prefix_gets_its_own_action`, beside
  `a_jsonld_context_member_is_added_from_the_documents_index` (~:920):
  `[{"rdfs:label":"a"},{"rdfs:label":"b"}]` with both diagnostics gives
  two actions with different edits; applying both leaves no diagnostic.
  Fails on `main` (one action).
- [ ] `the_index_never_targets_the_inside_of_a_json_literal` (~:433) and
  `a_prefix_is_not_added_under_a_term_s_name` (~:834) pass unchanged.
- [ ] fmt, clippy, lib unit tests, `test/jsonld.test.mjs`, `test/prefix-import.test.mjs`.
