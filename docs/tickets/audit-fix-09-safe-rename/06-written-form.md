# 06: A renamed use keeps the form and the prefix it was written with

**What to build:** Track X, spec decision 2 "The written form". Findings:
`B1/S8/B1`, `B1/S8/B8`, `A1/S6/S6-5`.

- **B1.** `rename_term` (`src/features/navigation.rs`, the Turtle loop
  ~:936-964) writes `<{new_iri}>` for every `Form::Iri` use, so `<#a>` and
  `<other.ttl#b>` become `file:///…` URLs of this machine ("Expand to full
  IRI" in `refactor.rs` has the absolute form by design and is not
  changed). A use that is not written absolute (`written_absolute`) is
  written relative to the base in scope at the use when the new IRI shares
  the base (the old text with its last segment or fragment replaced);
  when it does not, the rename is refused with the file and line.
  `renamed_iri_at` (~:764) gets the same rule for the IRI it prepares.
- **B8.** For a `Form::PName` use the new name is shortened from scratch
  (`scope.at(span.start).write(new_iri)` ~:958). It first tries the use's
  own prefix: its namespace at the use is a prefix of the new IRI and the
  rest is a `PN_LOCAL`; else the scope's choice, as today.
- **S6-5.** `owx::base_at` (`src/features/navigation/owl/owx.rs`
  ~:183-228) returns `None` when the text has no `xml:base`, and `written`
  (~:107-114) then writes an absolute `file:` IRI for `IRI="#A"`. It falls
  back to the document URL, as the reader resolves, in one forward pass
  over the open elements (this also closes item 1 of issue #155).

**Blocked by:** 07 (same loop of `rename_term`). **Status:** done.
**Size:** M.

Files: **`src/features/navigation.rs`** (~:764-783, ~:936-964 and tests), `src/features/navigation/owl/owx.rs` (~:97-114, ~:183-228 and tests), `test/resolve-rename.test.mjs`, `test/owx-editor.test.mjs`.

- [ ] Red first: `tests/rename_oracle.rs` case `a_relative_iri_stays_relative` (`<#a> <#p> <other.ttl#b> .`, rename `#a`: the text has `<#new>`; no `file:` appears; the graph is `old ↦ new`). Fails on the base.
- [ ] A rename to an IRI outside the base is refused, not written absolute.
- [ ] Red first: `src/features/navigation.rs` test `a_renamed_name_keeps_its_prefix` (two prefixes for nested namespaces; a use written with the longer name keeps it when it can).
- [ ] Red first: `src/features/navigation/owl/owx.rs` test `a_relative_iri_without_xml_base_stays_relative`, and the same as a `tests/rename_oracle.rs` case.
- [ ] Round trip: each case renames back and gets the first texts.
- [ ] fmt, clippy, lib unit tests, `test/resolve-rename.test.mjs`, `test/owx-editor.test.mjs`, `tests/rename_oracle.rs`, `cargo test --test chaos`.
