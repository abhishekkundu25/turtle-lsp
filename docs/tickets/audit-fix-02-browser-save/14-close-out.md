# 14: Close-out

**What to build:** the full validation of this PR, then the documents.
Only this ticket edits them.

- `CHANGELOG.md` under `## Unreleased`: one line per fix a user sees
  (reopening a folder; a failed browser save; nested linked folders, with
  D6b's answer; Replace All; fetched imports; folder walks; recovery after
  an engine crash and at startup; the Outline and the query pane; the
  Toolbox; the graph's loops, cycles, search and marks), and the changed
  behaviour: `turtle/graph` ids of blank nodes and literals have a new
  form, so a focus or a layout stored by an older page is not found once.
- `README.md`: the Editor's section on folders opened in place, if it
  states the old reopen or nesting behaviour.
- `docs/specs/web-editor.md`: the persistence rules (the decision table of
  ticket 01, `atRisk`) where it describes saving.
- This README: statuses with commits, departures, follow-ups, the
  validation table. The spec: status.

`ARCHITECTURE.md`: the row of the browser host, if ticket 13 landed
(`WorkerHost` beside `EmbeddedServer`); else no edit.

**Blocked by:** 01-13. **Status:** todo. **Size:** documents only.

Files: `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, `docs/specs/web-editor.md`, `docs/specs/audit-fix-02-browser-save.md`, this README.

- [ ] Every suite that this PR can change, green, each run under 120 s,
  nothing else running: `node web/build.mjs`; every file of `web/test/`
  alone (Chrome); the VS Code tests, Node and web (`handler.ts` and the
  graph view share modules with the page); for ticket 12: fmt, clippy,
  lib unit tests, the doc test, `test/graph.test.mjs`.
- [ ] `bench/web-track.mjs` against `main` on a quiet machine: its rows
  do not move by more than the run-to-run spread; `typing beside the
  graph tab stays responsive` (`web/test/editor-graph.test.mjs` ~:471)
  passes. Numbers recorded here.
- [ ] No test reached the internet, and no browser profile, OPFS folder
  or server process is left after the suites.
- [ ] The Coverage script of this README passes, and every ID of its
  table is in the CHANGELOG entry or in the follow-ups with its reason.
- [ ] The test counts recorded here.
