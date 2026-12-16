# 20: The main loop does not wait for a proof, or validate after a query edit

**What to build:** two performance items of the plan with no audit ID (P8
and the open half of P6). Both are small and in separate places.

- **P8:** a hover on a term whose proof search is running blocks the main
  loop for up to 200 ms: `Shared::inferred_types`
  (`src/reasoning/state.rs` ~:346-351) does `try_recv`, then
  `recv_timeout(wait)`, and the server path passes `HOVER_WAIT`
  (`src/features/hover.rs` ~:124; the constant, `state.rs` ~:41). The
  waiting that follows is already off the main loop (`Hovers::hold`,
  `src/server/hovers.rs` ~:66-88; `held_hover_woken`, `src/server.rs`
  ~:760-780). The wait becomes a parameter: `features::hover::hover_or_wait`
  (~:29) and `Session::hover_or_wait` (`src/ide/display.rs` ~:32) take it,
  and the two server call sites pass it (the hover arm of `request`,
  `src/server.rs` ~:1658-1684, and `held_hover_woken`, ~:768): zero for the
  threaded server, so the hover is held at once and answered when the search
  ends; `HOVER_WAIT` for the inline server, which keeps its behaviour.
- **P6:** a `didChange` of a SPARQL document arms the SHACL typing timer
  (`src/server.rs` ~:1057-1060), and SHACL then validates data that did not
  change. Reasoning is already skipped for it (~:1063-1065; test
  `a_sparql_document_does_not_rerun_reasoning`, `src/server/tests.rs`
  ~:358). The timer is set only for a document that feeds the data
  (`feeds_reasoning`, ~:2102).

**Blocked by:** none. **Status:** done (07e02a0b). **Size:** S (about 15 lines).

Files: `src/features/hover.rs` (~:29, ~:124), `src/ide/display.rs` (`hover_or_wait` ~:32-50: the wait it passes), `src/server.rs` (~:768, ~:1057-1060, the hover arm ~:1658-1684), `src/server/tests.rs`, `test/reasoning-hover.test.mjs`.

- [ ] Red first, P8: `test/reasoning-hover.test.mjs`, "a request sent with a hover on a term still being proved is answered at once", beside "a hover whose proofs take long is answered once they are found, not told to hover again" (~:156): a hover and a `documentSymbol` written together while a proof search runs; the `documentSymbol` answer comes in under 20 ms (best of five), and the hover is answered with its proof when the search ends. Fails on `main` before the fix (about 200 ms).
- [ ] Red first, P6: `src/server/tests.rs`, `a_sparql_edit_does_not_validate_again`, beside `a_sparql_document_does_not_rerun_reasoning` (~:358): with `shacl.onType` on, an edit of a query sets no SHACL timer and starts no validation; an edit of a Turtle document still does. Fails on `main` before the fix.
- [ ] Budget: the `documentSymbol` answer above stays under 20 ms; the SPARQL keystroke rows of `bench/perf.mjs` do not move.
- [ ] fmt, clippy, lib unit tests, `timeout 120 node --test --test-timeout=30000 test/reasoning-hover.test.mjs`.
