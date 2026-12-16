# 07: VS Code for the Web shows Run query

**What to build:** `B2/T8/b2-T8-1` (high). The browser entry filters the
`turtle.runQuery` and `turtle.cancelQuery` lenses out
(`editors/vscode/src/web/extension.ts`: `QUERY_COMMANDS` ~:17-19 and the
`provideCodeLenses` middleware ~:164-171), because a run once wrote Markdown
to disk. The Query Results panel takes results as an object
(`Delivery::Object`, `src/extensions/run_query.rs` ~:366-367, which also
runs inline), and `activate.ts` (~:169-170) registers the panel for both
entries. Delete the constant and the middleware. An inline run is over when
its command returns, so no Cancel lens shows. The manifest's
`virtualWorkspaces` description (`editors/vscode/package.json` ~:84) no
longer lists Run query as off.

**Blocked by:** none. `editors/vscode/src/web/extension.ts` is shared with
06 (`settingsFileLayer`, ~:85-147; separate hunks). **Status:** done (f0df0f16).
**Size:** S (about 15 lines deleted).

Files: `editors/vscode/src/web/extension.ts` (~:1-6, ~:17-19, ~:164-171), `editors/vscode/package.json` (~:84), `editors/vscode/test/manifest.test.mjs` (~:210-220), `editors/vscode/test/web/suite.mjs` (~:225-233).

- [ ] Red first: `editors/vscode/test/web/suite.mjs` (the browser suite, `npm run test:web`), the check "a SPARQL file has no Run query lens" (~:225-233) becomes "a SPARQL file has a Run query lens, and running it fills the Query Results panel". Fails on `main` before the fix (`web lenses: []`). Repro: `$SP/audit3/repro/b2-T8/query.mjs`.
- [ ] `editors/vscode/test/manifest.test.mjs`, "the browser entry runs in a virtual workspace, with what is off described" (~:210): the description does not name Run query (the assertion at ~:214 is turned round).
- [ ] Class test: the same suite runs one check per command the server offers in the browser (`turtle.runQuery`, `turtle.showReferences`, the graph commands): each lens or command that the desktop suite (`editors/vscode/test/suite.cjs`) sees is seen in the browser too, except a list of exceptions written in the test with the reason for each.
- [ ] `(cd editors/vscode && npm run build && timeout 120 npm run test:web)`; `(cd editors/vscode && timeout 120 node --test test/*.test.mjs)`.
