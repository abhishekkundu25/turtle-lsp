# 06: The terms of a namespace are a range, whatever the namespace ends with

**What to build:** spec decision 4. Findings: `A1/A3/A3-10`,
`A1/A3/A3-13`, `B1/S5/S5b-5`. The knowledge index keeps the terms of each
namespace in hash containers that change on every keystroke
(`namespaces: FxHashMap<Iri, Namespace>`, `terms: FxHashSet<Iri>`,
`src/knowledge.rs` ~:169-175, ~:243). They stay as they are; the two
faults are in how they are asked.

- **A3-13.** The index is keyed by the namespace `vocab::split_namespace`
  (`src/vocab.rs` ~:161-183) cuts, which for `http://example.org/Part:1`
  is `http://example.org/Part:`. `Knowledge::terms_in`
  (`src/knowledge/read.rs` ~:435-449) answers a namespace that ends in
  `#`, `/` or `:` with one exact lookup and misses that term. For such a
  namespace it also reads the namespaces that extend it with a
  colon-ended tail (no `#` or `/` after it), as it already does for a
  namespace with another ending. `completion/ofn.rs` validates the rest
  of each IRI as a local name, as today.
- **A3-10.** For a namespace that ends elsewhere (OBO `…/obo/GO_`),
  `terms_in` filters every term of the parent namespace, and
  `completion/ofn.rs::terms` (~:139-146) asks once per prefix: P prefixes
  times T terms. A new `Knowledge::terms_by_namespace(&[&str])` beside
  `terms_in` answers several namespaces in one pass over each parent's
  terms (each term goes to the longest requested namespace that starts
  it). `terms` asks once for all its prefixes and gives each bucket to
  the candidate builder: `completion::namespace_terms_where`
  (`src/features/completion.rs` ~:366-450) has its body extracted into a
  function that takes the terms (its loop is `for iri in k.terms_in(ns)`
  at ~:412); the existing function calls it with `k.terms_in(ns)`, so no
  other caller changes.

**Decision D7(c):** recommended, `completion/ofn.rs::complete` (~:63)
passes the project's prefixes (`a.external`) as importable to
`prefix_candidates`, `prefixed_terms` and `local_name_candidates`
(~:129-138), as the well-known ones are, and the module doc (~:16-19) is
updated. If the maintainer says no: no code for S5b-5; the README says that
a `.ofn` file completes only its own and the well-known prefixes, and the
row closes as documented.

**Blocked by:** none. **Status:** done for `A1/A3/A3-10` and
`A1/A3/A3-13`; `B1/S5/S5b-5` moved to PR 06 (see the README). **Size:** S (about 70 lines; no
index change).

Files: **`src/knowledge/read.rs`** (~:435-449 and one new function after it; ticket 09 edits ~:294-320 and ~:520-537), **`src/features/completion.rs`** (`namespace_terms_where` ~:366-412, an extraction; ticket 07 edits `guess_kind`; PR 06 edits other functions), **`src/features/completion/ofn.rs`** (~:16-19, ~:63, ~:115-158; ticket 07 edits ~:264-290; PR 06 edits ~:97-102 and ~:222-232), `test/ofn-completion.test.mjs` is NOT edited (PR 06 owns it): the protocol case goes in `test/project.test.mjs` (project prefixes).

- [ ] Red first: `src/knowledge/tests.rs` test `terms_in_finds_local_names_with_a_colon` (`http://example.org/Part:1` is in `terms_in("http://example.org/")`). Fails on the base.
- [ ] Red first: `src/features/completion/ofn.rs` test `timing_completion_with_many_obo_prefixes_is_linear` (P and 2P `_` prefixes over N and 2N terms; `t(2) <= 2.2 * t(1)`), beside `timing_completion_in_a_large_functional_document_is_a_fraction_of_its_analysis`.
- [ ] Red first (D7c as recommended): `a_project_prefix_is_offered_and_declared_on_accept` (a `prefixes.ttl` with `ws:`; `Declaration(Class(ws:|` offers the workspace's `ws:` terms; the accepted item adds `Prefix(ws:=<…>)`).
- [ ] No field of `Knowledge` changes type: `tests/memory_growth.rs` and `cargo test --test chaos` pass unchanged; `node bench/perf.mjs --only big-functional` and `--only typed-completion` are not slower (the extraction in `completion.rs` moves no work).
- [ ] Turtle, SPARQL and XML completion give the same lists as before: `test/completion-ranking.test.mjs`, `test/rdfxml-completion.test.mjs`, `test/sparql-completion.test.mjs` pass unchanged.
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone, `test/project.test.mjs`, `test/ofn-completion.test.mjs`, `test/owx-completion.test.mjs`, `test/knowledge.test.mjs`.
