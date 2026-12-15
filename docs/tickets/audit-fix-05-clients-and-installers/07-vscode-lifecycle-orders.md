# 07: Every order of completions (class test for 02 to 06)

**What to build:** the class-level test of the VS Code part. Each finding
of 02 to 06 is one order in which asynchronous work completed: an old
answer after a new question, a failure after a success, an event during an
await, a scan after a restart. This ticket checks the invariants over
every order, with the stand-in of 01. Test code only.

For each flow, the test lists the points where a promise settles or an
event fires, then runs every order of them (or, past 5,040 orders, a seeded
sample with a replay line) and checks the invariant at the end:

- **Graph:** the view shows the answer to its newest request, and its
  marks are that answer's (02).
- **Query Results:** the panel shows the newest run that finished; a
  failed or abandoned older run never closes or replaces it; Copy and Export
  act only on the view on screen (03).
- **Roots:** after any sequence of folder changes and restarts, the running
  client's folders and schemes are the window's (04).
- **Activation:** with an RDF document open at any point, exactly one
  client runs (05).
- **File sync:** after any order of scans, watcher events, restarts and
  disposals, the files the server holds are those of the last scan plus the
  later events, within the caps (06).

**Blocked by:** 02, 03, 04, 05, 06. **Status:** todo. **Size:** source 0;
the test is about 300 lines.

Files: `editors/vscode/test/lifecycle-orders.test.mjs` (new).

- [ ] "whatever order asynchronous work completes in, each view shows its newest result": the five flows above. Under 60 s. `ORDERS_SEED` and `ORDERS_ONLY` rerun one order; a failure prints the flow, the order and the replay line.
- [ ] One fixed order per finding, named for it: `B2/T8/b2-T8-3`, `b2-T8-4`, `b2-T8-5`, `b2-T8-7`, `b2-T8-8`, `b2-T8-12`, `b2-T8-13`, `b2-T8-14`, `b2-T8-15`, `b2-T8-16`.
- [ ] Controls: the implementer reverts the fix of 03 and then of 06 locally and shows that the test fails; the result is recorded in the README's Departures.
- [ ] The test asserts only what crosses the boundary (messages posted to a webview, notifications sent to the server, messages shown, clients started); it reads no private field of the extension.
- [ ] `(cd editors/vscode && timeout 120 node --test test/lifecycle-orders.test.mjs)`.
