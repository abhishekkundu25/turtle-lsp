# 07: Class test: no fault loses typed text without a word

**What to build:** the class test of spec part 1, in a new file
`web/test/editor-persistence.test.mjs`, with the harness pieces that exist:
the OPFS stand-in for the folder picker (`web/test/editor.test.mjs`
~:598-640), the storage refusal (`web/test/editor-workspace.test.mjs`
~:467-472) and the two-tab setup (~:241).

One table. Each row is an action after the user typed a marker text into a
file, with a fault:

- Actions: open the same folder again; Ctrl+S; Save All; reload; close the
  tab of the file; hand the workspace to another tab; move a linked folder
  into another and save.
- Faults: none; the browser refuses storage; the file changed on disk
  outside the editor; the file was deleted on disk.
- File kinds: in a folder opened in place; browser only.

After each row, one of these holds, and the test says which:

1. the marker is on disk (read through the directory handle), or
2. the marker is in the browser's store and comes back after a reload, or
3. the marker is still in the editor, the page shows that it is not kept
   (the storage state, an unsaved mark or a dialog), and leaving the page
   raises the `beforeunload` question.

A row where none holds is a lost edit. No row is skipped; a row that
cannot happen (a browser-only file with a disk fault) is left out of the
table by construction, not by a skip.

**Blocked by:** 01, 02, 03. **Status:** todo. **Size:** test code only.

Files: `web/test/editor-persistence.test.mjs` (new). The file runs alone under `timeout 120`; split it in two files by file kind if it does not.

- [ ] On `main` the table fails on at least the rows of b2-T10-7 (reopen,
  no fault, in place), b2-T10-8 (Save All and reload, storage refused,
  browser only) and b2-T10-11 (move and save). The failing rows are
  recorded in this ticket.
- [ ] On the integration branch every row passes.
- [ ] `no test carries its own static server` (`web/test/app-modules.test.mjs`
  ~:347) passes: the new file uses `static-server.mjs`.
