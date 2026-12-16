# 04: A changed set of workspace folders reaches the server

**What to build:** two findings where the extension computes something
from the workspace folders once and keeps it.

- `B2/T8/b2-T8-8` (high): the desktop listener for
  `onDidChangeWorkspaceFolders` (`editors/vscode/src/extension.ts` ~:71-76)
  compares only whether a server can run. The server reads its roots at
  `initialize` (`src/server.rs` ~:351-371) and advertises no workspace-folder
  support, so a folder added later is never indexed: workspace queries,
  references and rename leave its files out. The listener also compares the
  ordered list of local folder URIs and runs `turtle.restartServer` when it
  changes. The comparison is a pure function beside `planWorkspace`
  (`editors/vscode/src/server.ts`).
- `B2/T8/b2-T8-7`: the browser entry computes its URI schemes once
  (`schemes()`, `editors/vscode/src/web/extension.ts` ~:80-82, used at
  ~:160), and `createClient` reuses that selector on every restart
  (`editors/vscode/src/activate.ts` ~:17, ~:77, ~:92, ~:163). After a folder
  with a new scheme is added, even Restart Language Server does not serve
  it. `ClientSetup.documentSelector` becomes a function, called once per
  client and once per `served` check; both entries pass one.

**Open choice 05-C (not one of D1 to D8).** The audit confirmed both with a
stubbed `vscode`. The API documentation says that VS Code may restart the
extension host when a window goes from one folder to several, or when its
first folder changes; that restart reads all folders. So the live fault may
need a window that already has several folders. Recommended: the first
acceptance line below settles it in real VS Code. If the fault shows only
in a multi-root window, the fix is the same and the CHANGELOG says "in a
multi-root workspace"; the maintainer may then lower `B2/T8/b2-T8-8` from
high. If it does not show at all in real VS Code, the ticket reports "not
reproduced" for the live editor, keeps the pure comparison and its test,
and does not claim the finding fixed.

**Blocked by:** 01 (the stand-in, for `B2/T8/b2-T8-7`). **Status:** done.
**Size:** S (about 30 lines).

Files: `editors/vscode/src/extension.ts` (~:55-56, ~:71-76, ~:84), `editors/vscode/src/server.ts` (the comparison), `editors/vscode/src/activate.ts` (~:15-30, ~:70-92, ~:161-172), `editors/vscode/src/web/extension.ts` (~:80-82, ~:159-161), `editors/vscode/test/virtual-workspace.test.mjs`, `editors/vscode/test/roots.test.mjs` (new), `editors/vscode/test/suite-roots.cjs` (new), `editors/vscode/test/run.mjs` (a second launch), `editors/vscode/test/fixtures/roots.code-workspace` (new, with two fixture folders).

- [ ] Red first, in real VS Code, `B2/T8/b2-T8-8`: `test/run.mjs` gains a second launch, on a new multi-root fixture (`test/fixtures/roots.code-workspace`), that runs only the tests of a new `editors/vscode/test/suite-roots.cjs`; the launch and the workspace of the existing `suite.cjs` do not change (tickets 02 and 03 add tests there in the same wave). In it: a second local folder with `b.ttl` is added with `updateWorkspaceFolders` (not as the first folder); `ASK { <urn:b> <urn:p> <urn:c> }` through the extension's query command is true. Fails on `main` before the fix (false). Repro: `$SP/audit3/repro/b2-T8/desktop.mjs`. What this line shows decides open choice 05-C.
- [ ] `editors/vscode/test/virtual-workspace.test.mjs`, beside "a virtual window that gains a folder on disk runs the server, and loses it again": the comparison says "restart" for a folder added, removed or reordered, and "keep" for the same list and for a change of virtual folders only.
- [ ] Red first, `B2/T8/b2-T8-7`: `editors/vscode/test/roots.test.mjs` (the stand-in of 01, the web entry), "a client started after a folder with a new scheme was added serves that scheme": a `vscode-vfs` workspace gains a `memfs` folder; after restart the client's selector and the server's dynamic registrations name `memfs`, and the graph command accepts a `memfs` document. Fails on `main` before the fix (`serves memfs: false`). Repro: `$SP/audit3/repro/b2-T8/lifecycle.mjs`.
- [ ] One restart per change: three folder events in one tick restart the server once (the test counts client starts).
- [ ] The class test is ticket 07 (folder changes at every point of a start).
- [ ] `(cd editors/vscode && timeout 120 node --test test/*.test.mjs)`; `(cd editors/vscode && timeout 120 npm test)`; `(cd editors/vscode && npm run build && timeout 120 npm run test:web)`.
