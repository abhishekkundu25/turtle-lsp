# 10: Query rendering and the query request in linear time

**What to build:** spec decision 6, query half. Findings: `A1/A1/A1-15`,
`B2/T6/b2-T6-15`. `render::turtle` (`src/query/render.rs` ~:432-445) finds
each triple's predicate among the subject's earlier ones with
`preds.iter_mut().find(..)`; it keeps the ordered vectors and indexes the
position by (subject, predicate). `extensions::query::request`
(`src/extensions/query.rs` ~:161, the `wanted` list at ~:201-215) builds a
hash set to drop duplicate sources, drops the set, keeps a `Vec`, and
then tests every workspace document with `w.contains(&a.uri)`; it keeps
the set beside the ordered list (the order still decides the prefix choice
and the error messages).

**Blocked by:** none. **Status:** todo. **Size:** S.

Files: `src/query/render.rs` (~:425-450 and tests), `src/extensions/query.rs` (~:196-225 and tests), `test/query-request.test.mjs` (run only; ticket 05 edits it).

- [ ] Red first: `src/query/render.rs` test `timing_a_construct_with_many_predicates_on_one_subject_is_linear` (N and 2N predicates; `turtle`; `t(2N) <= 2.2 * t(N)`). Fails on the base.
- [ ] Red first: `src/extensions/query.rs` test `timing_a_request_over_many_files_is_linear` (N and 2N distinct sources with duplicates; the part of `request` before the worker starts).
- [ ] The rendered Turtle of the existing render tests is byte-equal; a request that names one file twice still reads it once and reports errors in the order given.
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, `test/query-request.test.mjs`, `test/query-lsp.test.mjs`, `test/query-cli.test.mjs`.
