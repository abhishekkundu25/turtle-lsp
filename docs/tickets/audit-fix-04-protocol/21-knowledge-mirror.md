# 21: One mirror of the index for worker threads

**What to build:** a deduplication with no audit ID (issue #71 in the
plan). Two places copy the knowledge index for a thread: `Mirror::sync`
(`src/server/workspace_diagnostics.rs` ~:299-333), which keeps one copy
across passes and sets only the sources that changed, and `rebuild`
(`src/extensions/graph.rs` ~:83-96), which builds a new index from every
source for each `turtle/graph` request. The per-source loop is the same.

Core change, on its own (an extension must not reach into `server`): move
`Mirror` to the knowledge library (`src/knowledge/mirror.rs`,
`pub(crate)`), unchanged. Then, as the extension's change: the graph
request syncs one kept mirror in place of `rebuild`, and `rebuild` is
deleted. The mirror is kept where the graph runs are kept
(`extensions::Runs`, `src/extensions/mod.rs` ~:56-100), behind a lock that
only graph requests take.

No finding of this PR needs this ticket, and it blocks none. It can move to
PR 12 unchanged.

**Blocked by:** none. It moves ~:299-333 of
`src/server/workspace_diagnostics.rs` and changes the one call at ~:285; 19
comes after it. **Status:** done (b1e6052a). **Size:** S to M (about
40 lines moved, about 30 changed in `graph.rs`).

Files: `src/knowledge/mirror.rs` (new), `src/knowledge.rs` (one `mod` line), `src/server/workspace_diagnostics.rs` (~:285, ~:299-333), `src/extensions/graph.rs` (~:55-96), `src/extensions/mod.rs` (the kept mirror), `test/graph.test.mjs`.

- [ ] Before the move: `src/extensions/graph.rs` tests, `a_rebuilt_index_answers_what_the_index_answers` (~:1321), is rewritten against the mirror: after any of a set of changes (a source added, replaced, removed; an import added), a synced mirror answers what the index answers.
- [ ] Red first (a cost, not a wrong answer): `test/graph.test.mjs`, "a second graph request on an unchanged workspace does not copy the index again": on a workspace of 20,000 triples, the second `turtle/graph` request takes at most half the time of the first (best of five each). Fails on `main` before the fix (the two take the same time). If the gap on `main` is inside the noise, the ticket stops here and reports the numbers: then the move alone is done and the kept mirror is dropped.
- [ ] `test/graph.test.mjs` and `web/test/graph-engine.test.mjs` stay green (the browser build has no thread and no kept mirror).
- [ ] The `boundaries` test in `src/lib.rs` passes: `knowledge` names no `server` and no `extensions`.
- [ ] fmt, clippy, lib unit tests.
