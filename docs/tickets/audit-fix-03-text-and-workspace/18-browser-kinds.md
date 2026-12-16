# 18: The Toolbox and the browser Editor give a file one kind

**What to build:** `B2/T10/b2-T10-15`. The browser has three extension
lists: `KNOWN` (`web/app/files.js` ~:7, any case), `languageOf`
(`web/app/editor-lsp.js` ~:18-21, lower-cases the name) and `isSparql`
(`web/app/app.js` ~:41, any case, after the engine's own answer). The engine
follows `kinds::ROWS`, where the SPARQL rows are exact-case. So `q.RQ` with
`ASK {}` is a query in the Editor and broken Turtle in the Toolbox. Put one
`kindOf(name)` in `web/app/files.js`, written as the fixture of ticket 12
has it, and derive the three from it.

By open choice 03-B (ticket 12): recommended, the SPARQL rows become
`Case::Any`, so `q.RQ` is a query in the Toolbox, the Editor, the CLI and
the scan. If the maintainer keeps `Case::Exact`, `kindOf` follows it and
`q.RQ` is Turtle in both pages; the first test below flips.

**Blocked by:** 12 (the fixture and choice 03-B). **Status:** done.
**Size:** S (about 25 lines; two lists are deleted).

Files: `web/app/files.js` (~:7), `web/app/editor-lsp.js` (~:18-21), `web/app/app.js` (~:41 only), `web/test/app-modules.test.mjs`, `web/test/toolbox.test.mjs`, `web/test/editor.test.mjs`.

- [ ] Red first: `web/test/toolbox.test.mjs`, "a query file is a query whatever the case of its extension", and the same in `web/test/editor.test.mjs`: `q.RQ` with `ASK {}` has no diagnostics on both pages. Fails on `main` before the fix (the Toolbox reports `syntax`). Repro: `$SP/audit3/repro/b2-T10/embedded.mjs`.
- [ ] Class test: `web/test/app-modules.test.mjs`, "the browser's file kinds are the table's": for each row of `data/file-kinds.json` in lower, UPPER and Mixed case, `kindOf` and `languageOf` agree with the row's kind, case rule and `languageId`; a name of no kind is not `KNOWN`.
- [ ] `node web/build.mjs && timeout 120 node --test --test-timeout=60000 web/test/app-modules.test.mjs web/test/toolbox.test.mjs`, then `web/test/editor.test.mjs`.
