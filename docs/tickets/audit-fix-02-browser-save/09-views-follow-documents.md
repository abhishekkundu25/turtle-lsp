# 09: A view shows the document it is for

**What to build:** spec part 3 (B2/T10/b2-T10-3, B2/T10/b2-T10-2). Two
views keep an answer that belongs to another text or another file.

- b2-T10-3: the Outline asks for symbols when a tab opens or the view is
  chosen (`web/app/editor.js` ~:466, ~:1400) and never after an edit, so
  it shows the old names and jumps to the old lines. `renderOutline`
  (~:624-640) is called, after a pause in typing, from the content
  listener of `addFile` (~:160-165) when the Outline is visible and the
  changed file is the one shown; it drops an answer when the shown model
  or its version is no longer the one it asked for. A hidden Outline asks
  nothing, as the graph tab does.
- b2-T10-2: the query pane keeps a group's last answer under the query's
  path (`web/app/query-pane.js` ~:221-225: `g.query.path !== g.active`).
  When the file is deleted and another file is made at the same path, the
  new file opens with the old answer. Bind the ticket to the model, not
  the path: `removeFile` (`web/app/editor.js` ~:173-188) tells the pane,
  which forgets the ticket of that file in every group and cancels a run
  of it that is under way; a rename moves the ticket with the file, as
  today.

**Blocked by:** 05 (same file, lane order). **Status:** todo. **Size:** S
to M (about 40 source lines).

Files: **`web/app/editor.js`** (the three hunks above), `web/app/query-pane.js`, `web/test/editor.test.mjs`, `web/test/editor-query.test.mjs`.

- [ ] Red, b2-T10-3: `web/test/editor.test.mjs`, "the Outline follows an
  edit of its document", beside `Go to File finds
  symbols across the workspace with '#' and in the file with '@'` (~:489):
  show the Outline for `<urn:old> <urn:p> <urn:o> .`, change `old` to
  `new`, wait for idle: the Outline shows `<urn:new>`, and a click goes
  to the new place. Fails on `main` (`outline after edit: <urn:old>`).
- [ ] Budget, in the same test: 20 keystrokes without a pause send one
  `documentSymbol` request, after the pause; with the Outline hidden they
  send none (count the requests, as `web/test/editor-graph.test.mjs`
  ~:374 does for the graph).
- [ ] Red, b2-T10-2: `web/test/editor-query.test.mjs`, "a query file made
  again under the same name starts with no result", beside `Run shows
  a query's rows in a table under the editor; the pane closes and follows
  its file` (~:85): run `ASK {}` in `answer.rq`, delete it, make
  `answer.rq` with `ASK { FILTER(false) }`: the pane is hidden until Run,
  which shows `false`. Fails on `main` (`recreated query, before Run:
  ['true']`).
- [ ] A query deleted while it runs shows nothing when its answer comes,
  and the next Run works (beside `while a query runs, Run turns into
  Cancel…` ~:228).
- [ ] `node web/build.mjs`, then the two test files, each alone under `timeout 120`.
