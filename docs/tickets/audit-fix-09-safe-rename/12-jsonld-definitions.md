# 12: A JSON-LD rename works on the definition that governs the use

**What to build:** Track J, spec decision 3 "A definition is found in its
own context". Findings: `A1/S3/S3-01`, `A1/A2/A2-02` (with its duplicate
`A1/S3/S3-05`), `A1/S3/S3-03`.

- **S3-01.** For a term of a workspace context file, `term_rename`'s
  `Origin::File` arm (`src/features/navigation/jsonld.rs` ~:267-273)
  expands the file again with `NoNetwork` and no base
  (`src/jsonld/rename.rs` ~:613-628). When the file's own `@context` names
  another context by URL or relative reference, that fails, no definition
  is found, and only the key is renamed. The file's own
  `Analysis::source_index` is used when the knowledge has the file, else
  it is expanded with the workspace's loader and its URL as base.
- **A2-02.** The compact-term arm of `term_edits` (~:594-605) matches by
  file and prefix spelling, so a prefix rename also rewrites terms written
  with another prefix of the same name in another context. A use is
  renamed only when the key of its term's definition is among the spans
  `context_refs` (~:652) returns for the renamed prefix (it already tests
  `c.prefix == Some(id)`).
- **S3-03.** `iri_edits` (~:97-160) walks `ix.uses` only; a definition
  that no use goes through keeps the old IRI. It also rewrites each
  `Origin::Document` definition whose IRI is `old` and that has an
  `iri_span`, with the same form check.
- **S3-N1 follow-through.** Where ticket 01 refuses the rename of a
  protected term that a second, identical context defines again, the
  planner renames the same key in every definition `same_as` held equal
  before; the rename then passes the check.

**Blocked by:** 01. **Status:** todo. **Size:** M.

Files: **`src/jsonld/rename.rs`** (~:97-160, ~:539-650 and tests; ticket 14 edits ~:327-430 and ~:480-510), **`src/features/navigation/jsonld.rs`** (the two `Origin` arms of `term_rename`, ~:254-273; ticket 13 edits ~:58-100; ticket 14 edits ~:215-229; PR 08 edits ~:108-170), **`test/jsonld.test.mjs`**.

- [ ] Red first: `tests/rename_oracle_jsonld.rs` case `a_prefix_of_a_context_file_that_names_another_context_is_renamed_everywhere` (S3-01: a `file:` context that names a second one; every document's graph is unchanged and no use keeps the old prefix), beside `a_context_file_prefix_is_renamed_in_each_document_s_own_context_too` (~:412 of `navigation/jsonld.rs`). Fails on the base (only the key changes).
- [ ] Red first: `a_prefix_rename_leaves_another_contexts_terms` (A2-02: two contexts each with a prefix `p`; a property and an object type written with the second are untouched).
- [ ] Red first: `an_unused_definition_follows_an_iri_rename` (S3-03: the context file's definition has the new IRI though no document uses the term).
- [ ] The S3-N1 case of ticket 01 now returns an edit that renames both copies, and the document still expands with no error.
- [ ] `renaming_a_term_changes_only_the_term` (~:1048) and `a_term_defined_again_in_an_inner_scope_keeps_its_inner_references` (~:1086) pass unchanged.
- [ ] fmt, clippy, lib unit tests, `test/jsonld.test.mjs`, `tests/rename_oracle_jsonld.rs`, `cargo test --test chaos`.
