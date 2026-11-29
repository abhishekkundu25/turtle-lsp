# 05: Toolbox: sample removal, Run SPARQL, export

**What to build:** spec stories 1–7 and 22–37, 39; Implementation Decisions "Sample files" (Toolbox) and "Toolbox UI". Files carry an origin (sample or own; an edit makes a sample file own). "Remove sample files" and "Remove all" sit with the file chips; own files added to an untouched sample replace it with an Undo; an empty input has an empty state. The SPARQL tab runs the selected query in a stoppable worker with Cancel, the timeout and Inferred; shows a table, yes/no or Turtle; Copy and a Download menu use the engine's export formats from 01; a `.ru` says updates are not run; Ctrl/Cmd+Enter runs; an edit marks the answer stale.

**Blocked by:** 01, 03. **Status:** ready

- [ ] `web/test/browser.test.mjs`: remove sample files; own files replace an untouched sample and Undo restores it; an edited sample file is kept; Remove all shows the empty state; Run shows a table, yes/no and Turtle; Cancel stops a slow query; a download has the CLI's bytes; `.ru` shows its message; Ctrl/Cmd+Enter runs; an edit marks the answer stale.
- [ ] Opening the Toolbox fetches the engine once; the run worker adds no download before the first Run.
- [ ] `node web/build.mjs`, `web/test/browser.test.mjs`, `web/test/toolbox.test.mjs`, `web/test/csp.test.mjs`.
