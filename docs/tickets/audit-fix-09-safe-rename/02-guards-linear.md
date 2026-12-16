# 02: The broken-file guards of RDF/XML run in linear time

**What to build:** Track X. Findings: `A1/S4/S4-1`, `A1/A2/A2-18`. In
`src/rdfxml/rename.rs`:

- **S4-1.** `quoted_prefix_and_alone` (~:187-228) calls
  `alone(t, &old[cut + k..])`, a full scan of the text, once per
  occurrence of the quoted head. `blocked` (~:159) runs for every RDF/XML
  and OWL/XML document of the workspace on any rename
  (`src/features/navigation/owl.rs` ~:320 calls it too), so one broken
  file that quotes a short IRI 20,000 times blocks the server for 22
  seconds. The answer of `alone` is computed once per split point `k` (at
  most `tail.len()` of them).
- **A2-18.** Each refusal computes its line with `line` (~:100-107), a
  count from the start of the text, per occurrence. A refusal keeps its
  byte offset and priority; `plan` (~:291-320) computes the line once, for
  the refusal it reports.

**Blocked by:** none. **Status:** done. **Size:** S.

Files: **`src/rdfxml/rename.rs`** (~:32-48, ~:100-107, ~:187-228, ~:291-320 and tests).

- [ ] Red first: `src/rdfxml/rename.rs` test `timing_a_broken_file_that_quotes_a_shorter_iri_is_checked_in_linear_time` (the S4-1 input of `SP/audit2/fable/S4.md` with N and 2N quoted occurrences; `blocked`; `t(2N) <= 2.2 * t(N)`; the 20,000-occurrence input under 200 ms). Fails on the base (22 s).
- [ ] Red first: in the same file, `timing_a_refused_rename_counts_lines_once` (N and 2N occurrences that each refuse; `plan`; `t(2N) <= 2.2 * t(N)`). Fails on the base.
- [ ] The refusal reported, with its line and column, is the same as before for the existing tests (`a_broken_document_that_names_the_iri_blocks_a_rename` ~:1546, `a_rename_that_cannot_succeed_is_refused_where_it_starts` ~:1705, unchanged).
- [ ] `src/features/navigation/owl.rs` tests pass unchanged (the OWL/XML caller).
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, `test/resolve-rename.test.mjs`, `cargo test --test chaos`.
