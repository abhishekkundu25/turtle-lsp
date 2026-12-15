# 17: The chaos tests ask every request; the oracle edits a second file

**What to build:** spec decision 17, test infrastructure with no finding
(CI gap 12 of the plan; issue #97; PR 04's README leaves it to this PR).

- `tests/chaos.rs` calls the feature functions one by one, with one
  fixed URI per syntax (`doc_uri` ~:1987). It never goes through the
  server's decode, routing and encode. Not asked today:
  `completionItem/resolve`, `codeAction/resolve` for RDF,
  `workspace/executeCommand`, `textDocument/codeLens` and its resolve,
  `textDocument/diagnostic`, `turtle/graph`, `turtle/query`,
  `workspace/didChangeConfiguration` and `didChangeWatchedFiles`. One
  new chaos test drives `server::Embedded` with every method the
  server's request match knows (`src/server.rs` ~:1650-1860), on the
  mutated documents of the existing generators, under URIs that need
  care (`%7E`, a drive letter written `c%3A`, an extension in capitals).
  It asserts: no panic, a well-formed answer or a JSON-RPC error for
  every request, and the iteration budget of the existing watchdog.
- `oracle::check` (`src/oracle.rs` ~:61-131) opens the edited document
  and one companion file that never changes and that the document never
  refers to (`companion` ~:243-285). So nothing checks that a change in
  another file reaches the diagnostics an incremental parse kept. A
  batch may also edit the companion; the companion is seeded with a
  deprecated term and a term the edited text refers to, and is TriG one
  time in four.

What these tests find is fixed in this ticket, each with a unit test on
the reduced input (AGENTS.md: never ignore a test or exempt a check),
when the fix is in a file PRs 10 and 11 do not edit; a find in one of
their files is fixed with ticket 19, after they are merged, and the
chaos test lands with it.

**Blocked by:** 01-16, 18 (it sweeps the fixed code). Builds on PR 04
(the wire and the request match as it leaves them). If PR 11 builds its
ticket 20, that one comes after this one (both edit `src/oracle.rs`): it
is then a PR of its own after this PR is merged.
**Status:** todo. **Size:** tests and the oracle only (about 300 lines);
the fixes it leads to are extra and listed in the README.

Files: **`tests/chaos.rs`**, `src/oracle.rs` (~:61-131, ~:243-285).

- [ ] `every_request_is_answered_on_mutated_documents` in `tests/chaos.rs`: prints the replay line (`CHAOS_SEED`, `CHAOS_ITERS`, `CHAOS_ONLY`) on failure, as the other chaos tests do; the list of methods is read from one table in the test, and a test in `src/server/tests.rs` fails when the server's match knows a method the table does not.
- [ ] A seeded check for each half (named in the PR description): a request handler made to panic on one input is caught by the sweep; a kept diagnostic made stale across files is caught by the oracle.
- [ ] `oracle::check` with an edited companion: the existing oracle tests pass; `random_edits_on_the_fixtures_equal_a_full_parse` passes.
- [ ] `CHAOS_ITERS=200000` once by hand with a new seed; every find is listed in the README with its reduced input, its unit test and its fix.
- [ ] `timeout 120 cargo test --release --locked --test chaos`, `--test corpus_edits`; lib unit tests.
