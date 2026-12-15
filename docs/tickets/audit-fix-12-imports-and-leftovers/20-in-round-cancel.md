# 20: Placeholder: a reasoning run stops inside a round (PR 04's ticket 22, if it moves)

**What to build:** nothing, unless PR 04 hands it over. PR 04 (wave B)
has one part that needs TurbOWL's cancel inside a round
(`abhishekkundu25/turbowl#22`, not merged; the pin is `turbowl` v0.2.3,
`Cargo.toml` ~:50): its ticket 22,
[A reasoning run stops inside a round](../audit-fix-04-protocol/22-in-round-cancel.md).
That ticket says it "can move to PR 12 unchanged": no finding of PR 04
needs it and no other ticket is blocked by it. If turbowl#22 is not
released when PR 04's other tickets are done, PR 04's close-out moves it
here, and this file is replaced by that ticket's text (its red test
`timing_a_run_of_one_long_round_stops_at_its_time_limit`, the pin in
`Cargo.toml`, `Cargo.lock` and `web/engine/Cargo.lock`, the Run query
cancel test).

- If PR 04 landed its ticket 22: this ticket is closed as "done in
  PR 04".
- If turbowl#22 is still not released when this PR's other tickets are
  done: this ticket moves on, unchanged, to the next release's list, and
  the close-out says so. It blocks nothing here.
- PR 10's `check` reasoning step (its ticket 12) does not wait for it:
  without the cancel inside a round a CLI run can pass its 10 s limit by
  one round.

PR 04 also names its tickets 19 (`worker::Latest`) and 21 (the knowledge
mirror) as able to move. They are not planned here. If they move, each
comes as its own file, unchanged; 19 would then be the place to put the
import worker of ticket 06 on `worker::Latest`, which PR 04 lists as a
follow-up. A moved ticket 19 edits `src/features/shacl_validate.rs`,
`src/server/shacl.rs` and `src/reasoning/worker.rs`, which PR 10 edits in
this wave: it is built after PR 10 is merged, with ticket 19 here.

**Blocked by:** the release of turbowl#22 (outside this repository), and
PR 04's close-out moving the ticket. **Status:** todo (placeholder).
**Size:** S (the pin and a test), as PR 04 states it.

Files (as PR 04's ticket 22 lists them): `Cargo.toml` (~:50), `Cargo.lock`, `web/engine/Cargo.lock`, `src/reasoning/worker.rs` (tests), `test/query-lsp.test.mjs`.

- [ ] The state is recorded in the README: "done in PR 04", "moved here and done", or "moved on: turbowl#22 not released".
- [ ] If moved here and done: every acceptance line of PR 04's ticket 22, and `test/versions.test.mjs`.
