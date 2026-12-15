# 09: Type and instance lists are built with a set beside them

**What to build:** spec decision 6, knowledge half. Findings:
`A1/A5/A5-8`, `B2/T2/T2-15`, `B2/T4/b2-T4-5`. Three lists keep their order
and test `Vec::contains` while they grow: `Knowledge::related_by_doc`
(`src/knowledge/read.rs` ~:294-320, the test at ~:313) behind Go to
Implementation; `Knowledge::collect` (~:520-537) behind `Knowledge::types`
(~:164), which `semantic::classify` (`src/features/semantic.rs` ~:416-435)
calls for one token; `ranking::superclasses`
(`src/features/completion/ranking.rs` ~:513-529). Each gets an
`FxHashSet` for membership, as `collect_objects` in `read.rs` has.
`superclasses` and `ranking::types` (~:457-464) apply `MAX_CLASSES` to the
direct types too, not only while adding inherited ones.

**Blocked by:** none. **Status:** todo. **Size:** S.

Files: **`src/knowledge/read.rs`** (~:294-320, ~:520-537; ticket 06 edits ~:435-449), `src/features/completion/ranking.rs` (~:457-464, ~:513-529 and tests), `src/knowledge/tests.rs`, `src/features/semantic.rs` (tests only).

- [ ] Red first: `src/knowledge/tests.rs` test `timing_the_instances_of_a_class_by_document_are_linear` (N and 2N instances in one document; `related_by_doc`; `t(2N) <= 2.2 * t(N)`). Fails on the base.
- [ ] Red first: `timing_the_types_of_a_subject_are_linear` (N and 2N direct types; `Knowledge::types`), and in `src/features/semantic.rs` tests `timing_a_one_token_range_is_linear_in_the_subjects_types` through `semantic::range`.
- [ ] Red first: `src/features/completion/ranking.rs` test `timing_predicate_ranking_with_many_direct_types_is_linear`, and `direct_types_are_capped_as_inherited_ones_are`.
- [ ] The order of every list is as before: the existing tests of `related_by_doc`, `types` and the ranking pass unchanged; `test/completion-ranking.test.mjs` unchanged.
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, `test/completion-ranking.test.mjs`, `test/lsp.test.mjs`.
