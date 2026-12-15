# 16: VS Code for the Web sends the JSON contexts its documents name

**What to build:** `B2/T8/b2-T8-10` (high). The browser server has no
disk: `DocContexts::file` (`src/workspace/contexts.rs` ~:88-110) reads only
open documents there, and the extension sends only the files of `RDF_GLOB`
(`editors/vscode/src/web/files.ts` ~:71, ~:120), which has no `.json`. A
document with `"@context": "ctx.json"` reports `jsonld-context` and
`jsonld-undefined-term` in the browser and nothing on the desktop.

The extension already holds each JSON-LD text it sends. It finds the local
contexts that text names and sends them too:

- `editors/vscode/src/web/contexts.ts` (new; it does not import `vscode`,
  so plain Node tests can load it, as they load `web/budget.ts`):
  `contextRefs(text, uri)` returns the URIs of the string-valued `@context`
  and `@import` entries of a JSON text, resolved against `uri` (a JSON parse
  and a walk; no JSON-LD processing; text that is not JSON gives none); and
  `withContexts(files, io, room)`, which reads the refs of a batch of files
  that are in a workspace folder and not yet sent, within the same file and
  byte budget, follows their own refs, and stops at a visited set. `io` is
  injected, as in `gather` (`web/budget.ts`).
- `files.ts` only calls it: in `sendAll`'s batch mapping and in `changed`.
  One `**/*.json` watcher re-sends a context that is in the sent set and
  ignores every other `.json` file.
- `layers.ts`: a context file is opened in the server with the `jsonld`
  language id (a `.json` name alone would be read as Turtle, `Syntax::of`,
  `src/syntax/mod.rs` ~:171-183), and the handler does not forward the
  diagnostics the server publishes for a file that is there only as a
  context. No unrelated `.json` file is read or analysed.

**Open choice 03-D (not one of D1 to D8):** recommended as above: discovery
in the extension, no protocol change, no Rust change. The other option is
that the server reports the context URLs it asked for and did not get, and
the extension answers with their text; it follows remote-to-local chains
exactly but adds a notification in each direction. Take it only if a case
turns up that the walk misses; it is logged as a follow-up.

**Blocked by:** none in this PR. `files.ts` is also edited by
`audit-fix-05` (the generation-bound sync and the cap warning): this ticket
adds one new file and two call sites, in `sendAll`'s batch mapping (~:74-79)
and in `changed` (~:101-104). **Status:** todo. **Size:** M (about 120
lines, most of them the new file and the watcher).

Files: `editors/vscode/src/web/contexts.ts` (new), `editors/vscode/src/web/files.ts` (~:74-79, ~:101-104, ~:120-126), `editors/vscode/src/web/layers.ts` (`open` ~:150-153), `editors/vscode/src/web/handler.ts` (the `diagnostics` event ~:117 only), `editors/vscode/test/web-files.test.mjs`, `editors/vscode/test/web-layers.test.mjs`, `editors/vscode/test/web/suite.mjs` and its fixture folder.

- [ ] Red first, at the real seam: the browser suite (`editors/vscode/test/web/suite.mjs`, `npm run test:web`), "a document that names a .json context in the workspace has its terms": `a.jsonld` with `"@context": "ctx.json"` beside `ctx.json` in the suite's fixture folder reports no `jsonld-context`, and hover on `label` names `urn:p`. Fails on `main` before the fix. Repro: `$SP/audit3/repro/b2-T8/settings.mjs`.
- [ ] `editors/vscode/test/web-files.test.mjs` (plain Node, with the fake `io` this file already uses), "a JSON context that a document names is read with it, within the budget", beside "a watched change uses the room left: a file that no longer fits is not read" (~:122): `withContexts` returns `ctx.json` for `a.jsonld` and never reads `package.json`.
- [ ] `editors/vscode/test/web-files.test.mjs` (plain Node, `withContexts` with the fake `io`): "a context's own @import is followed once, and a cycle ends"; "a context past the budget is counted with the skipped files".
- [ ] In the browser suite (`editors/vscode/test/web/suite.mjs`; the watcher is in `files.ts`, which no Node test can load): "a context file changed in the workspace changes its document's diagnostics, and another .json file changes nothing".
- [ ] `editors/vscode/test/web-layers.test.mjs`: "a context file is opened as JSON-LD and its diagnostics stay in the worker".
- [ ] The desktop gives the same for the same folder (`test/jsonld.test.mjs` already holds the native case).
- [ ] Class test: `editors/vscode/test/web-files.test.mjs`, "the browser sends every local file a document's contexts reach, and only those": a table of context shapes (string, array, nested object with `@context`, `@import`, a relative path up one folder, a URL outside the workspace, a missing file) with the set of files sent as the expected value, written by hand.
- [ ] `(cd editors/vscode && timeout 120 node --test test/*.test.mjs)`; `(cd editors/vscode && npm run build && timeout 120 npm run test:web)`.
