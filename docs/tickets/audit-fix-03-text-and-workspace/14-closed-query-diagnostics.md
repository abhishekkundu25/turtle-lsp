# 14: A closed query has one answer, whoever asks

**What to build:** a closed SPARQL file is read in three places with three
rules. The workspace-diagnostics pass reads it through the scan's rules; the
close handler (`wsdiag_closed`, `src/server/workspace_diagnostics.rs`
~:475-505) checks only the root prefix and the extension, then reads the
file itself (~:488-495); a document pull (`pull_diagnostics`,
`src/server.rs` ~:1536-1565, through `Session::find`, `src/ide/mod.rs`
~:118-125) tries only open SPARQL documents, then the RDF index, and turns
"no analysis" into an empty report. Add one `Workspace` method,
`closed_query(uri) -> Option<Arc<SparqlAnalysis>>`: `None` unless
`scan_reaches` (`src/workspace/disk.rs` ~:84-95) says the scan shows the
file, else the parse of the file as `sparql_files` keeps it
(`src/workspace/sparql_files.rs`). The close handler and the pull both use
it.

- `B2/T5/b2-T5-4`: a document pull for a closed `q.rq` says "clean" right
  after the server pushed two errors for it. The pull gives the same items.
  It carries no result ID for a closed query, so it is never "unchanged":
  queries are not in the knowledge index, and no counter names their text
  (`audit-fix-04`'s ticket 16 names the index state in the ID of a closed
  RDF file, which does not cover a query). `pull_diagnostics` sets
  `result_id` to none when the document is a closed query (~:1543).
- `B2/T6/b2-T6-13` (dup `B2/T5/b2-T5-5`): closing `node_modules/ignored.rq`
  publishes diagnostics that the pass never shows. The close handler shows
  only what `scan_reaches` reaches, and clears the rest.

**Blocked by:** none in this PR. `audit-fix-01/12-doc-key`
(`Session::find` and `pull_diagnostics` key documents by
`workspace::uri::normalize_uri`, which keeps the query and the fragment
after that ticket; no `DocKey` type lands). **Status:** done. **Size:** S
to M (about 60 lines; the read in `wsdiag_closed` is deleted).

Files: `src/workspace/sparql_files.rs` (the new method), `src/workspace/disk.rs` (`scan_reaches` ~:84: visibility only), `src/server/workspace_diagnostics.rs` (~:475-505), `src/ide/mod.rs` (~:118-125), `src/server.rs` (`pull_diagnostics` ~:1543: one line), `test/workspace-diagnostics.test.mjs`, `tests/diagnostics_agree.rs`.

- [ ] Red first, `B2/T5/b2-T5-4`: `test/workspace-diagnostics.test.mjs`, "a document pull for a closed query gives what the workspace pass pushed": `SELECT ?x WHERE { ?a bad:foo ?b }` in `q.rq`, pull before any open; a second pull with the first answer's ID is a full report again. Fails on `main` before the fix (an empty report). Repro: `$SP/audit3/repro/b2-T5/matrix.mjs`.
- [ ] Red first, `B2/T6/b2-T6-13`: `test/workspace-diagnostics.test.mjs`, "closing a query the scan skips shows nothing for it": `node_modules/ignored.rq`, a symbolic link and a file over the size limit. Fails on `main` before the fix. Repro: `$SP/audit3/repro/b2-T6/events.mjs`.
- [ ] Class test: `tests/diagnostics_agree.rs` gains `closed_files_agree`: for an RDF file and a query, each closed and (a) in the scan, (b) in a skipped folder, (c) behind a link: the CLI, the workspace pass, the push on close and the document pull give the same list (or all give none). It fails on `main` before the fix for the query rows.
- [ ] fmt, clippy, lib unit tests, `timeout 120 cargo test --release --locked --test diagnostics_agree`, `timeout 120 node --test --test-timeout=30000 test/workspace-diagnostics.test.mjs`.
