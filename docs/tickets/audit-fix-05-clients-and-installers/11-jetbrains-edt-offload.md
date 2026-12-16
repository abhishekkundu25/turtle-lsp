# 11: A large query result does not freeze the JetBrains UI

**What to build:** a performance item of the plan with no audit ID (P8,
"JetBrains EDT"). In `QueryResults.java` the whole answer is converted to a
Gson tree on the EDT (`json(raw)`, ~:215, recursive at ~:337-356), turned
into a string on the EDT for the page (`JcefResultsView.show`,
`JcefResultsView.java` ~:68-70), converted again on each phase change
(~:264-270), and an export writes the file and refreshes the virtual file
system on the EDT (`exportAs`, ~:304-322, the write at ~:316). With a
result of some 100,000 rows the IDE stops answering. Convert and serialise
once, off the EDT, when the answer arrives; hand the EDT a ready string;
keep that string for phase changes and for "ready"; write an export from a
background task. What is shown and what is exported do not change.

**Blocked by:** 10 (lock: `QueryResults.java`, the same completion path).
**Status:** todo. **Size:** S to M (about 60 lines).

Files: `QueryResults.java` (~:205-275, ~:304-356), `JcefResultsView.java` (~:68-70), `IdeFeaturesTest.java`.

- [ ] Red first: `IdeFeaturesTest.java`, `testALargeResultKeepsTheUiResponsive`, beside `testRunQueryLensShowsTheResultsPanel` (~:621): a result of 100,000 rows from the real server; while it arrives, a no-op posted to the EDT every 10 ms never waits more than 100 ms. Fails on `main` before the fix. The implementer records the longest wait before and after (best of three) in the README.
- [ ] The view receives the same content as before for a small and a large result (`RecordingView`, ~:684-713, compares it with a literal for the small one), and a rerun shows the old result while the new one runs, as today.
- [ ] `testAnExportOfALargeResultIsWrittenWhole`: the exported file's bytes equal the server's rows, and the EDT wait bound above holds during the export.
- [ ] `(cd editors/jetbrains && ./gradlew --no-daemon test)`.

**Measured** (macOS, Apple silicon, loaded by other builds; headless IDE,
a recording page that builds the script text as `JcefResultsView` does;
best of three): the longest EDT wait while a 100,000-row result is shown
was 122 ms on `main` (runs: 134, 122, 179) and 27 ms after (runs: 28, 37,
32, 27). While it is exported: 21 ms after (runs: 32, 22, 21); `main` has no
hook for the save dialog, so it has no figure. The 100,000 rows come from a
fake server behind the lookup hook of ticket 10, in the form LSP4IJ hands
over (Gson's maps, lists and doubles): the real server answers at most
`query.maxRows` rows (1,000 by default), which only the client's settings
can raise.
