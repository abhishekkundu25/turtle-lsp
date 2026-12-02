# 07: The browser tracks line starts per change

**What to build:** A10-11, A10-10. One line-start helper in `web/app/text.js`
with the engine's LF, CRLF and lone-CR rules; `track` in
`web/app/lsp-host.js` (~:9-24, ~:62) keeps each document's line starts and
updates them per change (like `LineStarts::replace`, `src/analysis.rs`
~:901); ranged changes in descending order without overlaps apply in one pass
(like `applyEdits`, `text.js` ~:39). Used by the page (`editor-lsp.js`
~:139), the worker (~:111, ~:161) and VS Code for the Web
(`editors/vscode/src/web/layers.ts` ~:62).

**Blocked by:** phase 1 tickets 14 and 15. **Status:** ready-for-agent

Files: `web/app/text.js`, `web/app/lsp-host.js`, `web/app/editor-lsp.js`, `web/app/worker.js`, **`editors/vscode/src/web/layers.ts`** (`track` only), `web/test/host.test.mjs`, `web/test/app-modules.test.mjs`.

- [ ] `web/test/host.test.mjs` beside ~:260: a Replace-All-shaped change equals the changes applied one by one; `web/test/app-modules.test.mjs` ~:35: a CR case.
- [ ] `bench/web-track.mjs` before/after (close-out measures).
- [ ] `node web/build.mjs`, the touched web test files alone, the VS Code tests.
