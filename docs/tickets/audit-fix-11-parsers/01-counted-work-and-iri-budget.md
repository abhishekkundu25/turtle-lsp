# 01: A work counter every reader's test can use; one pair of IRI budget constants

**What to build:** spec decision 1, a seam with no finding of its own.
Tickets 04, 06, 16, 18 and 19 need two things that exist only for
OWL/XML today.

- The lib test binary counts allocations per thread
  (`src/owx/timing.rs`, module `work` ~:176-262, `pub(in crate::owx)`;
  PR #219 put it over mimalloc). It becomes visible to every module's
  tests (`pub(crate)`, still `cfg(test)`), with its two helpers ("count
  the allocations of this closure", "is the count linear in N"). No
  product code changes.
- The IRI budget of a parse (`IRI_BYTES_PER_BYTE`, `MIN_IRI_BYTES`) is
  written two times, in `src/rdfxml/grammar.rs` (~:145-151) and
  `src/ofn/rdf.rs` (~:136-141). The pair moves to `src/syntax/mod.rs`
  (both readers may name only `syntax`) and the two copies are deleted;
  ticket 06 gives JSON-LD the same budget.

**Blocked by:** none. **Status:** todo. **Size:** S (moves only).

Files: **`src/owx/timing.rs`** (visibility of `work`), `src/syntax/mod.rs`, **`src/rdfxml/grammar.rs`** (~:145-151), **`src/ofn/rdf.rs`** (~:136-141), `src/owx/reader.rs` (imports, if it names the constants).

- [ ] No behaviour changes: `the_iris_a_parse_makes_are_bounded` (`src/rdfxml/grammar/tests.rs`), `a_source_s_iris_are_charged_to_the_iri_budget` and `the_mapping_stays_in_proportion_to_the_text` (`src/ofn/rdf_tests.rs`) pass unchanged.
- [ ] A test in `src/jsonld/mod.rs` counts the allocations of one small `jsonld::parse` through the shared counter and gets a number above zero (it shows the seam works outside `owx`; ticket 18 replaces it with the real test).
- [ ] `grep -rn "IRI_BYTES_PER_BYTE: \|MIN_IRI_BYTES: " src` shows one definition each; the `boundaries` test passes.
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time (the `owx::timing` ones among them).
