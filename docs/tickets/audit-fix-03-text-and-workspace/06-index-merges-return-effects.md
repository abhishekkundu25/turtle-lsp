# 06: Merging an index says what must be parsed again

**What to build:** ARCHITECTURE.md's rule is that a `Workspace` change
returns `Effects` and `Server::apply` acts on them. Two mutators do not
follow it: `merge_initial_index` (`src/workspace/disk.rs` ~:175-186) and
`add_reparsed` (~:237-270) return nothing useful, and the server builds
`Effects { data, knowledge }` by hand after each (`merge_index`,
`src/server.rs` ~:1418-1446; `reindexed`, ~:1242-1255). So the merge cannot
say "these files were read with prefixes or contexts that changed since".
Both return `Effects`; the server applies them.

- `A1/S9/S9-9`: a `prefixes.ttl` saved, or changed on disk, before the
  initial index is merged leaves every closed file below it with the old
  prefixes for the session. `merge_initial_index` compares each merged
  file's `analysis.external` with `external_prefixes_as` now and lists the
  files that differ in `Effects.reparse`.
- `B1/S9/B1-S9-7`: the same for a JSON-LD context file that changed while
  the index was built: `touched` holds what changed, not what depends on it.
  When `context_changes` moved since `expect_initial_index` (~:168), each
  merged file with a non-empty `asked` list goes in `Effects.reparse` (the
  reader parses with the loader, as `add_reparsed` already expects).

**Blocked by:** none. **Status:** done. **Size:** S (about 50 lines; two
hand-built `Effects` values are deleted).

Files: `src/workspace/disk.rs` (~:168-186, ~:237-270; not `files_changed`, not `remove_under_any`), `src/server.rs` (`reindexed` ~:1242-1255, `merge_index` ~:1418-1446), `src/workspace/tests.rs`, `src/server/review_tests.rs`.

- [ ] Red first, `A1/S9/S9-9`: `src/workspace/tests.rs`, `a_prefix_file_changed_before_the_initial_index_lands_reaches_the_files_it_serves`, beside `what_changed_before_the_initial_index_landed_is_not_undone_by_it` (~:753): `expect_initial_index`, change `prefixes.ttl` on disk (`files_changed`), `merge_initial_index` with files read before the change; after the returned `reparse` is applied, a file below uses the new namespace. Fails on `main` before the fix. Repro: `$SP/audit2/repro/fable-S9/e14b.mjs <tree> 20`.
- [ ] Red first, `B1/S9/B1-S9-7`: `src/workspace/tests.rs`, `a_context_changed_during_the_initial_index_reaches_its_closed_users`, beside `a_file_rewritten_during_the_initial_index_follows_its_new_context` (~:2649). Fails on `main` before the fix. Repro: `$SP/audit3/repro/b1-S9/ctx-during-index.mjs`.
- [ ] `src/server/review_tests.rs`: the server applies what the merge returns: after the index lands, a `references` request finds the term in a file that was read with the old prefixes (drives `merge_index` as the existing tests of this file drive the pass).
- [ ] A merge with nothing changed returns no `reparse` (no second parse of the workspace at start-up): asserted in the first test's control case.
- [ ] fmt, clippy, lib unit tests, `timeout 120 node --test --test-timeout=30000 test/prefix-rename.test.mjs`.
