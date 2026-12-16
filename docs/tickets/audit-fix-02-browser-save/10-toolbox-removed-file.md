# 10: The Toolbox drops a removed file's problems at once

**What to build:** spec part 3 (B2/T10/b2-T10-5). In the Toolbox, the
user removes `bad.ttl` while Validate still lists its problems and then
clicks one of them before the next analysis arrives. The remove handler
(`web/app/app.js` ~:697-706) takes the file out of `S.files` and leaves
the report on screen; `showLocation` (~:576-585) selects the name
(`select`, ~:187), which makes a file that does not exist the current
one, and then reads `startsOf(undefined)`: the page throws, and the input
stays disabled also after the next analysis.

Fix both ends, since each is a wrong state on its own:

- The remove handler takes the removed file's rows out of the shown
  report in the same task (the report is filtered by the files that
  exist, then drawn).
- `showLocation` and `select` return when the name is not a file.

**Blocked by:** none. **Status:** todo. **Size:** S (about 10 source lines).

Files: `web/app/app.js` (the two hunks above), `web/test/toolbox.test.mjs`.

- [ ] Red: `web/test/toolbox.test.mjs`, "removing a file and clicking its
  problem in one task leaves the page working", beside `one analysis runs at a
  time…` (~:140): two files, one with an error; click the remove button
  of the bad file and its problem row in one task (`page.evaluate`):
  no `pageerror`, the row is gone, the editor shows the other file and is
  enabled. Fails on `main` (`Cannot read properties of undefined (reading
  'startsFor')`, `disabled true`).
- [ ] Removing the last file leaves an empty, enabled Toolbox, and adding
  a file after it works.
- [ ] `node web/build.mjs`, then `web/test/toolbox.test.mjs` alone under `timeout 120`.
