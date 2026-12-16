# 02: A browser save that failed is said, and leaving asks

**What to build:** spec part 1, the second critical (B2/T10/b2-T10-8).
The browser refuses to store the workspace (quota, private mode). The
status bar shows the error, and then two things hide it:

- Save All (`web/app/editor.js` ~:792-798) looks only at files of a folder
  opened in place (`dirty`, ~:119-122) and says "No unsaved changes".
- The `beforeunload` listener (~:1707-1709) asks only for those files, or
  for a tab that does not own the workspace. The owner reloads with no
  question and the edits are gone.

One place knows how much of the workspace is kept: the store
(`web/app/workspace-store.js`). Give it one more getter beside `unsaved`
(~:266-268):

- `atRisk`: whether text here would be lost if the page went now. True
  when the last write failed or `unsaved` is not empty (waiting for its
  timer, under way, refused or in conflict), for an owner and for a
  reader. A reader's `unsaved` holds only its own edits. (Changed after
  review: a write waiting for its timer counts, because a write started on
  `pagehide` may not finish; see the README's departures.)

Then:

- Save All awaits `ws.flush()` after the disk files and, when it does not
  report kept, says `Not kept: …` with the reason (`notKept`, ~:107-110)
  and the advice to download or export. "No unsaved changes" is said only
  when no disk file was dirty and the store is kept.
- `beforeunload` asks when a disk file is dirty or `ws.atRisk`.

**Blocked by:** 01 (same file, lane order). **Status:** todo. **Size:** S
(about 25 source lines).

Files: **`web/app/editor.js`** (the two hunks above), `web/app/workspace-store.js` (the getter), `web/test/editor-workspace.test.mjs`.

- [ ] Red: `web/test/editor-workspace.test.mjs`, "a browser save that
  fails is said, and leaving asks", with the quota stand-in
  of `a hand-over that cannot write keeps the workspace in the first
  tab…` (~:458, the `IDBDatabase.prototype.transaction` patch ~:467-472):
  after one good save, refuse writes, type in a browser-only file, wait
  for `data-saved="error"`, run File: Save All: the toast says the files
  are not kept. Reload: a `beforeunload` dialog is raised (counted with
  the page's `dialog` event). Fails on `main` (`Save All: No unsaved
  changes`, `prompts: 0`).
- [x] In the same file: with storage working, typing and then leaving
  inside the debounce either keeps the text or asks first.
- [ ] Store test beside `the workspace store: the files of a write under
  way are listed as not kept until it settles…` (~:636): `atRisk` is true
  while waiting and while writing, true after a refused write and after a
  conflict, true for a reader with unsaved paths, false again after a
  write that succeeds.
- [ ] `node web/build.mjs`, then `web/test/editor-workspace.test.mjs` and `web/test/editor.test.mjs`, each alone under `timeout 120`.
