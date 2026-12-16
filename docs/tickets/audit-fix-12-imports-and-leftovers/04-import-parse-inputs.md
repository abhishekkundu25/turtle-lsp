# 04: An import is parsed with what its file would have in the workspace: contexts and project prefixes

**What to build:** spec decision 4. Findings: `B1/S9/B1-S9-3`,
`B2/T7/b2-T7-9`; and the memo they key (plan item P6, no row).

- B1-S9-3: `imports::load::parse` (`src/imports/load.rs` ~:696-787) reads
  JSON-LD with the bundled contexts only. An import whose `@context` is a
  URL or a file loads with no context: none of its terms is known, and
  its status is "loaded". `resolve` (`src/imports/worker.rs` ~:104-171)
  builds one context loader per pass from the request's cache, network
  flag and private-host flag (`src/jsonld/loader.rs`: a `pub(crate)`
  constructor beside `with` ~:336; `Analysis::with_loader` exists) and
  passes it down to `parse`. A context that still fails makes the status
  `Truncated` with the context's message (or `Unresolved` when no triple
  is left). **Local choice 12-B (a context written relative to a
  catalog-mapped file): recommended "the loader maps a context URL under
  the import IRI's folder to the same path under the file's folder; `@id`
  values keep the import IRI as their base".** If the maintainer does not
  want that mapping, such an import is `Truncated` with the context
  message, and only fetched imports get their contexts.
- b2-T7-9: a workspace ontology that uses its project's `prefixes.ttl`
  is refused as an import ("none of its triples is usable"): the import
  path gives every file an empty prefix map (~:740). `Request`
  (`src/imports/mod.rs` ~:91-105) carries the settings prefixes; for
  Turtle and TriG `load_file` (~:504-551) overlays the nearest prefix
  file (`find_prefix_file`, `src/workspace/prefixes.rs` ~:255-282). The
  overlay loop written two times in `prefixes.rs` (~:97-101, ~:136-141)
  becomes one function that the import path also calls.
- The memo (`Memo::files`, `src/imports/worker.rs` ~:10-18;
  `load_file` ~:514-521, ~:546-549) is keyed by path with the base
  compared inside, and nothing is ever removed. Its key becomes (path,
  base); what makes an entry valid also covers the prefix map and the
  network flag; at the end of a pass the entries the pass did not use,
  and failures older than the retry time, are dropped.

**Blocked by:** 03 (lock: `load`, `load_file`, `loader.rs`), 07 (lock:
`resolve`). Builds on PR 03 (ticket 08, the prefix file's state, edits
`workspace/prefixes.rs`). **Status:** todo. **Size:** M (about 150
lines).

Files: **`src/imports/load.rs`** (`load` ~:158-276, `load_file` ~:504-551, `parse` ~:696-787), **`src/imports/worker.rs`** (`Memo` ~:10-18, `resolve` ~:104-171), **`src/imports/mod.rs`** (`Request` ~:91-105, `resolve_now` ~:224-259, `sync` ~:394-447), **`src/jsonld/loader.rs`** (a constructor beside ~:336), `src/workspace/prefixes.rs` (~:85-151, ~:255-282), **`src/batch.rs`** (`Input::new` ~:566, one argument), `src/server.rs` (`sync_imports` ~:1267-1277).

- [ ] Red first, `src/imports/worker.rs` tests, each fails on the base: `a_jsonld_import_reads_its_remote_context` beside `a_trig_and_a_jsonld_import_are_read_in_their_own_syntax` (`/remote.jsonld` with `"@context": "ctx.jsonld"`, network on: `/ctx.jsonld` is requested and `j:Thing` is an `owl:Class` with its label; base: one request, status loaded, no term); `a_local_import_uses_its_folders_prefixes` beside `imports_resolve_transitively_through_catalog_and_cache_with_cycles` (`prefixes.ttl` with `ex:`, a catalog entry to `book.owl` that uses `ex:Book`: loaded; base: unresolved); `two_iris_mapped_to_one_file_are_both_served_from_the_memo` (a second pass over two IRIs that a catalog maps to one file reads neither again: both loads answer "not fresh"; base: each parse replaces the other's entry and both are read again).
- [ ] Class tests: a table of where the context is (inline, remote, a file beside the import, not bundled with the network off): the triples, or `Truncated`/`Unresolved` with the context message, never "loaded" with no terms; a local import with its header inline and the same import through `prefixes.ttl` give the same triples.
- [ ] A changed settings prefix or network flag starts a new pass and does not reuse a parse made without it.
- [ ] The memo does not grow: `a_file_no_longer_imported_leaves_the_memo` (pass 1 imports a and b, pass 2 only a: the memo holds one file). This one test reads the memo's length through a `cfg(test)` accessor: memory held for the life of the worker thread has no public seam, and the claim is "no leftover", as the precedent allows for "no extra work" claims.
- [ ] Budget: `node bench/perf.mjs --only check-cli` (row `check-workspace`) and `--only editing` do not move outside the spread (the loader is built once per pass, not per import).
- [ ] fmt, clippy, lib unit tests, `test/imports.test.mjs`, `test/cli.test.mjs`, `test/jsonld.test.mjs`, `node web/build.mjs` and `web/test/engine.test.mjs` (the browser build has no desktop loader).
