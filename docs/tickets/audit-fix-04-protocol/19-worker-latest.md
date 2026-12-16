# 19: One "newest job wins" worker (`worker::Latest`)

**What to build:** a refactor with no audit ID (plan items O2 and O7).
Three worker threads are the same loop written three times: take jobs from
a channel, drop all but the newest, run it, send the outcome, and let the
owner ask "is this outcome still current":

- SHACL: `src/features/shacl_validate.rs` ~:148-214, with its bookkeeping
  in `src/server/shacl.rs` ~:26-140;
- reasoning: `src/reasoning/worker.rs` ~:89-127, with
  `src/server/reasoning.rs` ~:30-174;
- workspace diagnostics: `src/server/workspace_diagnostics.rs` ~:262-297,
  with `State` ~:70-84 and `stop_running` ~:208-232.

Add `worker::Latest<Job, Outcome>` to `src/worker.rs`: the job sender and
the lazy thread start, the drain to the newest job, a generation counter and
`is_current`, a "superseded" check the job can poll, the `Feed` of outcomes
and `gone()`. Move the three onto it and delete their loops and their
generation, feed and `gone` bookkeeping. The reasoning worker keeps its
`turbowl::Cancel`, built from the check `Latest` gives it (`Until`,
`src/reasoning/worker.rs` ~:149-175, already wraps a closure). `panic_text`
(`src/worker.rs` ~:14-19) becomes `pub(crate)`, and its two copies
(`src/features/shacl_validate.rs` ~:217-222, `src/reasoning/diagnostics.rs`
~:377-381) go. The imports worker (`src/imports/worker.rs` ~:58-102) has a
debounce and merges superseded jobs; it stays as it is.

No finding of this PR needs this ticket, and it blocks none. **Open choice
04-D:** recommended: build it here, last before the close-out, because it
removes about 60 to 100 lines net and the plan lists it for this PR. If the
maintainer wants the PR smaller, move it to PR 12 unchanged.

**Blocked by:** 17 (lock: `src/server/shacl.rs`, `src/server/reasoning.rs`,
the two outcomes) and 21 (lock: the `Mirror::sync` call inside the
workspace-diagnostics loop). `src/server/workspace_diagnostics.rs` is also edited by
`audit-fix-03` (`wsdiag_closed`, ~:475-505; other functions). **Status:**
moved to PR 12 (decision 04-D: it closes no finding and was not started; see
the README). **Size:** M by what is new (about 130 lines added), L by the count of
changed lines (about 200 more are deleted; the net change is negative). It
is one ticket because the three loops must move to the one type together;
each caller moves in its own commit.

Files: `src/worker.rs`, `src/features/shacl_validate.rs` (~:148-222), `src/server/shacl.rs`, `src/reasoning/worker.rs` (~:89-127), `src/reasoning/diagnostics.rs` (~:377-381), `src/server/reasoning.rs`, `src/server/workspace_diagnostics.rs` (~:70-84, ~:208-232, ~:262-297).

- [ ] First, before any caller moves: `src/worker.rs` tests, `latest_runs_the_newest_job_and_reports_only_current_outcomes`, a state-machine test with `Spawn::Inline` and with a thread held by a channel: submit while idle, submit twice while running (the middle job never runs), supersede a running job (its poll turns true, its outcome is not current), a job that panics (the outcome says so, the next job runs), a thread that cannot start (`failing_starts`), drop while running.
- [ ] Each caller moves in its own commit, and the tests that hold its behaviour stay green without edits: `a_shacl_thread_that_cannot_start_stops_the_validation_and_says_why` (`src/server/tests.rs` ~:985), `test/shacl-validate.test.mjs`, `test/reasoning.test.mjs`, `test/workspace-diagnostics.test.mjs`, `src/server/review_tests.rs`, `tests/server_lifecycle.rs`.
- [ ] After the third caller: no `try_recv` drain loop, no private generation counter for these three, and one `panic_text` (`grep` shown in the PR).
- [ ] `timing_a_run_stops_at_its_time_limit_and_hover_keeps_the_last_result` (`src/reasoning/worker.rs` ~:1110) and the two `…-typing` rows of `bench/perf.mjs` do not move.
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, `timeout 120 cargo test --release --locked --test chaos`.
