# 03: A linked folder moved into another keeps its disk folder

**What to build:** spec part 1 (B2/T10/b2-T10-11). Two folders, `outer`
and `inner`, are open in place. The user drags `inner` onto `outer`.
`movePath` renames the root to `outer/inner` and keeps its handle
(`web/app/editor.js` ~:216), but `rootOf` (~:113-116) returns the first
root whose path is a prefix, which is `outer`. Save of
`outer/inner/a.ttl` then says the file was deleted on disk and, on
Overwrite, writes into `outer`'s disk folder; the real `inner/a.ttl` is
not changed.

**Decision D6b (not yet approved).** Recommended: `rootOf` returns the
root with the longest matching path. One expression; nested linked
folders then work, as a monorepo needs. If the maintainer chooses to
forbid nesting: `moveInto` (~:222-232) refuses to move a linked folder
under another linked folder, with a toast, and `openInPlace` refuses a
folder that is inside or around a linked one; `rootOf` stays.

**Blocked by:** 02 (same file, lane order). **Status:** todo. **Size:** S
(under 10 source lines as recommended).

Files: **`web/app/editor.js`** (`rootOf` only; `moveInto` under the other answer), `web/test/editor.test.mjs`.

- [ ] Red: `web/test/editor.test.mjs`, "a linked folder moved into another
  keeps saving to its own disk folder", `inPlace`, beside `a folder opened
  in place keeps saving to its disk folder after a rename; deleting it
  unlinks it` (~:762): open `outer` and `inner`, each with `a.ttl`; drag
  `inner` onto `outer`; edit `outer/inner/a.ttl`; Ctrl+S: no dialog, the
  file in `inner`'s disk folder has the new text, and `outer`'s disk
  folder has no `inner` folder. Fails on `main` (the repro
  `$SP/audit3/repro/b2-T10/roots.mjs`: `a.ttl was deleted on disk`).
- [ ] In the same test: `outer/a.ttl` still saves to `outer`; after a
  reload both links hold (beside `a folder opened in place stays linked
  after a reload` ~:832).
- [ ] `node web/build.mjs`, then `web/test/editor.test.mjs` alone under `timeout 120`.
