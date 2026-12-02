# 04: SHACL meter: every constraint loop bounded

**What to build:** spec pattern 4. New `src/shacl/validate/meter.rs` (child of
`validate`): `Sink { out, room }`, `Run::poll`, `Run::charge`, and
`Run::each(&Values, &mut Sink, f)` over an opaque `Values`. It replaces the
`emit`/`each` closures (~:1219-1240), the cap check in `check` (~:1197-1204)
and the room/cap code in SHACL-SPARQL (~:1517-1523, ~:1584-1587). Charge:
`sh:lessThan` inner loop (A7-1, ~:1321-1333), `sh:closed` over `g.out(x)`
(~:1411), `supers` (A7-10, ~:1105-1121), `sh:uniqueLang` (a map, ~:1292-1301).
Poll only: the other per-value loops. A7-3: `path_at` (`src/shacl/model.rs`
~:257-293) carries a visiting set and `MAX_PATH_NODES` (about 1024) and gives
`Path::Invalid`; the failure message says "too large". A7-11: the placement
in `src/features/shacl_validate.rs` (`Placer`, ~:496-508, ~:691-713) indexes a
row once per `(focus, path, inverse)` and polls `cancelled()` every 256
results. SHACL-SPARQL (`src/shacl/sparql.rs` ~:449) sets
`with_max_kept_tuples` and maps "kept too many" to a failure.

**Blocked by:** none. **Status:** ready-for-agent

Files: `src/shacl/validate.rs`, `src/shacl/validate/meter.rs` (new), `src/shacl/validate/tests.rs`, `src/shacl/model.rs`, `src/shacl/sparql.rs`, **`src/features/shacl_validate.rs`** (`Placer` and its loop only; not the dedup at ~:293-316), `src/features/shacl_lint.rs` (a test only).

- [ ] `src/shacl/validate/tests.rs`: `sh:lessThan` with 3,000 × 3,000 values and `results: 10` gives `(10, capped)` quickly (beside `core_results_stop_at_the_budget_too`); a table test with an exhaustive `match` on the constraint enum, no wildcard, runs each constraint on a large input with `Budget { steps: 10_000, results: 3 }` and a counting cancel, and expects capped, cut or cancelled within N polls.
- [ ] `src/shacl/model.rs` tests: `_:a sh:alternativePath ( _:a _:a )` gives an invalid path, fast; a `src/features/shacl_lint.rs` test reports it.
- [ ] `src/features/shacl_validate.rs`: 20,000 ill-typed values on one row place in linear time (a count or `timing_` test beside `timing_results_past_the_budget_are_one_note`).
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_shacl` (or the SHACL suite the repo has), `test/shacl-validate.test.mjs`.
