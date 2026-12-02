# 11: A quick fix edits only the text its diagnostic described

**What to build:** spec pattern 1 (Rust quick fixes). An exact position
conversion beside `offset_in` (`src/analysis.rs` ~:812-841) on `Analysis` and
the SPARQL analysis: `None` when the range does not convert back to the same
position. `src/features/quickfix.rs` (the six clamped `offset(...)` calls,
~:323-399) and `src/sparql/features/actions.rs` (~:82-118) use only it, then
check per code: prefix codes need a declaration with that exact span still
unused or still a duplicate; `FixData::Replace` gets a `was` field and is
refused when the text under the range differs (no `was`, no fix);
undeclared-prefix codes need an exact position. The Replace producers fill
`was`: `src/features/diagnostics.rs` (~:121), `src/features/lint.rs`
(~:350), `src/features/curation.rs` (~:673). A3-5: `refactor::resolve`
checks `has_prefixes()`, not `writes()` (`src/features/refactor.rs` ~:138).

**Blocked by:** none. **Status:** ready-for-agent

Files: **`src/analysis.rs`** (the position conversion only), `src/features/quickfix.rs`, `src/sparql/features/actions.rs`, **`src/features/diagnostics.rs`** (~:118-125 only), `src/features/lint.rs`, `src/features/curation.rs`, **`src/features/refactor.rs`** (~:138 only).

- [ ] `src/features/quickfix.rs` tests (helpers `fixes`, `applied`): the diagnostics of `@prefix p: <urn:p:> .` replayed on the text `<urn:s> <urn:p> 1 .` give no action; a Replace diagnostic whose text changed gives no action; unchanged text still gets its fix.
- [ ] `src/sparql/features/actions.rs` test: the same for a query.
- [ ] `src/features/refactor.rs` test for A3-5.
- [ ] fmt, clippy, lib unit tests, `test/code-actions*.test.mjs` (or the protocol file that covers quick fixes), `cargo test --test chaos`.
