# 14: The new JSON-LD form is checked in the context where it is written

**What to build:** Track J, spec decision 3 "The new form is checked where
it is written". Findings: `A1/A2/A2-03` (with its duplicate
`A1/S3/S3-04`), `A1/A2/A2-04`, `A1/A2/A2-01`, `B2/T1/b2-T1-4`. In
`src/jsonld/rename.rs`:

- **A2-03.** `definition_edits` (~:327-430) expands the candidate forms in
  the active context at the first use (`ctx = ix.context_at(at.start)`,
  ~:347), which can hold terms the definition's context does not. It
  writes a prefix the definition's context lacks, or refuses for a wrong
  reason. The form is checked in the context in force at the definition
  (the `ContextString` of its `iri_span` names the prefix definition in
  force there).
- **A2-04.** Before a namespace (prefix IRI) rename the guard counts
  compact uses in data only (~:363-369). It also counts the prefix
  references in context strings and the dependent definitions in
  workspace context files, so terms that only share the namespace are not
  moved.
- **A2-01.** `check_term_name` (~:480) allows `_` as a prefix name; a
  compact IRI `_:x` is then a blank node and every triple of the prefix is
  lost. It refuses `_` for a term that is used as a prefix.
- **b2-T1-4.** prepareRename runs only the remote-context check
  (`check_term_renamable`, `src/features/navigation/jsonld.rs`
  ~:215-229), so it opens on a term that every new name fails to rename.
  `check_term_renamable` also runs the name-independent `check_renamable`
  (~:497-505); `features::navigation::prepare_rename` (~:461-464) calls it
  already and is not edited.

**Blocked by:** 01. **Status:** todo. **Size:** M.

Files: **`src/jsonld/rename.rs`** (~:327-430, ~:480-510 and tests; ticket 12 edits ~:97-160 and ~:539-650), **`src/features/navigation/jsonld.rs`** (~:215-229 only), **`test/jsonld.test.mjs`**.

- [ ] Red first: `tests/rename_oracle_jsonld.rs` case `an_iri_rename_writes_the_form_of_the_definitions_context` (the S3-04 trigger of `SP/audit2/fable/S3.md`: `{"@context": {"@vocab": "http://v.example/", "nm": "name"}, …}` with a nested context that has a prefix: the outer definition does not get the nested prefix; the graph is `old ↦ new`). Fails on the base.
- [ ] Red first: `a_namespace_rename_leaves_terms_that_only_share_its_text` (A2-04).
- [ ] Red first: `src/jsonld/rename.rs` test `underscore_is_no_prefix_name`, beside `renaming_a_term_is_refused_where_it_would_change_the_graph` (~:1070).
- [ ] Red first: `test/jsonld.test.mjs` "prepareRename refuses a term that no name can rename" (the b2-T1-4 input: the response is an error with the reason `check_renamable` gives).
- [ ] `a_use_through_a_term_rewrites_the_definition_once_and_keeps_the_keys` (~:989) and `a_vocab_relative_iri_stays_relative_or_becomes_compact_or_absolute` (~:887) pass unchanged.
- [ ] fmt, clippy, lib unit tests, `test/jsonld.test.mjs`, `tests/rename_oracle_jsonld.rs`, `cargo test --test chaos`.
