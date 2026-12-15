# 04: Replace All replaces every match

**What to build:** spec part 2 (B2/T10/b2-T10-4). The Search view finds
at most 2,000 matches in a file and 10,000 in all (`web/app/search.js`
~:9-10, `find` ~:86-88, the loop that stops at `MAX_TOTAL` ~:108-121).
The limits are right for the list on screen. Replace All and a file's own
replace button use that same list (`replaceEverything` ~:186-198, the file
action ~:238), so with 2,001 matches one is left, files after the 10,000th
match are not touched, and the count says "2000 results" with no sign that
it was cut.

Separate what is shown from what is replaced:

- `find(model, limit)`: the list uses the two limits; a replace calls it
  again with no limit, for every file of the workspace
  (`replaceEverything`) or for its file (the file action), at the moment
  of the replace.
- A count that reached a limit is shown as such (`2,000+`), in the file's
  row and in the summary.
- The toast gives the number replaced, which can now be larger than the
  number that was listed.

**Blocked by:** none. **Status:** todo. **Size:** S (about 30 source lines).

Files: `web/app/search.js`, `web/test/editor-search.test.mjs`.

- [ ] Red: `web/test/editor-search.test.mjs`, "Replace All replaces more
  matches than the result list shows", beside `Replace All changes
  every file, says how many, and Ctrl+Z undoes it per file` (~:125): a
  file with 2,001 copies of `xyzw`; search, Replace All with `ok`: a new
  search finds none, the toast says 2,001, and one Ctrl+Z puts all 2,001
  back. Fails on `main` (`after Replace All: 1 result in 1 file`).
- [ ] In the same test: 6 files with 2,000 matches each: all 12,000 are
  replaced; the summary before the replace shows that the list was cut.
- [ ] A file's own replace button on a file with 2,001 matches replaces
  2,001.
- [ ] The list still draws at most 2,000 rows for a file and 10,000 in
  all (count the rows).
- [ ] `node web/build.mjs`, then `web/test/editor-search.test.mjs` alone under `timeout 120`.
