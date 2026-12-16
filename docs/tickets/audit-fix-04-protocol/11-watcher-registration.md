# 11: The server rescans for queries until the client confirms its watchers

**What to build:** `B2/T6/b2-T6-1`. `configure` turns the directory rescans
for SPARQL files off as soon as the client offers dynamic watcher
registration (`ws.set_rescan_sparql(!watch_dynamic)`, `src/server.rs`
~:384-385). `register_watchers` (~:1581-1608) drops the id of its
`client/registerCapability` request (~:1606-1607), and the `Response` arm
(~:1004-1013) matches only progress and configuration ids. A client that
rejects the registration never reports file changes, and references and
rename miss every `.rq` file made after start-up. Rescans stay on at
`configure`; the request id is kept (in `ClientCaps`, as the negotiated
state of that capability); an `Ok` answer turns the rescans off, an error
leaves them on. The pattern is `Progress::accepted`
(`src/server/progress.rs` ~:108-114). Files made before the answer are found
by the rescan that is still on.

**Blocked by:** 08 (`ClientCaps`), 03 (lock only: the `Response` arm), 10
(lock only: `src/server/caps.rs` and the capability matrix test, which 09,
10 and 11 extend one after the other).
`register_watchers` is also edited by `audit-fix-03` (the glob, one line at
~:1588). **Status:** done (084efd96, 31103809). **Size:** S (about 20 lines).

Files: `src/server/caps.rs`, `src/server.rs` (~:384-385, the `Response` arm ~:1004-1013, `register_watchers` ~:1606-1607), `test/sparql-navigation.test.mjs`, `src/server/review_tests.rs`.

- [ ] Red first: `test/sparql-navigation.test.mjs`, "a client that rejects the watcher registration still gets references into a query made later", beside "references see a query file created, rewritten, deleted or removed with its folder" (~:232): `startServer` with `didChangeWatchedFiles.dynamicRegistration: true` and an `onRequest` that throws for `client/registerCapability`. Fails on `main` before the fix (`refs 0 -> 0`). Repro: `$SP/audit3/repro/b2-T6/references.mjs`.
- [ ] `src/server/review_tests.rs` (`server_at`, ~:26): a query file created between the registration request and its `Ok` answer is found; after the `Ok`, a directory listing is no longer made per request (asserted on what the client sees: a file created with no watcher event is not found, which is today's behaviour for a watching client).
- [ ] The capability matrix of 08 gains the row "registration rejected".
- [ ] The latency rows of `npm run test:latency` do not move for a client that confirms (the rescans end with the first answer). fmt, clippy, lib unit tests.
