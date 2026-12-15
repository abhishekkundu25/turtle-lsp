# 03: The Query Results panel acts on the run it shows

**What to build:** two findings in `ResultsPanel`
(`editors/vscode/src/query-results.ts`) where an action is not tied to a
run. The panel already numbers its runs (`runs`; `finish`, `fail` and
`abandon` check it, ~:159-172).

- `B2/T8/b2-T8-12`: both disposal paths of `QueryResults.run` (~:92-93,
  ~:100) depend only on whether this call created the panel. A first run
  that fails after a second run succeeded closes the panel with the good
  result. Disposal gets the same run check as `finish`
  (`discard(run)`).
- `B2/T8/b2-T8-13`: the page's Copy and Export messages carry only the row
  order (`editors/vscode/src/query-results-view.js` ~:518-521), and
  `export` reads the host's current view (~:209-237). A click queued while
  a rerun lands copies a result the user did not see. The host numbers each
  view it shows and sends the number with it; the page sends it back with
  Copy and Export; `parseMessage` (~:155-177) reads it; the host acts only
  when it is the number of the view on screen.

**Blocked by:** 01 (the stand-in, for `B2/T8/b2-T8-12`). **Status:** todo.
**Size:** S (about 25 lines).

Files: `editors/vscode/src/query-results.ts` (~:77-102, ~:177-237), `editors/vscode/src/query-results-view.js` (~:155-177, ~:518-530), `editors/vscode/test/query-results.test.mjs`, `editors/vscode/test/query-results-panel.test.mjs` (new), `editors/vscode/test/suite.cjs`.

- [ ] Red first, `B2/T8/b2-T8-12`: `editors/vscode/test/query-results-panel.test.mjs` (the stand-in of 01), "a run that fails after a newer run succeeded leaves the newer result on screen": two runs for one document; the second resolves, then the first rejects: one panel is open and it shows the second result. Fails on `main` before the fix (`panels: 0`). Repro: `$SP/audit3/repro/b2-T8/panel.mjs`.
- [ ] Red first, `B2/T8/b2-T8-13`: `editors/vscode/test/suite.cjs` (real VS Code), beside "the Run query lens opens one Query Results panel per query beside it, and a rerun reuses that panel": after two runs, a Copy message that names the first view leaves the clipboard as it was; one that names the view on screen copies it. Fails on `main` before the fix (`page shows true: true copied: false`).
- [ ] `editors/vscode/test/query-results.test.mjs`, beside "the webview's messages are read at the edge": a Copy or Export message without a whole-number view number is refused.
- [ ] The class test for these two is ticket 07.
- [ ] `(cd editors/vscode && timeout 120 node --test test/*.test.mjs)`; `(cd editors/vscode && timeout 120 npm test)`.
