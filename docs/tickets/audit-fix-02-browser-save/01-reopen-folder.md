# 01: Opening the same folder again keeps unsaved edits

**What to build:** spec part 1, the first critical (B2/T10/b2-T10-7). A
folder is open in place, `a.ttl` has an edit that is not saved to disk, and
the browser has kept the edit. The user chooses the same folder again.
`openInPlace` (`web/app/editor.js` ~:683-705) finds the root with
`isSameEntry` and then imports every file over the workspace:
`importEntries` (~:646-675) calls `addFile(dest, text, { disk: text })`,
and `addFile`'s branch for a file that exists (~:142-148) replaces the
buffer and marks it clean. The store then writes the disk text over its
copy of the edit. After a reload no copy of the edit exists.

The page already holds the three texts it needs for each file: the text on
disk now (`now`, just read), the text it last read or wrote there
(`f.disk`), and the buffer (`live`). Decide per file with one pure
function, exported from `web/app/files.js` beside `admit`:

| `live` against `f.disk` | `now` against `f.disk` | `refreshed` gives | The page does |
|---|---|---|---|
| equal (clean) | any | `take` | puts `now` in the buffer (undoable), `setDisk(now)` |
| differs (unsaved) | equal | `keep` | nothing |
| differs | differs, `now` equals `live` | `same` | `setDisk(now)`: the file is clean |
| differs | differs | `conflict` | keeps the buffer and `f.disk` |

A file that is new in the folder is added, as today. For `conflict`
nothing more is needed: `f.disk` is still the old text, so Save asks
"changed on disk since it was opened" with Compare, Overwrite and Cancel
(`writeDisk` ~:742-764, since audit-essentials). A file made in the
editor and never saved (`f.disk === null`) that now exists on disk is a
`conflict` too: Save asks "already exists on disk".

`openInPlace` passes the decision through `importEntries` (a `refresh`
flag on entries of a root that was linked already), and the toast says
how many files were kept with unsaved changes and how many of those
changed on disk. An import that is not a reopen (drop, Import, another
folder) keeps today's behaviour: it replaces the text, undoable.

**Blocked by:** none. **Status:** todo. **Size:** S to M (about 60 source
lines).

Files: **`web/app/editor.js`** (the three hunks above), `web/app/files.js` (one new function), `web/test/editor.test.mjs`, `web/test/app-modules.test.mjs`.

- [ ] Red: `web/test/editor.test.mjs`, "opening the same folder again
  keeps unsaved edits, also after a reload", with `inPlace` and the OPFS stand-in
  for the folder picker (~:598-640), beside `a folder opened in place:
  unsaved marks, Ctrl+S saves to disk, Revert reads it back` (~:652): open
  the folder, type `# unsaved` in `a.ttl`, wait for `data-saved`, open the
  same folder again: the editor still shows `# unsaved`, the tab is still
  marked unsaved; reload: the text is still there. Fails on `main` (the
  repro `$SP/audit3/repro/b2-T10/storage.mjs` prints `after reopening
  folder: # original`, `after reload: # original`).
- [ ] In the same test: a clean `b.ttl` that another program changed on
  disk shows the new disk text after the reopen; an unsaved `c.ttl` that
  changed on disk keeps its buffer, and Ctrl+S asks before it overwrites.
- [ ] Class test, `web/test/app-modules.test.mjs` beside `one set of
  limits: admit…` (~:155): `refreshed` over every combination of three
  texts for `disk` (with `null`), `live` and `now`: it never gives `take`
  when `live` differs from `disk`.
- [ ] `a disk folder named like a folder of the browser gets its own
  name…` (~:878) and `an imported folder keeps its structure…` (~:383)
  pass unchanged.
- [ ] `node web/build.mjs`, then `web/test/editor.test.mjs` and `web/test/app-modules.test.mjs`, each alone under `timeout 120` (Chrome).
