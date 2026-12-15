# 07: A JSON-LD rename collects each range once, in linear time

**What to build:** Finding: `A1/A2/A2-15` (with its duplicate
`A1/S3/S3-08`). In `src/features/navigation/jsonld.rs`, `Changes`
(~:112-128) keeps a set of ranges per URI beside its list, so `push` is a
set lookup, not `edits.iter().any(..)`. A second edit for a range with
another text returns `Err` (today the first is kept in silence).
`push_spans` (~:133-170) resolves `edited_uri(uri)` once and pushes into
that entry, not once per edit.

**Blocked by:** none. **Status:** todo. **Size:** S.

Files: **`src/features/navigation/jsonld.rs`** (~:108-170 and one test; PR 09 owns the rest of this file).

- [ ] Red first: `src/features/navigation/jsonld.rs` test `timing_a_rename_with_many_uses_in_one_file_is_linear` (a document with N and 2N uses of one property; `navigation::rename` at the property; `t(2N) <= 2.2 * t(N)`). Fails on the base (ratio near 4).
- [ ] `two_texts_for_one_range_are_an_error` on `Changes::push`; the same range with the same text twice is still one edit.
- [ ] `a_context_file_prefix_is_renamed_in_each_document_s_own_context_too` (~:412) passes unchanged.
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone, `test/jsonld.test.mjs`.
