# 01: A query run publishes its file only when the server accepts it

**What to build:** two findings in `State::start`, `execute` and `on_done`
of `src/extensions/run_query.rs`.

- `A1/A1/A1-14` (high): with Markdown delivery, the worker writes
  `<cache>/query-results/<stem>.md` itself (`execute` ~:617-687, the
  `Target::Folder` arm ~:672-679) after its only cancel check (~:651-657).
  The run-id check is in `on_done` (~:441-451), after the write. A replaced
  run that already passed the check overwrites the newer result, and no new
  `showDocument` follows. The worker writes a file of its own run
  (`<stem>.<run id>.md.tmp`, same folder); `on_done` renames it onto
  `<stem>.md` only in the accepted branch, and removes it in the stale
  branch. `std::fs` only.
- `A1/A1/A1-17`: `start` registers the run, begins progress and refreshes
  the lens (~:398-414), then starts the thread with `?` (~:419-434). When
  the start fails, the entry stays, and a later `turtle.cancelQuery` answers
  the same request a second time. On `Err`, call the existing `stop`
  (~:455-465) and drop its `Running` before the error is returned, as
  `extensions::on_thread` does (`src/extensions/mod.rs` ~:128-136).

**Blocked by:** none. **Status:** done (c443caba). **Size:** S (about 40 lines).

Files: `src/extensions/run_query.rs` (`Job` ~:208-221, `start` ~:383-436, `on_done` ~:441-451, `execute` ~:617-687, tests ~:849-), `src/server/tests.rs`.

- [ ] Red first, `A1/A1/A1-14`: `src/extensions/run_query.rs` tests, `a_replaced_run_never_writes_over_the_newer_result`, beside `a_run_writes_the_results_document` (~:857): run 1 and run 2 for one document; run 2 is accepted first, then run 1's outcome arrives. The results file holds run 2's text, and no `.tmp` file is left. Fails on `main` before the fix (run 1's text). Repro (a race): `$SP/audit2/repro/astra-A1/rerun.mjs`.
- [ ] Red first, `A1/A1/A1-17`: `src/server/tests.rs`, `a_query_thread_that_cannot_start_answers_its_request_once`, beside `a_shacl_thread_that_cannot_start_stops_the_validation_and_says_why` (~:985): `turtle.runQuery` inside `crate::worker::failing_starts`, then `turtle.cancelQuery`: one response for the request, progress ended, no Cancel lens. Fails on `main` before the fix (two responses).
- [ ] Class test: `src/extensions/run_query.rs` tests, `whatever_order_outcomes_arrive_in_the_file_is_the_last_accepted_run_s`: for three runs and every order of their outcomes (six orders) with a cancel at each point, the file is the newest accepted run's, each request has exactly one response, and the cache folder holds no temporary file.
- [ ] `timeout 120 node --test --test-timeout=30000 test/query-lsp.test.mjs` ("a second run replaces the first; $/cancelRequest stops a run" stays green). fmt, clippy, lib unit tests.
