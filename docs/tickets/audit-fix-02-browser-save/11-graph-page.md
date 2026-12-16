# 11: The graph page: loops, cycles, pages and marks

**What to build:** spec part 4 (B2/T10/b2-T10-16, B2/T10/b2-T10-17,
B2/T10/b2-T10-18, B2/T10/b2-T10-22). Four faults in the modules under
`web/app/graph/`, which the RDF Editor and the VS Code graph view both
load (`editors/vscode/src/graph.ts`).

- b2-T10-16: `buildModel` puts a self loop in its node's adjacency two
  times, once per end (`model.js` ~:42-48), and `triplesOf` (~:76-88)
  lists both as outgoing, against its own comment ("listed once"). Skip
  the second entry of the same edge index for a node.
- b2-T10-17: `buildHierarchy` survives `A ⊑ B ⊑ A` (`rings.js` ~:93-142),
  but the tree draws every expanded id again wherever it meets it
  (`tree.js` `item` ~:28-38 with the one `expanded` set), so opening B
  under A recurses until the stack ends. `item` gets the set of ids on
  its branch: a class that is its own ancestor is drawn as a leaf row that
  links back (no twist, selectable), and `setExpanded` (~:57-64) passes
  the branch of the row it opens.
- b2-T10-18: `reveal` (~:130-141) opens the rows down to a class only if
  each row is in the page already; a class past the first 200 rows of a
  level (`PAGE`, `fill` ~:43-53) is not found. For each step of the path,
  load the pages of that level up to the row's index, then go on.
- b2-T10-22: `diagnosticMarks` (~:145-168) compares every node of a file
  with every diagnostic of the file. Per file and per severity, keep the
  diagnostics' starts sorted and their ends sorted, built once. A node is
  overlapped by a severity when more diagnostics of it start at or before
  the node's end than end before the node's start: two binary searches
  per severity. This is right for a long diagnostic and for nested ones,
  which a search over starts alone is not. Whether a touching or an empty
  range overlaps is what `overlaps` says today; the oracle test below
  decides it, not this text.

**Blocked by:** none. **Status:** todo. **Size:** M (about 80 source lines).

Files: `web/app/graph/model.js`, `web/app/graph/tree.js`, `web/test/graph-ui.test.mjs`.

- [ ] Red, b2-T10-16: `web/test/graph-ui.test.mjs`, "a loop edge is
  listed once", beside `the model
  drops edges to missing nodes, lists triples both ways and ranks search
  hits` (~:225): one edge from node 0 to node 0: `triplesOf(model, 0)`
  has one `out` row and no `in` row; two different loop edges give two.
  Fails on `main` (two rows for one edge).
- [ ] Red, b2-T10-17: in the same file, "opening a class in a subclass
  cycle ends in a leaf", beside `the class hierarchy has its roots, sorted
  children, sizes and survives a cycle` (~:115), with the mounted tree
  (the page of `graph-ui-page.mjs`): two classes, each a subclass of the
  other; open the child row: no `RangeError`, the row under it is a leaf.
  Fails on `main` (`Maximum call stack size exceeded`).
- [ ] Red, b2-T10-18: in the same file, "reveal finds a class on a later
  page": 201 root classes named 000 to 200: `reveal` of
  class 200 returns true and selects its row, with no click on `+1 more`.
  Fails on `main` (`paged: false`). The same for a class on the third
  page of a child level.
- [ ] Red and budget, b2-T10-22: in the same file, "marking n nodes reads
  each diagnostic range about log n times", beside `a node is marked with the worst
  diagnostic overlapping its range, each document asked once` (~:244):
  count the reads of diagnostic ranges in the test (the audit's
  `$SP/audit3/repro/b2-T10/scale.mjs` shows one way) for n nodes and n diagnostics on n lines, n = 500,
  1,000, 2,000: each doubling gives at most 2.2 times the reads. Fails on
  `main` (4 times: 250,000, 1,000,000, 4,000,000).
- [ ] Class test: for generated node ranges and diagnostics (nested,
  touching, empty, in two files, with bad ranges and severities), the
  marks equal those of the old pairwise loop, kept in the test as the
  oracle.
- [ ] `draws a 2,000-node answer within a frame` (~:602) passes unchanged.
- [ ] `node web/build.mjs`, then `web/test/graph-ui.test.mjs` and `web/test/editor-graph.test.mjs`, each alone under `timeout 120`; `(cd editors/vscode && timeout 120 node --test test/*.test.mjs)` for the graph view that shares the modules.
