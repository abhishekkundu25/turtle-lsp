# 14: VS Code for the Web refuses an edit for an older text

**What to build:** spec pattern 1 (A10-4). `Layers`
(`editors/vscode/src/web/layers.ts` ~:191-196) records which client version
each server version was sent for; `versioned()` in
`editors/vscode/src/web/handler.ts` (~:243-245) maps an edit's server version
back to its client version and fails the request with ContentModified
(-32801) when that version is superseded. Never send `null`.

**Blocked by:** none. **Status:** ready-for-agent

Files: **`editors/vscode/src/web/layers.ts`** (the version map only; phase 2 changes `track`), `editors/vscode/src/web/handler.ts`, `editors/vscode/test/web-layers.test.mjs`.

- [ ] `editors/vscode/test/web-layers.test.mjs`: the test at ~:144-162 that pins today's mapping is rewritten: open at client v5, change to v6, an edit stamped with the server version of v5 is refused; an edit for the current version passes.
- [ ] `(cd editors/vscode && npm run build && timeout 120 node --test test/*.test.mjs)`; `npm run test:web` if Chrome is available.
