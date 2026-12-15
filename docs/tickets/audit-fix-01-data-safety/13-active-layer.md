# 13: One source per file: the buffer, else the disk copy, else the import

**What to build:** spec part 2 (B2/T1/b2-T1-11, A1/A5/A5-10,
A1/S9/S9-1). One file can be in the knowledge index two times, under two
layers, and every reader then sees both. Three findings, one rule: of the
sources that are the same file, only the first of open buffer, disk copy,
import is read.

**b2-T1-11 (critical).** `saved.ttl` is indexed from disk. The client
opens it with the language id `sparql` and types a query. `open_doc_from`
keeps the disk copy for a SPARQL buffer (`src/workspace.rs` ~:450-460: "A
SPARQL document never replaces an indexed RDF copy"), so a rename from
another document plans edits with the offsets of the saved Turtle text,
and the client applies them to the query (`SELECLong ?person`). Fix: an
open buffer supersedes the disk copy of its URI whatever its kind. A
SPARQL buffer registers nothing, so `sync` (~:632) removes the URI's
source; `close_doc` (~:594-606) indexes the file again when the scan would
(`is_rdf_file`), as it does for an RDF buffer.

Only the masking is a data change. `changed` (~:453) is true today when
the URI has no disk copy; for a SPARQL buffer it must be true only when an
indexed copy was masked (and, on close, only when one comes back). A
query file that the index never held (`q.rq`) opens and closes with no
data change, as today: `a_sparql_document_does_not_rerun_reasoning`
(`src/server/tests.rs` ~:358) and `a SPARQL file's open, edits and close
start no run` (`test/reasoning.test.mjs` ~:230) are the guards and pass
unchanged.

**A5-10 (high) and S9-1 (medium).** An import that resolves to a workspace
file is loaded as an `External` source under the key `import:<iri>`
(`src/imports/worker.rs` ~:128-146, registered in `Imports::apply`,
`src/imports/mod.rs` ~:529-560) beside the file's `Open` or `Disk` source.
Reasoning then reads the saved and the unsaved text together and reports a
contradiction that does not exist (`Server::reason`, `src/server.rs`
~:1969-1974, reads `knowledge().docs()`); go-to-definition and hover list
the file two times (`Knowledge::descriptions`, `src/knowledge/read.rs`
~:138-154). `extensions::query::sources` (~:116-130) already filters this
case for queries, for itself only.

Fix it where the sources are kept, `Knowledge` (`src/knowledge/update.rs`
~:205-258): an external source whose analysis has the URI of a workspace
source is kept but not active (no facts, not listed by `docs`, `sources`,
`descriptions`); it becomes active when the workspace source is removed,
and inactive again when one is set. Then every reader is right, and the
filter in `extensions/query.rs` (`workspace_uris`, ~:132-138, and its use
~:123) is deleted in this ticket.

**Blocked by:** 12 (same files). **Status:** todo. **Size:** M.

Files: **`src/workspace.rs`**, `src/knowledge/update.rs`, `src/knowledge.rs` (`Slot`), `src/extensions/query.rs`, `src/knowledge/tests.rs`, **`src/workspace/tests.rs`**, **`src/server/tests.rs`**, `test/reasoning.test.mjs`, `test/imports.test.mjs`.

- [ ] Red, b2-T1-11: `src/server/tests.rs`,
  `a_file_open_as_sparql_gets_no_edits_of_its_saved_rdf`: a root with
  `saved.ttl` (`<urn:A> <urn:p> <urn:o> .`) and `other.ttl`; open
  `saved.ttl` with `languageId: "sparql"` and the disk text; `didChange`
  to `SELECT ?person WHERE { ?person <urn:name> ?name }`; rename `urn:A`
  in `other.ttl`. Expected: no edit under `saved.ttl`'s URI, and
  references do not list it. After `didClose`, references list the disk
  triple again. Fails on `main` (the repro
  `$SP/audit3/repro/b2-T1/language.mjs` prints `SELECLong`).
- [ ] `sparql_documents_are_recognised_and_never_feed_the_index`
  (`src/workspace/tests.rs` ~:362) is rewritten where it pins the old
  rule: a SPARQL buffer at an indexed RDF file's URI masks the disk copy
  and close restores it. Its `DocKind::of` half stays.
- [ ] Red, A5-10: `test/reasoning.test.mjs`, "reasoning reads the unsaved
  text of an imported workspace file": `app.ttl` imports `b.ttl` by
  its `file:` IRI, A and B are disjoint, `b.ttl` is changed from `x a A`
  to `x a B` without a save, reasoning diagnostics on: no
  `turbowl/cax-dw`. Fails on `main`.
- [ ] Red, S9-1: `test/imports.test.mjs`, "a workspace file that is also
  an import is one source", beside `an import mapped by a
  local catalog makes its terms (and its imports') known` (~:210): for a
  relative import and for a catalog target that is a workspace file,
  definition returns one location and hover has one `Described in` link.
  Fails on `main` (two each).
- [ ] Class test, `src/knowledge/tests.rs` beside
  `external_sources_describe_but_do_not_count_as_workspace` (~:281): for
  every order, up to four steps, of {set open, set disk, add the import,
  remove the workspace source, remove the import} on one URI: `docs()`
  has at most one source with that URI, it is the first present of open,
  disk, import, and `descriptions` and the counts equal those of a new
  `Knowledge` built with that one source only (differential).
- [ ] Opening the masked file as SPARQL runs SHACL and reasoning once
  (its triples left the workspace); opening `q.rq` runs none (the two
  guards above).
- [ ] `test/query-request.test.mjs` passes with the filter deleted.
- [ ] The gated keystroke rows of `bench/perf.mjs` (`keystroke`,
  `jsonld-keystroke`) do not move: `Knowledge::set` gets one map lookup.
- [ ] fmt, clippy, lib unit tests, `test/{reasoning,imports,query-request,sparql-rename}.test.mjs`.
