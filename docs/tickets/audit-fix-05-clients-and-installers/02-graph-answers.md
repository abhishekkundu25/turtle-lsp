# 02: The graph view shows the answer to the question it asked

**What to build:** two findings in the graph webview and its host.

- `B2/T8/b2-T8-3`: `diagnosticsOf` (`editors/vscode/src/graph.ts`
  ~:149-156) leaves out files with no diagnostics (~:153), and the webview
  only merges what it gets into its map
  (`editors/vscode/src/graph-webview.js` ~:59). A node keeps its error mark
  after the file is fixed. The host sends every file of the answer, with an
  empty list when it is clean; the webview replaces its map with the
  accepted answer's.
- `B2/T8/b2-T8-4`: the page restarts its request counter at zero each time
  it is loaded (`let nextId = 0`, ~:12), and the panel outlives hiding. The
  answer to request 1 of the old page resolves request 1 of the new page:
  the graph shows another term's neighbourhood. The page makes one token when
  it loads and sends it with each request; the host echoes it (`answer`,
  `graph.ts` ~:124-145); the page ignores an answer with another token.

**Blocked by:** 01 (the stand-in, for the host half). **Status:** done.
**Size:** S (about 25 lines).

Files: `editors/vscode/src/graph.ts` (~:124-156), `editors/vscode/src/graph-webview.js` (~:9-20, ~:53-67), `editors/vscode/test/graph.test.mjs` (new), `editors/vscode/test/suite.cjs`.

- [ ] Red first, `B2/T8/b2-T8-3`: `editors/vscode/test/suite.cjs` (real VS Code), beside "a reveal from the graph opens the file at the range, and an edit refreshes the graph": a node's file has an error; the file is fixed; after the refresh, the answer the panel received lists that file with no diagnostics (the `GraphProbe`, `graph.ts` ~:22-31, gains the last answer's diagnostics). Fails on `main` before the fix (the file is absent from the answer). Repro: `$SP/audit3/repro/b2-T8/graph.mjs`.
- [ ] Red first, `B2/T8/b2-T8-4`: `editors/vscode/test/graph.test.mjs` (the stand-in of 01 for the host; the page's request and answer matching is exported under the guard that `query-results-view.js` uses at ~:535, because `acquireVsCodeApi()` runs when the page script loads), "an answer for a page that is gone does not resolve the new page's request": hide with request 1 pending, show, ask for `urn:new`, deliver the old answer: the page still waits, then shows `urn:new`. Fails on `main` before the fix (`displayed urn:old`).
- [ ] In the same file: "the marks of a refreshed graph are the marks of its answer": a clean answer removes every mark of the answer before it.
- [ ] The class test for these two is ticket 07.
- [ ] `(cd editors/vscode && timeout 120 node --test test/*.test.mjs)`; `(cd editors/vscode && timeout 120 npm test)` for the real-editor suite.
