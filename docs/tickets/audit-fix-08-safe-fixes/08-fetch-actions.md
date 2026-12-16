# 08: Import quick fixes for a whole document in linear time

**What to build:** Finding: `B2/T7/b2-T7-14`. `imports::fetch_actions`
(`src/imports/mod.rs` ~:613-640) searches `a.parsed.triples` from the start
for each diagnostic and converts a range per triple on the way. It builds,
on the first diagnostic that needs it, one map from the LSP range of each
`owl:imports` object to its IRI, and looks each diagnostic up in it.

**Blocked by:** none. **Status:** todo. **Size:** S.

Files: `src/imports/mod.rs` (~:613-640 and one test).

- [ ] Red first: `src/imports/mod.rs` test `timing_fetch_actions_scale_linearly`, beside `fetch_actions_are_offered_on_unresolved_web_imports` (~:911): N and 2N unresolved web imports, one request with all their diagnostics; `t(2N) <= 2.2 * t(N)`. Fails on the base.
- [ ] `fetch_actions_are_offered_on_unresolved_web_imports` passes unchanged; a request whose diagnostics hold no unresolved import returns no action.
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone, `test/imports.test.mjs`.
