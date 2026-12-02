# 15: Browser Editor: one owner for ownership and saves

**What to build:** spec pattern 1 (A10-1, A10-2, A10-3, A10-5, A10-6).
`web/app/workspace-store.js`: `release()` drains `flush()` until nothing is
dirty and reports ok (`flush` ~:149-163 reports ok while only arming a
timer); `setReadOnly` (~:182-190) keeps unsaved paths when the release
failed; a conflict is a kept state with its paths (A10-6); `claim()` (~:48)
posts "handed-over" only on success, else "refused", and `ask()` (~:51-58)
does not take over after "refused". `web/app/editor.js`: `handOver` (~:1519)
locks (read-only, editors read-only, diff view closed), awaits `release()`,
and confirms only on success; on failure it keeps ownership and offers
Download or Export. One `writeDisk(path)` holds the only `createWritable`
(~:724): it checks ownership before and after each await (`fileHandle`
~:695 refuses when read-only) and compares the disk file with `f.disk` (a new
file must not exist) before writing; on a difference it asks Compare,
Overwrite or Cancel (reuse `ask` ~:768). Browser-only Save awaits the flush
(~:715-718). `web/app/search.js` (~:177-181) Replace and `web/app/diff.js`
Compare with Saved (~:127) and Preview-format Apply (~:152-162) write through
it. `web/app/store.js` (~:99): every delete carries its revision, and a move
aborts the whole transaction on any conflict (A10-5).

**Blocked by:** none. **Status:** ready-for-agent

Files: **`web/app/editor.js`**, `web/app/workspace-store.js`, `web/app/store.js`, **`web/app/search.js`** (the write path only), `web/app/diff.js`, `web/test/editor-workspace.test.mjs`, `web/test/editor.test.mjs`, `web/test/editor-diff.test.mjs`, `web/test/editor-search.test.mjs`.

- [ ] `web/test/editor-workspace.test.mjs` (two-tab prior art ~:241, OPFS stand-in from `editor-diff.test.mjs` ~:41): read-only tab B presses Ctrl+S, runs Replace and Compare with Saved: the disk keeps A's text; handover with `store.write` failing: tab A keeps its text, ownership and says why; a move hitting a conflict leaves both records.
- [ ] `web/test/editor.test.mjs`: a file changed on disk outside the editor, then Ctrl+S: the conflict question shows and the disk text is kept until Overwrite.
- [ ] `node web/build.mjs`, then each touched `web/test/*.test.mjs` file alone under `timeout 120` (Chrome).
