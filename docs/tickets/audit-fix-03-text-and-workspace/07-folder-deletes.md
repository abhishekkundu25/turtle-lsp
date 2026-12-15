# 07: A deleted folder takes everything it held

**What to build:** one `Deleted` event for a folder (the `**/*` delete
watcher, `src/server.rs` ~:1591-1596) must remove all that the workspace
knows below it. Today `files_changed` (`src/workspace/disk.rs` ~:375-452)
and `remove_under_any` (~:339-372) drop only the indexed files and the
SPARQL list.

- `B2/T6/b2-T6-12`: a deleted path is treated as a folder only when no
  file kind names it (`!is_watched_file`, ~:383). A folder named `vocab.json`
  or `data.ttl` keeps its triples. Every deleted path inside the watched
  area is also tried as a folder (the batched descendant removal is one pass
  over the index, as now); its file event is still handled.
- `A1/S9/S9-5`: `remove_under_any` leaves `prefix_dirs` and `prefix_files`.
  A `prefixes.ttl` below a deleted folder is handled as a deleted prefix
  file (`prefixes_changed(Some(file))`), so files made later in a folder of
  that name do not get its prefixes.
- `A1/S9/S9-6`: `remove_under_any` never looks at the context users. For
  each recorded context URL below a deleted folder it runs
  `context_changed(url, true)`, so the documents that use it are analysed
  again and report `jsonld-context`.
- `B2/T7/b2-T7-11`: `watched_files_changed` (`src/server.rs` ~:1184-1210)
  retries imports only for an event that names an import source. A batch
  that holds a deleted folder also calls `self.imports.retry()` once, so a
  catalog below it stops mapping.

**Blocked by:** 08 (lock only: both edit `files_changed` in
`src/workspace/disk.rs`, a few lines apart). 06 edits other functions of
that file. **Status:** todo. **Size:** S to M (about
80 lines).

Files: `src/workspace/disk.rs` (~:339-372, ~:379-387), `src/server.rs` (`watched_files_changed` ~:1184-1210), `src/workspace/tests.rs`, `test/imports.test.mjs`.

- [ ] Red first, `B2/T6/b2-T6-12`: `src/workspace/tests.rs`, `a_deleted_folder_named_like_a_file_forgets_the_files_below_it`, beside `a_deleted_folder_forgets_the_files_below_it` (~:1939): index `vocab.json/a.ttl`, send one `Deleted` for `vocab.json`. Fails on `main` before the fix. Repro: `$SP/audit3/repro/b2-T6/events.mjs`.
- [ ] Red first, `A1/S9/S9-5`: `src/workspace/tests.rs`, `a_deleted_folder_takes_its_prefix_file_along`: after `Deleted(sub/)`, a new `sub/a.ttl` with no `prefixes.ttl` reports `undeclared-prefix`. Fails on `main` before the fix. Repro: `$SP/audit2/repro/fable-S9/e8.mjs`.
- [ ] Red first, `A1/S9/S9-6`: `src/workspace/tests.rs`, `a_deleted_folder_takes_its_context_file_along`, beside `closing_a_context_file_with_unsaved_edits_reaches_its_users` (~:1748): an open `data.jsonld` reports `jsonld-context` after `Deleted(ctx/)`. Fails on `main` before the fix. Repro: `$SP/audit2/repro/fable-S9/e10.mjs`.
- [ ] Red first, `B2/T7/b2-T7-11`: `test/imports.test.mjs`, "deleting the folder that holds the catalog stops its mappings": the import is unresolved after one `Deleted` event for `maps/`. Fails on `main` before the fix. Repro: `$SP/audit3/repro/b2-T7/folder.mjs`.
- [ ] The existing `a_file_created_in_a_folder_deleted_in_the_same_batch_stays_indexed` (~:1975) and `removing_a_folder_drops_the_files_below_it_and_only_those` (~:609) stay green; a deleted plain file with a watched extension does not start a second pass over the index when nothing is indexed below it.
- [ ] The class test for these four is the replay oracle of ticket 11.
- [ ] fmt, clippy, lib unit tests, `timeout 120 node --test --test-timeout=30000 test/imports.test.mjs test/workspace-diagnostics.test.mjs`.
