# 10: A closed JetBrains results tab starts no query

**What to build:** `B2/T9/b2-T9-15`. `QueryResults.run`
(`editors/jetbrains/src/main/java/io/github/abhishekkundu25/turtlelsp/QueryResults.java`
~:106-135) looks the language server up asynchronously, then sends
`turtle.runQuery` in a `thenCompose` (~:120-129) on whatever thread
completed the lookup. It does not check whether the panel was disposed or
whether a newer run started, and it records the pending future (~:127) after
`dispose` (~:324-330) may already have read it. A tab closed during the
lookup still starts a query that nothing shows and nothing cancels. The
panel already numbers its runs (`runs`, ~:193). Run the continuation on the
EDT (the class comment at ~:58 says everything but the request runs there):
check "not disposed and still the newest run", send, record the future. The
check, the send and the record are then one step that cannot interleave
with `dispose`.

**Blocked by:** none. **Status:** done. **Size:** S (about 15 lines, and a
10-line test hook like `views`, ~:71).

Files: `editors/jetbrains/src/main/java/io/github/abhishekkundu25/turtlelsp/QueryResults.java` (~:71, ~:106-135), `editors/jetbrains/src/test/java/io/github/abhishekkundu25/turtlelsp/IdeFeaturesTest.java`.

- [ ] Red first: `IdeFeaturesTest.java` (a headless IDE with LSP4IJ, `./gradlew test`), `testAClosedResultsTabStartsNoQuery`, beside `testRunQueryLensShowsTheResultsPanel` (~:621): the server lookup is held by the test's hook; the tab is disposed; the lookup completes: no `workspace/executeCommand` is sent. Fails on `main` before the fix (the command is sent).
- [ ] `testAnOlderLookupDoesNotStartOverANewerRun`: two runs for one query; the first lookup completes last: one command is sent, for the second run.
- [ ] Class test: `testEveryOrderOfLookupAnswerAndCloseLeavesNoOrphanRun`: for the events lookup done, answer arrived, rerun and tab closed, every order (24): each command sent is either shown in a live panel or cancelled, and a disposed panel shows nothing.
- [ ] `(cd editors/jetbrains && ./gradlew --no-daemon test)` (CI's `jetbrains` job; it is over the two-minute rule of local runs, so run it in CI or alone).
