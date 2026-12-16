# 05: A document opened during activation starts the server

**What to build:** `B2/T8/b2-T8-5`. `wanted()`
(`editors/vscode/src/activate.ts` ~:153-157) checks the open documents,
then awaits a file search. The `onDidOpenTextDocument` listener is installed
only after that await (~:215-224). A Turtle document opened while the search
runs, in a workspace with no RDF file, is seen by neither: the server stays
stopped until the window reloads. Install the listener before the await;
when the search or the listener says "wanted", start once (the existing
`wantedServer` guard and `ensureStarted` already make a second start a
no-op) and dispose the listener.

**Blocked by:** 01 (the stand-in). `editors/vscode/src/activate.ts` is
shared with 04 and 06 (separate hunks). **Status:** done. **Size:** S
(about 8 lines).

Files: `editors/vscode/src/activate.ts` (~:215-224 only), `editors/vscode/test/activation.test.mjs` (new).

- [ ] Red first: `editors/vscode/test/activation.test.mjs` (the stand-in of 01), "a Turtle document opened while activation searches the workspace starts the server": activation begins on a JSON file, the file search is held, an untitled Turtle document opens, the search returns nothing: one client starts. Fails on `main` before the fix (`client started: false`). Repro: `$SP/audit3/repro/b2-T8/lifecycle.mjs`.
- [ ] In the same file: a document opened before activation, during the search, and after it each start exactly one client; with no RDF document and no RDF file, none starts and the listener stays.
- [ ] The class test is ticket 07.
- [ ] `(cd editors/vscode && timeout 120 node --test test/*.test.mjs)`.
