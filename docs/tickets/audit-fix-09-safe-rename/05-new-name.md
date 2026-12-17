# 05: The new name is read as one IRI, and the prepared name reads back

**What to build:** Track X, spec decision 2 "The new name". Findings:
`A1/S8/S8-2`, `A1/A4/A4-07`, `B2/T1/b2-T1-14`. In
`src/features/navigation.rs`:

- **S8-2.** `renamed_iri` (~:791-815) reads `prefix:local` whose prefix is
  not in scope as an absolute IRI (`None if is_scheme(p)` ~:807), so
  `foaf:name` with `foaf` undeclared is written `<foaf:name>` in every
  file. It refuses, with a message that names the prefix, when the part
  before the colon is a well-known vocabulary prefix or is declared in
  another document of the workspace; a registered scheme form (`urn:x`,
  anything with `://`) is still an absolute IRI. The unit table at
  ~:1030-1038 changes: `("nope:x", "nope:x")` stays (no such prefix
  anywhere), and the well-known and elsewhere-declared rows are added as
  refusals.
- **A4-07.** `checked_iri` (~:825-830) checks IRI syntax only. It also
  refuses an absolute IRI that dot-segment removal changes, with the test
  `refactor.rs` ~:265-272 already has.
- **b2-T1-14.** `prepare_iri_rename` (~:530-540) offers the raw relative
  spelling of a JSON-LD name, which `renamed_iri` then reads as a local
  suffix. The placeholder is one that `renamed_iri` reads back as the same
  IRI: `prepare_written`'s round-trip check (~:505-527) is applied to it,
  and a spelling that does not round-trip is offered as `<absolute IRI>`.
  The SPARQL `prepare_rename` (`src/sparql/features/rename.rs` ~:21-34)
  uses the same function for an IRI target.

**Blocked by:** 01a (the oracle harness). **Status:** done. **Size:** S.

Files: **`src/features/navigation.rs`** (~:505-540, ~:784-830 and the tests at ~:1030-1040), **`src/sparql/features/rename.rs`** (~:21-34, the IRI branch only; ticket 09 edits the prefix branch), `test/resolve-rename.test.mjs`, **`test/jsonld.test.mjs`**.

- [ ] Red first: `test/resolve-rename.test.mjs` "a new name with a well-known prefix that is not declared is refused" (`foaf:name` in a file with no `foaf:`; the response is an error; no `<foaf:name>` is written). Fails on the base.
- [ ] `urn:x:new` and `http://example.org/new` are still accepted.
- [ ] Red first: `src/features/navigation.rs` test `a_new_iri_that_dot_segments_change_is_refused` (`<http://example.org/a/../b>`).
- [ ] Red first: `tests/rename_oracle_jsonld.rs` case `the_prepared_name_sent_back_is_a_no_op` (the b2-T1-14 input: a relative `@id`; prepareRename, then rename with the placeholder unchanged: no edit, or edits that leave every graph equal). Fails on the base (the directory is doubled in every file). The same check runs for every case of both oracle files from now on.
- [ ] fmt, clippy, lib unit tests, `test/resolve-rename.test.mjs`, `test/jsonld.test.mjs`, `test/sparql-rename.test.mjs`, the two oracle files.
