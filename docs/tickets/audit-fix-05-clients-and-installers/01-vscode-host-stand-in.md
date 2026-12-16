# 01: A stand-in for the `vscode` module, so Node tests can load the extension

**What to build:** a test harness; no product code changes. Six files of
the extension import `vscode` (`activate.ts`, `extension.ts`, `graph.ts`,
`query-results.ts`, `web/extension.ts`, `web/files.ts`), and no test in the
repository can load them: every `editors/vscode/test/*.test.mjs` imports
only modules that do not import `vscode`. The two real-editor suites
(`test/suite.cjs` through `@vscode/test-electron`, `test/web/suite.mjs` in
headless Chrome) cannot control the order in which a file search, a server
answer and a disposal complete, and every lifecycle finding of this PR is
such an order.

Add `editors/vscode/test/host.mjs`: it bundles one source file with
esbuild (already a dev dependency), with `vscode` resolved to a stand-in
that records what the extension does at the boundary (commands registered,
listeners installed, messages posted to a webview, notifications sent to
the client, messages shown) and lets the test fire events and settle each
pending promise by hand. The audit's stub, `$SP/audit3/repro/b2-T8/host.mjs`,
is the starting point. The stand-in is a fake at a system boundary (the
editor's API); it holds no logic of the extension.

**Open choice 05-A (not one of D1 to D8).** Recommended: this stand-in.
The other way is to move each decision into a pure function and test that
(the repository does this for `planWorkspace` and for
`query-results-view.js`). It is taken where a pure function already fits
(tickets 03 and 04 say where), but it cannot show an ordering fault between
two real listeners, and it moves code only to make it testable.

**Blocked by:** none. **Status:** done. **Size:** source 0; the harness is
about 200 lines of test code.

Files: `editors/vscode/test/host.mjs` (new), `editors/vscode/test/host.test.mjs` (new).

- [ ] `editors/vscode/test/host.test.mjs`, "the extension activates against the stand-in and starts one client for an open Turtle document": `activate.ts` is loaded, an open document is given, and one client start is recorded. This is the tracer bullet; it passes on `main`.
- [ ] "an event the stand-in fires reaches the listener the extension installed, and a held promise settles when the test says": the two controls every later ticket uses.
- [ ] The stand-in fails loudly on an API the extension calls that it does not model (no silent `undefined`), so a later change in the extension cannot pass by accident.
- [ ] `(cd editors/vscode && timeout 120 node --test test/*.test.mjs)` runs it; `npm run typecheck` still passes; nothing under `editors/vscode/src` changes.
