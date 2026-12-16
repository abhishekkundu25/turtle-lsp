# 11: Workspace replay oracle (class test for 06 to 09)

**What to build:** the class-level test of the workspace part: after any
order of file events and document events, the workspace answers as a fresh
workspace built from the final disk and the final open buffers. `src/oracle.rs`
proves this for edits to one document; nothing proves it across files, and
every finding of 06 to 09 is an event order nobody tried. Test code only.

A seeded generator makes event sequences over a temporary folder:

- file created, changed, deleted; folder deleted (also a folder named
  `x.ttl` or `vocab.json`); a file created again in a deleted folder;
- `prefixes.ttl`: created, changed, deleted on disk; opened, edited, saved,
  closed with and without unsaved edits; changed on disk while open;
- a JSON-LD context file: the same list;
- a catalog (`catalog-v001.xml`) and its folder;
- all of the above before `merge_initial_index`, between
  `expect_initial_index` and the merge, and after it.

The driver applies each returned `Effects` as `Server::apply` does (it
parses `Effects.reparse` with `prefix_jobs` and `reader().parse`, then
`add_reparsed`; it calls `settle_contexts` before each comparison). Then it
compares with the fresh workspace: each file's diagnostics, the
`references` of every IRI, and the knowledge index (`analysis::same_analysis`,
`src/analysis.rs` ~:1072, as `src/oracle.rs` uses it). A failure prints a
replay line (seed and iteration), as the chaos tests do.

**Blocked by:** 06, 07, 08, 09. **Status:** todo. **Size:** source 0; the
test is large (about 400 lines).

Files: `src/workspace/replay_tests.rs` (new; `#[cfg(test)] mod replay_tests;` in `src/workspace.rs`).

- [ ] `the_workspace_after_any_event_order_is_a_fresh_workspace`: 2,000 seeded sequences of up to 30 events, under 60 s in release; `REPLAY_SEED`, `REPLAY_ITERS` and `REPLAY_ONLY` rerun one.
- [ ] One fixed case per finding, named for it, reduced from the audit's scripts: `A1/S9/S9-5`, `S9-6`, `S9-7`, `S9-8`, `S9-9`, `A1/A5/A5-2`, `A5-6`, `B1/S9/B1-S9-5`, `B1-S9-6`, `B1-S9-7`, `B2/T6/b2-T6-12`, `B2/T1/b2-T1-12` (from `$SP/audit2/repro/fable-S9/e*.mjs`, `$SP/audit3/repro/b1-S9/{diff,diff2,prefix-event-order,unsaved-prefixes,ctx-during-index}.mjs`).
- [ ] Controls: the implementer reverts the fix of 07 and then of 08 locally and shows that the random test fails within its default iterations, with the replay line; the result is recorded in the README's Departures. A generator that cannot find a known bug is not done.
- [ ] No test reads a private field: the driver uses the `Workspace` methods the server uses, and compares through diagnostics, references and `same_analysis`.
- [ ] `timeout 120 cargo test --release --locked --lib -- workspace::replay_tests`.
