# 03: One iterator finds the runs of directives

**What to build:** spec decision 2. Findings: `A1/S8/S8-6` (with its
duplicate `A1/A4/A4-15`), `B2/T3/b2-T3-11`, `B2/T3/b2-T3-9`.
`features::prefixes` gets one `pub(crate)` iterator over the runs of
directives of a Turtle-family document: a run ends at the first statement;
comments inside it, also between `@base` or `VERSION` and its value, do not
end it; it advances one cursor over `a.parsed.prefixes` with the tokens.
Callers: `refactor::leading_block` (`src/features/refactor.rs` ~:573-616)
takes the first run, which removes the `decls.iter().find` per prefix
(~:591) and the stop at a comment inside `@base`; `symbols::folding_ranges`
(`src/features/symbols.rs` ~:336-352) folds each run alone; the `prefixes`
symbol in `document_symbols` (~:36-49) covers the first run.

**Blocked by:** none. **Status:** todo. **Size:** M.

Files: **`src/features/prefixes.rs`** (one new function after `declarations_edit` ~:456-495, and tests), **`src/features/refactor.rs`** (~:573-616; PR 08 edits ~:138-164, ~:311-325, ~:431-473), **`src/features/symbols.rs`** (~:36-49, ~:336-352), `test/display.test.mjs` (`test/refactor.test.mjs` is run, not edited: PR 08 adds tests there).

- [ ] Red first: `src/features/symbols.rs` test `each_run_of_declarations_folds_alone` (`@prefix a: <urn:a:> .\n<urn:s> <urn:p> 1 .\n@prefix b: <urn:b:> .\n`: no fold and no symbol range holds line 1). Fails on the base.
- [ ] Red first: `src/features/refactor.rs` test `a_comment_inside_base_does_not_hide_organise`, beside `organise_keeps_the_file_header_when_dropping_or_sorting_prefixes` (~:935): `@base # why\n <http://example.org/> .` then unsorted prefixes still gets Organise prefixes.
- [ ] Red first: `timing_organise_with_many_declarations_is_linear` (N and 2N declarations; offering the action; `t(2N) <= 2.2 * t(N)`).
- [ ] The organise tests of #227 (`organise_refuses_unsafe_or_useless_edits` ~:976 and the header tests) pass unchanged.
- [ ] `test/display.test.mjs`: the fold case over `textDocument/foldingRange`; `test/refactor.test.mjs` passes unchanged.
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone, the two Node files, `cargo test --test chaos`.
