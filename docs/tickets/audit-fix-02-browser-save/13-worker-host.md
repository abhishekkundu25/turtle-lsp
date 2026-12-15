# 13: One pump for the page's worker and VS Code for the Web (`WorkerHost`)

**What to build:** spec part 3, the deduplication the plan names for F4b
(O13; no TSV row). It is a refactor: no behaviour changes, and it is the
last ticket before the close-out so that it can be cut without loss.

The page's worker (`web/app/lsp-worker.js` ~:38-117) and VS Code for the
Web (`editors/vscode/src/web/handler.ts` ~:116-118, ~:230-262 and its
`pump`) each have their own copy of the same loop around the shared
`EmbeddedServer`: a queue, a pump that takes what has queued as one batch
and then gives the event loop a turn, `plan` for cancelled requests, one
`server.batch` call for the batch's notifications and requests with an
answer per request, and the failure of every request while the engine
could not load. Ticket 08's fixes had to be right in one of them only by
luck (Fix All exists only in the page).

Move the loop into `web/app/lsp-host.js` as `WorkerHost`, beside
`EmbeddedServer` and `plan`. The two callers keep only what differs:

- how an answer leaves (a `response` message; a JSON-RPC response with
  the URI map and the layers of `handler.ts`);
- the items only they know (`initialize` and `fixAll` in the page;
  `initialize` with `Layers` replay and forwarded server requests in VS
  Code).

Rules for this ticket:

- Callers move in this ticket and the two old loops are deleted in it; no
  copy stays beside `WorkerHost`.
- The net change in source lines is negative. If it is not, stop, log
  the reason in the README's follow-ups and close the ticket as not done:
  a shared loop that adds lines is a layer, not a deduplication.

**Blocked by:** 08 (same files; the loop moves with its fixes).
**Status:** todo. **Size:** M (about 120 lines moved or changed, more
deleted than added).

Files: `web/app/lsp-host.js`, `web/app/lsp-worker.js`, `editors/vscode/src/web/handler.ts`, `web/test/host.test.mjs`.

- [ ] No red test: behaviour does not change. The tests that hold it,
  unchanged and green before and after: `web/test/host.test.mjs` (`the
  worker takes what has queued as one batch…` ~:436, `a batch keeps the
  order of its messages…` ~:219, `a batch that the engine refuses fails
  its requests…` ~:251, the worker-death tests ~:508-571),
  `web/test/lsp.test.mjs`, and the VS Code web tests
  (`editors/vscode/test/web-*.test.mjs`, `npm run test:web`).
- [ ] Ticket 08's trap table runs through both callers: the page's worker
  and `createHandler` of `handler.ts` (the rows for Fix All only where
  the caller has it).
- [ ] `web/app/lsp-worker.js` and `handler.ts` hold no queue, no pump and
  no `plan` call of their own (read the diff; the line counts before and
  after are recorded here).
- [ ] `node web/build.mjs`; `web/test/host.test.mjs`, `web/test/lsp.test.mjs`, `web/test/editor-startup.test.mjs`, each alone under `timeout 120`; `(cd editors/vscode && npm run build && timeout 120 node --test test/*.test.mjs && timeout 120 npm run test:web)`.
