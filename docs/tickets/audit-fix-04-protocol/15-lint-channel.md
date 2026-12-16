# 15: The lint channel lists every fact a cross-file lint reads

**What to build:** two findings where a lint in one document reads facts of
another document that `Changes` does not list, so `described_generation`
does not move: no republish, no refresh, and a pull with the old result ID
says "unchanged".

- `B2/T5/b2-T5-1`: the SHACL lint reads `sh:path` and class membership of
  shapes described elsewhere (`path_elsewhere` and `is_known_class`,
  `src/features/shacl_lint.rs` ~:317-341), and the SKOS checks read
  hierarchy membership (`orphans`, `src/features/skos_structure.rs` ~:235).
  Adding `sh:path`, `rdf:type` or `skos:broader` to a subject that is
  already described changes none of the tracked states. The existing
  tracking is limited to terms (`touched_iris`, `src/knowledge/update.rs`
  ~:68-76), and these subjects need not be terms. Add a diff, not limited to
  terms, of the facts these checks read per subject (has `sh:path`; its
  types; its `skos:broader`, `narrower`, `topConceptOf` and `hasTopConcept`
  links), and list the subject in `Changes.iris` when one changes.
  `features::kept` (`src/features/kept.rs` ~:170-200) re-checks only listed
  IRIs, so the list must be complete for these lints.
- `B2/T5/b2-T5-3`: a prefix is listed in `Changes.prefixes` only when one
  of its bindings crosses zero (~:443-457). The undeclared-prefix fix offers
  the namespace most files use (`prefix_candidates`,
  `src/features/quickfix.rs` ~:138); when the majority changes without a
  zero crossing, the fix keeps the losing namespace. List the prefix when
  its most used namespace changes.

**Blocked by:** 13 (lock: `src/knowledge/update.rs`, the same functions).
**Status:** done (b08c9daa, 24f6c2f8). **Size:** M (about 140 lines; `B2/T5/b2-T5-1` is about
120 of them, in `facts.rs` and `update.rs`).

Files: `src/knowledge/facts.rs`, `src/knowledge/update.rs` (~:54-148, ~:164-200, ~:443-457, ~:482-558), `src/knowledge/tests.rs`, `test/shacl-lint.test.mjs`, `test/lint.test.mjs`, `test/knowledge.test.mjs`.

- [ ] Red first, `B2/T5/b2-T5-1`: `test/shacl-lint.test.mjs`, "a path added in another file clears shacl-missing-path here", beside "shacl-missing-path: typed sh:PropertyShape without sh:path" (~:77): `A: ex:S a sh:PropertyShape .`, `B: ex:S ex:p ex:o .` with the predicate changed to `sh:path`; A's finding goes, and a pull with A's old result ID is a full report. Fails on `main` before the fix. Repro: `$SP/audit3/repro/b2-T5/deps.mjs`.
- [ ] The same shape for a SKOS hierarchy link, in `test/lint.test.mjs` (a new test with two open documents): a `skos:broader` added in B clears the orphan finding in A.
- [ ] Red first, `B2/T5/b2-T5-3`: `test/knowledge.test.mjs`, "the prefix fix follows the namespace most files use", beside "undeclared sd: outside the prefixes.ttl scope prefers the project's binding, then W3C" (~:38): `ex:` bound to `/a/` in two files and `/b/` in one; one `/a/` becomes `/b/`; the offered fix names `/b/`, and a pull with the old result ID is a full report. Fails on `main` before the fix. Repro: `$SP/audit3/repro/b2-T5/matrix.mjs`.
- [ ] `src/knowledge/tests.rs`, beside `described_generation_moves_when_a_term_changes_kind` (~:1057): the generation moves for each new fact kind and does not move for an edit that changes none of them.
- [ ] The class test is the refresh oracle of ticket 18. The keystroke rows of `bench/perf.mjs` do not move, and `timing_` tests of `src/knowledge/` stay green (the diff is over the subjects the edit touched).
- [ ] fmt, clippy, lib unit tests, `timeout 120 node --test --test-timeout=30000 test/shacl-lint.test.mjs test/knowledge.test.mjs test/lint.test.mjs`.
