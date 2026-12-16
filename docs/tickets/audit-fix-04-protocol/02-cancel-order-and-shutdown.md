# 02: A cancel stops the request before it, and shutdown answers every run

**What to build:** two findings in the main loop's handling of a batch
(`Server::step`, `src/server.rs` ~:826-884, and `shutdown`, ~:936-977).

- `B2/T6/b2-T6-9`: `step` builds one set of cancelled ids for the whole
  batch (~:834), adds to it by look-ahead (~:839-844) and tests each request
  against it (~:857-864). Message order is lost: a `$/cancelRequest` for an
  answered request also cancels a later request that reuses the id. A request
  is cancelled only by a cancel that comes after it in the input: test the
  rest of the batch (and the look-ahead, which appends behind) at the
  request, and delete the batch-wide set. The inline copy of the cancelled
  response (~:857-864) becomes a call of `cancelled()` (~:607-613); the third
  copy, in `run_query.rs` (~:539-545), calls it too (plan item O7).
- `B2/T6/b2-T6-10`: `shutdown` calls `self.queries.cancel_all()` (~:942),
  which only sets flags (`src/extensions/run_query.rs` ~:278-283). The
  shutdown loop never reads `done_rx`, so a pending `turtle.runQuery` gets
  no response. `cancel_all` stops each run with the existing `stop` and
  answers its request as `cancel` (~:468-473) does, before the `shutdown`
  reply, as the held hover is answered (~:944-946). It does not wait for the
  query thread.

**Blocked by:** 01 (lock only: `src/extensions/run_query.rs`). **Status:**
done (ac311884). **Size:** S (about 40 lines; one set and two copied builders go).

Files: `src/server.rs` (`cancelled` ~:607-613, `step` ~:826-884, `shutdown` ~:936-947), `src/extensions/run_query.rs` (`cancel_all` ~:278-283, ~:539-545), `src/server/tests.rs`, `test/query-lsp.test.mjs`.

- [ ] Red first, `B2/T6/b2-T6-9`: `src/server/tests.rs` (`threaded()`, the inbox filled by hand as `shutdown_waits_for_exit_and_says_how_it_ended`, ~:920, does), `a_cancel_does_not_reach_a_later_request_with_the_same_id`: `workspace/symbol`, `$/cancelRequest` for an id already answered, then `documentSymbol` with that id, in one batch: the last gets a result. Fails on `main` before the fix (`-32800`). Repro: `$SP/audit3/repro/b2-T6/state.mjs`.
- [ ] Red first, `B2/T6/b2-T6-10`: `test/query-lsp.test.mjs`, "shutdown answers a running query before it answers itself", beside "a slow query stops at the time limit, and typing is answered meanwhile" (~:154). Fails on `main` before the fix (replies 0, 3, 9 only). Repro: `$SP/audit3/repro/b2-T6/lifecycle.mjs`.
- [ ] `test/protocol.test.mjs`, "a request cancelled in the same batch gets RequestCancelled" (~:156), stays green: a cancel after its request still cancels it without running it.
- [ ] Class test: `src/server/tests.rs`, `every_request_in_a_batch_gets_exactly_one_response`: a table of batches (cancel before, after and between two uses of one id; a cancel for an unknown id; a running query, then `shutdown`; a held hover, then `shutdown`; a query whose thread cannot start) with the expected response per id written by hand: one response each, cancelled only where a cancel follows.
- [ ] fmt, clippy, lib unit tests, `timeout 120 cargo test --release --locked --test server_lifecycle`.
