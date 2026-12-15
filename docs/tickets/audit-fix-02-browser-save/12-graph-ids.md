# 12: `turtle/graph` ids name the node, not its position

**What to build:** spec part 4 (A1/S10/S10-4). The clients send a node's
id back to the server as `focus` and as the keys of `layout.positions`,
and the web view stores the focus. For a blank node the id is
`_:<document index>:<n>`, and for a literal it is
`"<text>"#<document index>:<triple index>` (`src/extensions/graph.rs`,
`Key` ~:476-482, `Key::id` ~:486, `Key::of` ~:495). The document index is
the document's place in the list sorted by URI, and the triple index
moves with every triple added above. So after another file is created, a
stored focus names a node of another document, and the kept positions go
to other nodes.

An id is made from what the node is, as far as the document says it:

- a blank node: the document's URI and the node's number in that document
  (`BlankId`, `src/syntax/mod.rs` ~:331). The parser numbers the blank
  nodes of a document in the order it meets them, so this id holds when
  other documents come and go, and when the document is edited below the
  node or without a new blank node above it. A blank node added above it
  in the same file still renumbers it: an anonymous node has no other
  name. That part of the finding stays, and is written in the follow-ups;
- a literal: the document's URI, its subject's id, its predicate, its
  text (with language or datatype), and a count only among equal ones. A
  triple added above it no longer changes it.

`Key::of` reads such an id back to the same node while the node exists
and gives no node otherwise (the request then answers as for an unknown
focus, which it handles today). The URI may be written as a short hash if
the ids get long, with the collision case tested. Ids of IRI nodes do not
change. The engine's size budget holds (`web/test/app-modules.test.mjs`
~:369).

**Blocked by:** none. **Status:** todo. **Size:** S to M (about 50 source
lines).

Files: `src/extensions/graph.rs` (`Key` and its two functions), `test/graph.test.mjs`, `web/test/graph-engine.test.mjs`.

- [ ] Red: `test/graph.test.mjs`, over the protocol as the audit's
  `t4.mjs`, "the ids of a blank node and a literal stay when another file
  or triple is added" (a `src/extensions/graph.rs` unit test beside it if
  the id function is easier to pin there): `b.ttl` with a blank node
  and a literal; read their ids; create `a.ttl`, which sorts first, with
  a blank node; add a triple above the literal in `b.ttl`: the two ids
  are the same strings, and a request with `focus` set to the blank
  node's id answers the neighbours it had. Fails on `main` (`focus _:0:1
  … now gives` the nodes of `a.ttl`).
- [ ] Class test, unit, table-driven: for a list of edits to a workspace
  (a document added before, after; a triple with no blank node added
  above, below; a document closed and opened; the open buffer in place of
  the disk copy), every node that is in the graph before and after has
  one id. One more row states the limit: a blank node added above renumbers
  the blank nodes after it in that file, and no other id.
- [ ] An id of a node that is gone gives the answer of an unknown focus,
  not another node.
- [ ] `layout.positions` keyed by the new ids keep each node's place
  across a filter change (`web/test/graph-ui.test.mjs` ~:362 passes
  unchanged; `web/test/graph-engine.test.mjs` gets one case).
- [ ] fmt, clippy, lib unit tests, `test/graph.test.mjs`; `node web/build.mjs && timeout 120 node --test --test-timeout=60000 web/test/graph-engine.test.mjs`.
