# 08: One recovery path for the language server in the page

**What to build:** spec part 3 (B2/T10/b2-T10-12, B2/T10/b2-T10-13,
B2/T10/b2-T10-21). The page's language server is the engine behind
`EmbeddedServer` (`web/app/lsp-host.js`), in a worker
(`web/app/lsp-worker.js`) that `LspClient` talks to
(`web/app/editor-lsp.js`). VS Code for the Web uses the same
`EmbeddedServer` (`editors/vscode/src/web/handler.ts` ~:30), so the shared
host of the plan exists; what is missing is that every path goes through
its recovery.

- b2-T10-12: Fix All calls the engine directly
  (`web/app/lsp-worker.js` ~:113: `engine.call("fix_all", …)`). A trap
  there makes `createEngine` start a new instance (`web/app/engine.js`
  ~:52-56), which has no server; `EmbeddedServer.run` (~:213-247), the
  only code that starts the server again with the open documents, is not
  on that path. Every later request fails with "the language server is
  not started". Give `EmbeddedServer` a method for an engine call that is
  not LSP (`call(op, payload)`), which uses the same crash handling as
  `run` (restart, replay, `on.crash`) and then fails the call with the
  crash error. The worker's `fixAll` uses it.
- b2-T10-13: when the first worker dies while it starts, `died`
  (`web/app/editor-lsp.js` ~:90-110) rejects the pending `initialize`
  promise and starts a second worker whose `initialize` answer nobody
  reads (`.catch(() => {})`, ~:106). The page awaits the first promise
  (`web/app/editor.js` ~:1640, ~:1721), so it stays in its error state
  while the second server publishes diagnostics. Keep one startup promise
  in `LspClient`: `initialize()` resolves with the answer of the worker
  that started, also after a retry, and is rejected only when the client
  goes `off`.
- b2-T10-21: after `didClose` the host deletes the URI from `published`
  (`track`, ~:201-204), then the engine's empty publication for the
  closed file puts it back (`received`, ~:313-315). Each closed URI stays
  as a key with an empty list, in the host and in the page's `W.diags`
  and `W.tally` (`web/app/editor.js` ~:1607-1614). An empty publication
  for a document that is not open is passed on and not stored; the page's
  handler deletes its entries on an empty list for a model it does not
  have.

Not in this ticket: one worker loop for the page and for `handler.ts`
(the plan's `WorkerHost`). That is ticket 13, after this one, so that the
three fixes land first and small.

**Blocked by:** none. **Status:** todo. **Size:** M (about 70 source lines).

Files: `web/app/lsp-host.js`, `web/app/lsp-worker.js` (one line), `web/app/editor-lsp.js`, **`web/app/editor.js`** (the diagnostics handler only), `web/test/host.test.mjs`, `web/test/editor-startup.test.mjs`.

- [ ] Red, b2-T10-12: `web/test/host.test.mjs`, "a trap in Fix All
  restarts the server with the open documents", beside `ranged edits are
  kept, and a crash restarts the server with the documents as edited`
  (~:18) and `Fix All is asked with the settings last sent to the server`
  (~:611), with the same injected trap: after `initialize` and `didOpen`,
  one trap in the Fix All call: Fix All fails with the crash error, and
  the next `documentSymbol` request is answered with the document's
  symbols. Fails on `main` (`the language server is not started`).
- [ ] Red, b2-T10-13: `web/test/editor-startup.test.mjs`, "the page
  starts when the first worker dies while it starts", beside `the
  editor shows the file's text and Monaco's colours before the language
  server answers…` (~:30): the first request for `lsp-worker.js` gets a
  script that throws, the second the real one: `data-ready` becomes
  `true`, the status bar has the server's version, and a hover is
  answered. Fails on `main` (`state: 'error'`, `semanticTokens: false`).
  And three deaths in a row still end in the error state with its toast
  (`web/test/host.test.mjs` ~:552 stays green).
- [ ] Red, b2-T10-21: `web/test/host.test.mjs`, "a closed document leaves
  no entry in the host's publications": open and close 100
  documents with their own URIs: the host's `published` has no key. Fails
  on `main` (100 keys). In the page (`web/test/editor-startup.test.mjs`,
  so that this lane does not edit `editor.test.mjs`): after 20 renames of
  a file in the explorer, the Problems panel lists one file.
- [ ] Class test, `web/test/host.test.mjs`: a trap injected in each
  engine operation the worker can ask for (`lsp`, `fix_all`, the timer
  step) at each point of a fixed script (before `initialize`, after
  `didOpen`, after an edit): after the trap, the next request is answered
  from the documents as edited, or the host says it is `off`. Never a
  host that answers nothing.
- [ ] `node web/build.mjs`, then `web/test/host.test.mjs`, `web/test/editor-startup.test.mjs`, `web/test/lsp.test.mjs`; and `(cd editors/vscode && npm run build && timeout 120 npm run test:web)`, because `handler.ts` imports `lsp-host.js`.
