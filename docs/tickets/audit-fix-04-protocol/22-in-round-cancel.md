# 22: A reasoning run stops inside a round (needs turbowl#22)

**What to build:** the one part of this PR that needs TurbOWL's cancel
inside a round (`abhishekkundu25/turbowl#22`, not merged; the pin is
`turbowl` v0.2.3, `Cargo.toml` ~:50). Today `reason_cancellable` checks the
cancel once per round (`src/reasoning/worker.rs` ~:149-175, ~:218; module
doc ~:4-6). A run that is superseded by an edit, or reaches its time limit,
ends at the next round boundary. The existing test
`timing_a_run_stops_at_its_time_limit_and_hover_keeps_the_last_result`
(~:1110) passes only because its input has many short rounds (see the doc of
`slow()`, ~:1055-1065). With one long round, a stale run keeps a core busy
and its results come late.

When turbowl#22 is released: move the pin to that release
(`Cargo.toml`, `Cargo.lock`, `web/engine/Cargo.lock`), pass the same cancel
check (no code change is expected in `Until`), and add the test that a
single-round input stops in time.

**This ticket can move to PR 12 unchanged.** No finding of this PR needs
it, and no other ticket is blocked by it. It adds one test to each of two
files other tickets also add tests to (`src/reasoning/worker.rs`, with 17
and 19; `test/query-lsp.test.mjs`, with 02), and no other ticket of this PR
edits `Cargo.toml` or the lock files. If turbowl#22 is not released when
this PR's other tickets are done, the close-out moves it.

**Blocked by:** the release of turbowl#22 (outside this repository).
**Status:** moved to PR 12, where ticket 20 holds it (turbowl#22 is not
released). **Size:** S (the pin, and a test).

Files: `Cargo.toml` (~:50), `Cargo.lock`, `web/engine/Cargo.lock`, `src/reasoning/worker.rs` (tests ~:1055-1135), `test/query-lsp.test.mjs`.

- [ ] Red first: `src/reasoning/worker.rs` tests, `timing_a_run_of_one_long_round_stops_at_its_time_limit`, beside `timing_a_run_stops_at_its_time_limit_and_hover_keeps_the_last_result` (~:1110): an input closed in one round (a long `owl:sameAs` or transitive chain, sized so the round takes about a second); with a limit of 100 ms the run ends within 150 ms, and a superseded run ends within 50 ms of the cancel. Fails on `main` before the pin moves (the run ends with the round).
- [ ] `test/query-lsp.test.mjs`: a Run query with `query.reasoning` on over the same input stops at `$/cancelRequest` within the same bound.
- [ ] `tools/check-vendor.sh` and `cargo deny check` pass with the new pin; `test/versions.test.mjs` passes.
- [ ] The reasoning rows of `bench/perf.mjs` do not move by more than the bench's gate (the cancel check inside a round must not cost a measurable part of a round).
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, `timeout 120 node --test --test-timeout=30000 test/reasoning.test.mjs`.
