# 06: The browser's file sync leaves the server with the files that exist

**What to build:** three findings in `workspaceFileSync`
(`editors/vscode/src/web/files.ts`) and what listens to it.

- `B2/T8/b2-T8-15`: `sendAll` (~:68-97) clears its record of sent files
  (~:69) and sends what the new scan finds. It never tells the server which
  files of the scan before are gone. After a folder is removed and the
  server restarted, a file read by the old scan stays in the new worker. The
  queue (`enqueue`, ~:50) already runs the old scan to its end before the
  new one, so no generation token is needed: `sendAll` remembers the URIs it
  had sent, and after the scan sends `deleted` for those the scan did not
  find. `Layers.diskDeleted` (`editors/vscode/src/web/layers.ts` ~:98-101)
  ignores a URI it does not know, so a fresh worker is safe.
- `B2/T8/b2-T8-16`: only `sendAll` tells the user about the caps (~:83-96).
  When a watched file grows past the limit, `changed` (~:99-111) forgets it
  and sends `deleted` in silence: the file's diagnostics and references
  disappear. `changed` shows the same message, with the file's name, once
  per file. The wording comes from one helper used by both paths.
- `B2/T8/b2-T8-14`: the graph refreshes on document, save and watcher
  events (`editors/vscode/src/graph.ts` ~:89-102, ~:113-118). Nothing fires
  when the file sync delivers a batch to the server, so a graph opened while
  the first read runs stays empty. The sync exposes an event fired after
  each delivery; `ClientSetup` passes it to the graph's host
  (`editors/vscode/src/activate.ts` ~:183); the panel calls its debounced
  `scheduleRefresh`.

**Blocked by:** 01 (the stand-in), 04 (lock only: `ClientSetup` in
`activate.ts` ~:15-30 and the wiring in `web/extension.ts` ~:153-161).
`files.ts` is also edited by `audit-fix-03` (its ticket 16 adds two call
sites, in the batch mapping ~:74-79 and in `changed` ~:101-104, and one
watcher). **Status:** todo. **Size:** S to M (about 60 lines).

Files: `editors/vscode/src/web/files.ts` (~:33-50, ~:68-111, ~:127-130), `editors/vscode/src/web/extension.ts` (~:153-161), `editors/vscode/src/activate.ts` (~:15-30, ~:183), `editors/vscode/src/graph.ts` (~:33-37, ~:89-102), `editors/vscode/test/web-sync.test.mjs` (new).

- [ ] Red first, `B2/T8/b2-T8-15`: `editors/vscode/test/web-sync.test.mjs` (the stand-in of 01), "a scan that no longer finds a file tells the server it is gone": a root is removed while a read is held, the server restarts, the old read ends: the new worker receives `deleted` for `memfs://ws/a.ttl` and holds no file of the removed root. Fails on `main` before the fix. Repro: `$SP/audit3/repro/b2-T8/sync.mjs`.
- [ ] Red first, `B2/T8/b2-T8-16`: the same file, "a watched file that outgrows the limit is named in a message, once": the file grows to 51 MiB; one information message names it and the limit; a second event for it shows none. Fails on `main` before the fix (`notices: 0`).
- [ ] Red first, `B2/T8/b2-T8-14`: the same file, "a graph opened during the first read shows the files once they are sent": the graph asks again within its debounce after the batch is delivered, and two batches in a row cause one request. Fails on `main` before the fix (`refresh messages: 0`). Repro: `$SP/audit3/repro/b2-T8/refresh.mjs`.
- [ ] `editors/vscode/test/web-files.test.mjs` stays green (the budget rules do not change).
- [ ] The class test is ticket 07 (the server's file set equals the last scan's, whatever the order of scans, events and restarts).
- [ ] `(cd editors/vscode && timeout 120 node --test test/*.test.mjs)`; `(cd editors/vscode && npm run build && timeout 120 npm run test:web)`.
