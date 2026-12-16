# 12: Unrelated requests do not postpone a cross-file refresh

**What to build:** `B2/T6/b2-T6-14`. After every batch, `check_described`
(`src/server.rs` ~:917-924, called from `step` ~:877) compares the
knowledge index's `described_generation` with the last settled one and sets
`Timer::Described` (300 ms) again whenever they differ. A request every 90
ms then moves the deadline for ever: the diagnostics of an unchanged
document that another file just fixed never refresh. `Refresh`
(`src/server/refresh.rs` ~:26-27, ~:79-92) remembers the generation the
timer was armed for; `check_described` arms it only when the generation is
not that one. Edits that move the generation still debounce.

**Blocked by:** none. **Status:** done (a639827e, bc515d6b). **Size:** S (about 10 lines).

Files: `src/server/refresh.rs` (~:26-27, ~:79-92), `src/server.rs` (`check_described` ~:917-924), `tests/server_lifecycle.rs`.

- [ ] Red first: `tests/server_lifecycle.rs` (through `Embedded`: `handle`, `due_in_ms`, `tick`), `requests_that_change_nothing_do_not_move_the_refresh_deadline`, beside `the_timers_are_keyed_the_host_asks_when_the_next_is_due_and_firing_clears_it` (~:362): `a.ttl` uses a term that an edit of `b.ttl` then describes; sixteen `workspace/symbol` requests follow; `due_in_ms` never grows, and after the tick `a.ttl` is published clean. Fails on `main` before the fix (the deadline moves with each request). Repro: `$SP/audit3/repro/b2-T6/events.mjs`.
- [ ] A second edit inside the 300 ms does move the deadline (the debounce is kept): the same test's control.
- [ ] The class test is the refresh oracle of ticket 18 (its "under continuous requests" mode).
- [ ] The keystroke rows of `bench/perf.mjs` do not move. fmt, clippy, lib unit tests.
