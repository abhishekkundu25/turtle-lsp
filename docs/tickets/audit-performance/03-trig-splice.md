# 03: TriG splices past statement 64; the column check comes first

**What to build:** A1-9: in `src/syntax/splice.rs` (~:937-948) the indent
loop runs with `.take(MAX_INDENT_SCAN)` and returns `Unsure` only when no
indent was found and the block is longer than the limit. A1-10: in
`LineStarts::offset` (`src/analysis.rs` ~:884-889) the column check runs
before the ASCII line skip.

**Blocked by:** none in phase 2. **Status:** ready-for-agent

Files: `src/syntax/splice.rs`, **`src/analysis.rs`** (`LineStarts` only), **`src/workspace/tests.rs`** (one parse-path test).

- [ ] `src/syntax/splice.rs` test beside `trig_braces_fall_back_and_edits_inside_a_block_splice`: `ex:g {` with 100 statements, replace in statement 90: `Ok(())` (today `Fallback::Unsure`); a `ParsePath` test in `src/workspace/tests.rs` expects `Spliced`.
- [ ] An `analysis.rs` test for A1-10: a UTF-16 position on a long ASCII line converts with work bounded by the column.
- [ ] fmt, clippy, lib unit tests, `cargo test --test chaos`, `src/oracle.rs`'s incremental tests.
