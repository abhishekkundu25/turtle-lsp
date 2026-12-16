# 01: One fix round applies every fix that does not conflict

**What to build:** spec decision 1, the `EditTransaction`. A file with 30
undeclared well-known prefixes is fixed by one `check --fix`; many
independent fixes cost linear time; a run that stops with fixes left says
so. Findings: `A1/S10/S10-2`, `B2/T3/b2-T3-12`. In `src/batch.rs`,
`fix_all_in` (~:447-512) replaces `taken: Vec<(usize, usize, usize,
String)>`, the pairwise clash scan (~:490-497) and the `replace_range` loop
(~:505-508) with a private `EditTransaction`: edits per file sorted by
start; `add` takes a fix whole or not at all; two inserts at one offset both
go in, in diagnostic order, unless they are the same edit: an edit equal
in file, range and text to one already taken is that edit again (two uses
of one undeclared prefix each offer the same declaration, because
`Input::fixes` asks `for_diagnostic` per diagnostic and the "one fix per
missing prefix" rule lives only in `quickfix::code_actions`), and a fix
whose edits are all taken already is neither applied nor counted.
Non-empty ranges that overlap or touch still wait for the next round; an
edit that writes the text already there is dropped and not counted;
`commit` builds each changed text once.
`FixOutcome` (~:235) gets `pub(crate) left: usize`; `cli::check::run`
(`src/cli/check.rs` ~:90-98) prints `N fixable problems left; run check
--fix again` on stderr when it is not 0. `MAX_FIX_ROUNDS` (~:42) stays.

**Blocked by:** none. **Status:** todo. **Size:** M (about 120 source lines,
most of them the transaction; the loop gets shorter).

Files: **`src/batch.rs`** (~:42, ~:235-240, ~:447-512 and tests), `src/cli/check.rs` (~:90-98 only), `test/cli.test.mjs`.

- [ ] Red first: `src/batch.rs` test `thirty_undeclared_prefixes_are_declared_by_one_fix_all` (30 distinct well-known prefixes used in one Turtle file; after one `fix_all`, `analyse` reports no `undeclared-prefix`). Fails on the base: 20 are declared.
- [ ] Guard: `src/batch.rs` test `many_uses_of_one_undeclared_prefix_get_one_declaration` (50 uses of `foaf:` and 50 of `dct:` in one file: after one `fix_all` the text has exactly one `@prefix foaf:` line and one `@prefix dct:` line, and `applied` is 2). Green on the base (the clash rule drops the repeats); it must stay green with the new rule.
- [ ] Red first: `test/cli.test.mjs` "check --fix: more than 20 fixes at one place are applied in one run" (exit code, file text, then a second run prints no "Applied").
- [ ] `fixes_whose_edits_touch_are_applied_in_separate_rounds` (~:1573) still passes unchanged: touching removals wait a round.
- [ ] `src/batch.rs` test `a_fix_that_writes_the_same_text_is_not_counted`.
- [ ] `src/batch.rs` test `timing_independent_label_fixes_scale_linearly` (N and 2N spaced labels, `fix_all` with unsafe fixes, `t(2N) <= 2.2 * t(N)`). Fails on the base (ratio near 4).
- [ ] `test/cli.test.mjs`: a run stopped by the round cap prints the "left" line and exits as before (a fixture whose fix produces a new fix each round; if none can be built from real fixes, a `src/batch.rs` unit test on `FixOutcome.left` through `fix_all` with a settings-made case, and this line says so).
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, `test/cli.test.mjs`, `cargo test --test chaos`, `web/test/engine.test.mjs` (the browser's Fix all).
