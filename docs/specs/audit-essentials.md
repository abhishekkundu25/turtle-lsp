# Audit essentials: one seam per root cause

Status: in progress. Tickets:
[../tickets/audit-essentials/](../tickets/audit-essentials/README.md).
Phase 1 of 2; phase 2 is [audit-performance.md](audit-performance.md).
Fixes the P0 and P1 items of the repo-wide audit of `e45b2821` (version
0.21.3): [ESSENTIAL-FIXES.md](../audits/2026-12-02/ESSENTIAL-FIXES.md), with
the evidence in [reports/](../audits/2026-12-02/reports/) and the triage in
[triage/](../audits/2026-12-02/triage/). Every finding was checked again
against the code before this spec (2 December 2026): all are real; A1-3,
A3-4, A6-9, A7-5 and A8-11 are narrower than the report says, and the
records below use the narrower form.

## Problem Statement

The audit found 31 P0 and P1 defects. Most are not one-off: seven patterns
produced them, and each pattern has more instances than the audit named.

1. **Edits and saves planned against an older document.** A quick fix from a
   diagnostic the client sent back deletes a valid triple after an edit
   (A3-3, and the same in SPARQL). VS Code for the Web applies an RDF/XML
   rename at the wrong place when a `didChange` comes in the same batch
   (A10-4). Closing an edited file without saving leaves its SHACL results on
   other files (A8-2). Typing during a workspace-diagnostics pass leaves
   diagnostics of deleted files (A8-11). In the browser Editor, a read-only
   tab can write to disk (A10-1), Save overwrites changes made outside the
   editor (A10-2), and a workspace handover can lose unsaved edits (A10-3).
2. **Prefix scope worked out in each feature.** Rename uses the prefixes at
   the end of the file (A1-3 = A3-1); renaming a `prefixes.ttl` prefix misses
   SPARQL files and later redeclarations (A3-2); go-to-definition takes the
   first of two declarations while the map uses the last (A3-9); organise
   prefixes deletes a prefix a broken statement uses (A3-7); a JSON-LD
   prefix hovers as an empty namespace (A3-10); completion imports the
   catalogue's main namespace, not the one the term uses (A2-1), and can add
   a second JSON-LD `@context` key with the name of an existing term (A2-2);
   a JSON-LD rename writes a name its own check refused (A5-5).
3. **Text written into another syntax without encoding.** Completion in a
   SPARQL query inside a Turtle string can end the string (A2-3); a JSON-LD
   key with a quote is inserted raw (A2-4); an escaped JSON-LD prefix gives
   wrong ranges and can panic in inlay hints (A3-4); JSON-LD rename compares
   escaped with decoded text (A5-2, A5-3).
4. **Budgets and cancellation in some loops, not all.** `sh:lessThan` (A7-1),
   a cyclic `sh:path` (A7-3, also on the editor's main thread), the placement
   of SHACL results (A7-11), `COUNT(DISTINCT …)` (A6-3), `MINUS` (A6-9), and
   JSON-LD context recursion, which overflows the stack and kills the process
   (A5-1).
5. **Readers that accept invalid input in silence.** N-Triples rewrites
   `/./` in absolute IRIs (A1-1); RDF/XML takes `rdf:datatype` with
   `rdf:resource` (A4-5), property attributes on a node element (A4-6) and
   names that are not QNames (A4-7) without an error.
6. **Exit codes that pass on failure.** A SHACL warning hides an equal
   violation (A7-4); an unreadable folder is skipped in silence (A9-3); `check
   --fix` can write one file's text into another (A9-1).
7. **Wrong answers in the query and SHACL engines.** A failed nested check
   counts as "conforms" and is cached (A7-5); a dataset's violation reached
   through a shared node is not reported (A7-2); an RDF 1.2 triple term in a
   query does not match the data (A6-1); one large subject slows every later
   repeat check (A6-5, a regression from #168).

## Solution

One rule, and where it can be, one seam per pattern. Each fix ticket goes
through its pattern's seam, and every instance of the pattern found in
grounding moves to it, not only the instance the audit named.

1. **An edit is applied only to the text it was planned for.** In Rust, a
   quick fix converts its range without clamping and checks that the text
   under it is still what the diagnostic described; opening or closing a
   buffer whose text differs from disk is a data change; a workspace pass
   keeps what it already swept when an edit interrupts it. In VS Code for the
   Web, an edit is stamped with the client version it was computed for, or
   refused. In the browser Editor, one owner holds ownership and persistence:
   a tab that does not own the workspace cannot write, a save compares the
   disk with the version the tab loaded, and a handover locks, flushes and
   confirms only on success.
2. **One position-aware prefix scope.** `features::prefixes` answers "which
   binding governs this name at this offset" for every document kind, from
   the data the analysis already keeps. Rename, go-to-definition, hover,
   organise prefixes, the unused-prefix check and completion ask it. A
   written name must read back as the target IRI.
3. **One encoder per host syntax, beside its decoder.** `syntax::strings`
   for Turtle and SPARQL strings (all four delimiters, with the position map);
   `jsonld::json` for JSON strings and keys. Ranges computed from decoded
   text are mapped back to source bytes where they are made.
4. **Every loop over user data polls cancel and stops when its sink is
   full; a loop whose work can exceed its values also charges steps.** SHACL
   gets one meter (`Sink`, `Run::each`, `Run::charge`) that the constraint
   loops go through; paths get a node limit and a cycle check; the vendored
   evaluator counts DISTINCT aggregate state and ticks in `MINUS`; JSON-LD
   context definition has a depth limit.
5. **A tolerant reader recovers, and still reports each departure from its
   grammar through its own error sink**, at the severity its sibling path
   uses.
6. **Anything that leaves input out of a run sets the run's `incomplete`
   flag** (exit 2) with one warning, and equal diagnostics keep the most
   severe.
7. **SHACL has three verdicts**: conforms, violates, unknown. Unknown is not
   cached and makes `sh:not`, `sh:or`, `sh:xone`, `sh:and`, `sh:node` and
   qualified shapes unknown, reported as a failure, not a result. A dataset's
   focus nodes include the shared nodes its triples can reach through the
   shapes' paths.

## User Stories

1. As a CLI user in CI, I want `check` to fail when a SHACL violation exists, even when a warning has the same range and message, so that invalid data does not pass.
2. As a CLI user in CI, I want `check`, `format` and `query` to exit 2 and name the folder when a folder cannot be read, so that a partial scan never passes.
3. As a CLI user, I want `check --fix` to write each file's own fixes, even when two file names print the same, so that no file gets another file's text.
4. As a CLI user, I want a non-UTF-8 argument to give a usage error, not a panic, so that scripts get a clean exit code.
5. As a user opening an untrusted JSON-LD file or remote context, I want a deep chain of term definitions to give an error, so that the server and CLI do not crash.
6. As a user, I want a quick fix from a diagnostic that is no longer current to do nothing, so that it never deletes a triple I just typed.
7. As a SPARQL user, I want the same for quick fixes in queries.
8. As a VS Code for the Web user, I want a rename computed for an older text to be refused, so that it is never applied at the wrong place.
9. As a user who closes an edited shape file without saving, I want SHACL results on other files to follow the file on disk, so that no stale errors stay.
10. As a user who reopens an unsaved buffer, I want it validated at once, so that I see its results without typing.
11. As a user who types during a workspace-diagnostics pass, I want diagnostics of deleted files and folders cleared, so that no ghost diagnostics stay.
12. As a user, I want a file that cannot be read any more to stop contributing its old triples, so that results match the disk.
13. As a browser-Editor user with a second, read-only tab, I want that tab unable to save, replace or revert files on disk, so that it never overwrites the owner's work.
14. As a browser-Editor user, I want Save to ask before it overwrites a file that changed on disk, so that I do not lose changes made outside the editor.
15. As a browser-Editor user handing the workspace to another tab, I want the handover to complete only after my edits are stored, so that I never lose unsaved work.
16. As a browser-Editor user, I want a store conflict to stay visible and a move to be all or nothing, so that the workspace never ends half-moved.
17. As a user renaming an IRI in a file that declares one prefix twice, I want the prefix in force at the IRI used, so that the new IRI is right.
18. As a user renaming a prefix in `prefixes.ttl`, I want every Turtle and SPARQL file that uses it renamed, up to each file's own redeclaration, so that no file has an undeclared prefix after.
19. As a user, I want go-to-definition on a prefix declared twice to land on the declaration in force.
20. As a user repairing a broken statement, I want organise prefixes to keep the prefixes that statement uses, so that organise-on-save does not delete them.
21. As a JSON-LD user, I want hover on a compact IRI's prefix to show its namespace and where the context defines it.
22. As a user completing a `https://schema.org/` term, I want the prefix import to use `https://schema.org/`, so that the inserted IRI is the term's IRI.
23. As a JSON-LD user, I want a prefix import never to add a second `@context` key with the name of an existing term.
24. As a JSON-LD user, I want a rename that cannot be written correctly to be refused, not written wrong.
25. As a JSON-LD user, I want a rename that would repeat an escaped key, or a context reference written with escapes, to be handled, so that the graph does not change.
26. As a SHACL author, I want completion inside a `sh:select` string to keep the Turtle string valid whatever its delimiter, so that the file still parses.
27. As a JSON-LD user, I want a completed key with a quote or backslash escaped.
28. As a JSON-LD user with escaped prefixes, I want inlay hints, highlights and lints at the right place and no panic.
29. As a SHACL user, I want `sh:lessThan` on large value sets, a cyclic `sh:path` and many results on one row to stop at the budget and on cancel, so that the editor stays responsive.
30. As a SHACL author, I want a shape whose path is cyclic or too large reported as a failure, in the lint and in validation.
31. As a SHACL user, I want a nested check that failed (a SPARQL error, a timeout, a bad path, a bad regex, `?failure`) reported as a failure, never as "conforms", so that `sh:not` does not produce false violations.
32. As a SHACL user with a dataset, I want violations the dataset causes on shared nodes reported, so that the dataset is fully validated.
33. As a query user, I want `COUNT(DISTINCT …)` held to `query.maxBufferedRows`, and `MINUS` to stop at the time limit and on cancel.
34. As a query user, I want a triple term in a query to match the same triple term in the data.
35. As a query user, I want `EXISTS` inside an aggregate held to the join-width limit.
36. As a user of a large graph, I want repeat marking to cost the same after one large subject as before it.
37. As an N-Triples user, I want absolute IRIs kept as written, `/./` and `/../` included.
38. As a Turtle user, I want a prefixed name whose escapes make an invalid IRI reported.
39. As an RDF/XML user, I want `rdf:datatype` with `rdf:resource`, property attributes on a node element, names that are not QNames, control characters and `]]>` in text, and malformed XML declarations reported as errors, so that I learn the file is invalid.

## Implementation Decisions

### Pattern 1: an edit applies only to the text it was planned for

- **Rust quick fixes.** `Analysis` (and the SPARQL analysis) gets an exact
  position conversion beside the clamping one: `None` when the LSP range does
  not convert back to the same position. Quick fixes in `features::quickfix`
  and `sparql::features::actions` use only the exact form, then check per
  code that the diagnostic still holds: a prefix code needs a declaration with
  that exact span that is still unused or still a duplicate; a Replace fix
  carries a new `was` field (the text under the range when the diagnostic was
  made) and is refused when the text differs. A diagnostic without `was` gets
  no Replace fix. The three Replace producers (diagnostics, lint, curation)
  fill `was`. A content check needs no state, so it also holds in the browser
  engine and the CLI batch.
- **Open and close are data changes.** `Workspace::open_doc_from` and
  `close_doc` set the `data` effect when the effective text differs from the
  disk copy (or there is no disk copy); `Server::apply` then runs SHACL and
  reasoning once, and the open/close reasoning call is skipped when `data` is
  set. The SHACL typing timer is cleared as on save. In `Spawn::Inline`, the
  debounced path stays.
- **Workspace-diagnostics passes keep their sweep.** The pass state keeps
  `all` and the set of files already received through an interruption, skips
  them when it resumes, and resets them only on `invalidate_all`. Deleted
  folders and deleted SPARQL files reach the pass through `Effects.on_disk`
  and clear what is shown below them. The disk reindex forgets a file whose
  read failed (A8-5), as the SPARQL file list does.
- **VS Code for the Web.** `Layers` records the client version each server
  version was sent for; the handler refuses an edit that names a superseded
  version with ContentModified (-32801), never `null`.
- **Browser Editor.** `workspace-store.js` owns ownership and persistence:
  `release()` drains `flush()` until nothing is dirty and reports ok;
  `setReadOnly` keeps unsaved paths when the release failed; a conflict is a
  kept state; `claim()` posts "handed-over" only on success and "refused"
  otherwise, and `ask()` does not take over after "refused". `handOver` locks
  (read-only, editors read-only, diff view closed), releases, and confirms only
  on success; on failure the tab keeps ownership and offers Download or
  Export. `editor.js` has one disk writer, the only `createWritable`: it
  checks ownership before and after each await and compares the disk file with
  `f.disk` (a new file must not exist) before it writes; on a difference it
  asks Compare, Overwrite or Cancel. Search Replace, Compare with Saved and
  Preview-format Apply write through it. The IndexedDB store deletes with a
  revision and aborts a move on any conflict (A10-5); Save awaits the flush
  (A10-6).

### Pattern 2: one prefix scope

- **Home: `features::prefixes`**, the existing module for the prefixes in
  scope at an offset. Its public shape (sketch, for the decision only):

  ```rust
  pub(crate) enum Binding<'a> { Declared(&'a PrefixDecl), Query(u32), Context(DefId), PrefixFile, Setting }
  impl Scope {
      pub(crate) fn at(a: &Analysis, offset: u32) -> Scope;        // one arm per syntax
      pub(crate) fn taken(&self, name: &str) -> bool;              // JSON-LD: any term name
  }
  pub(crate) fn binding<'a>(a: &'a Analysis, name: &str, offset: u32, pf: Option<&Analysis>) -> Option<Binding<'a>>;
  pub(crate) fn effective<'a>(pf: &'a Analysis, name: &str) -> Option<&'a PrefixDecl>; // last wins
  pub(crate) fn used_names(a: &Analysis) -> FxHashSet<&str>;        // survives error recovery
  ```

- It is a query over stored data: Turtle and TriG keep `parsed.prefixes` in
  text order, SPARQL keeps `PrefixSource` per reference, JSON-LD keeps the
  active context per object scope and the definition per compact use. RDF/XML
  keeps its own position-aware computations (`rdfxml` may name only
  `syntax`). The JSON-LD rule for "a prefix term" goes in `jsonld` (which may
  not name `features`), and the seam calls it.
- **Subtract first:** `navigation::jsonld::prefixes_at`, three of the four
  copies of the JSON-LD prefix-term filter, the SPARQL `scope_at`, the two
  hand-rolled sweep cursors, and the "used prefixes" code in diagnostics (moved
  into `used_names`, which organise prefixes then uses).
- **The write rule:** a written name must read back as the target IRI.
  Completion imports the namespace the IRI actually has (namespace plus local
  name equals the IRI); a vocabulary lookup returns that namespace too. The
  JSON-LD rename keeps its own `expand_iri` check and returns an error when
  no spelling passes it.
- **Same bug, beyond the audit, in scope:** SPARQL completion and hover use
  the prefixes at the end of the query, SPARQL diagnostics use the last
  `PREFIX` for every use, SPARQL go-to-definition takes the first of two
  declarations, and the unknown-term fix writes `http://schema.org/` for a
  `https://` term. Each moves to the seam in the ticket that owns its file.
- **Cheap SHOULD items closed here:** A3-9 (`effective`), A6-12 (a SPARQL
  rename filters on `Declared(_)`), A5-13 (the JSON-LD source index records a
  `null` context reset and does not look past it).

### Pattern 3: one encoder per host syntax

- **`syntax::strings`** (new, a library file naming only `syntax`): `Quote`
  (the four delimiters), `value` (moved from the parser's string reader),
  `escape(text, quote)` (backslash and the delimiter's quote in all four;
  also line breaks in short strings), `quoted(text)`, and `StringMap`, the
  map between value offsets and raw offsets (moved from `features::embedded`,
  with a fast path when the string has no escapes, which closes A2-5's
  quadratic offset). The two duplicate quoting helpers (completion ranking,
  query render) use `quoted`. Embedded-query completion encodes the main
  edit, the prefix edits and the insert-and-replace arm, and drops an item
  whose edited token does not decode to the edited query.
- **`jsonld::json`**, beside `Parser::decode`: one escape `step` shared by
  the decoder and the new `value`, `source_offset` (decoded to raw; `None`
  inside an escape), `escape` (moved from the rename's `json_escape`) and
  `quoted`. JSON-LD completion escapes a key label; the rename compares
  decoded keys and finds escaped context references by definition, not by
  raw text.
- **Ranges are mapped where they are made.** The expander stores the compact
  form's prefix length in decoded bytes; where a cached form meets a source
  span, the length is converted with `source_offset`, and an IRI whose split
  falls inside an escape is recorded as a full IRI, not a compact use. One fix
  in the producer corrects inlay hints, highlights, lints and semantic tokens.
  The inlay slice also uses a checked `get`.

### Pattern 4: budgets and cancellation

- **SHACL meter**, `shacl::validate::meter` (a child module, so it sees
  `Run`'s fields): `Sink` (the results and the room left), `Run::poll` (counts
  toward the next cancel poll), `Run::charge` (also spends steps), and
  `Run::each` over an opaque `Values`, the only way to loop over a focus
  node's values. It replaces the `emit` and `each` closures and the cap checks
  in `check` and in SHACL-SPARQL. Loops whose work can exceed their values
  charge: the `sh:lessThan` inner loop (A7-1), `sh:closed` over a node's
  triples, the superclass walk (A7-10), and `sh:uniqueLang` (made a map). Loops
  linear in their values only poll, so a large valid workspace does not get a
  false "not fully validated".
- **Structural check:** a table test with an exhaustive `match` on the
  constraint enum (no wildcard) runs each constraint on a large input with a
  small budget and a counting cancel, and expects capped, cut or cancelled.
  A new constraint does not compile until it has a row.
- **Paths:** `path_at` carries a visiting set and a node limit; a cyclic or
  too-large path is an invalid path, which validation reports as a failure
  ("too large" added to the message) and the lint reports at the path.
- **Placement** of SHACL results indexes a row once per `(focus, path,
  inverse)` and polls cancel every 256 results (A7-11).
- **SHACL-SPARQL** sets `with_max_kept_tuples` and maps "kept too many" to a
  failure.
- **Vendored spareval:** `accumulate` takes the `KeptTuples` and keeps one per
  new DISTINCT entry (A6-3); the two `MINUS` filters tick per left row and per
  right candidate and end with `Cancelled` once, as the hash join does (A6-9).
  The hunks are folded into `vendor/spareval/cancellation-in-joins.patch` (the
  whole diff of `eval.rs`), so `tools/check-vendor.sh`'s row stays as it is;
  `PATCH.md` gets the bullets, the rule, and the tests. `query::run` checks
  its watch before the graph build (A6-4, the cheap half), and the join-width
  check visits aggregate expressions (A6-7).
- **JSON-LD:** `Processor` counts definition depth and fails past
  `json::MAX_DEPTH` with `ContextOverflow` (A5-1).

### Pattern 5: tolerant readers report

- RDF/XML uses its two existing sinks: `Grammar::error` (`rdfxml-syntax`) for
  A4-5 and A4-6, through one small helper that also replaces the two copied
  attribute-conflict loops; `Scanner::error` (`xml-syntax`) for A4-7 (a new
  `is_qname`, also after `xmlns:`), A4-8 (control characters and `]]>` in
  text, found by the existing byte scan) and A4-12 (malformed XML
  declarations). OWL/XML shares the scanner and gets the same errors.
- The oxrdfxml comparison table lists each case where the two now depart.
- N-Triples and N-Quads keep absolute IRIs as written (A1-1): the line-based
  syntaxes skip dot-segment removal, and relative IRIs keep resolving (they
  are already reported). A prefixed name whose escapes give an invalid IRI
  gets the warning the `<…>` path gives, and is not cached (A1-5).
- Behaviour users see: `<owl:Class rdf:resource="…"/>` in an imported
  ontology now marks the import partial (`import-truncated`).

### Pattern 6: a run that could not do its job fails

- The CLI's `Workspace.incomplete` (exit 2) is the one place this is
  decided. The disk scan returns `unreadable` folders and entries; the CLI
  warns `"<dir>: cannot be read: <error>; skipped"` and sets `incomplete`. The
  exit-code help text names the case.
- `check --fix` pairs fixes with files by position, not by display name;
  the batch carries the index it already has (A9-1, also A9-9's quadratic
  lookup). The JSON output keeps names.
- `main` reads `args_os` and gives a usage error (exit 2) for an argument
  that is not UTF-8 (A9-14).
- SHACL diagnostics deduplicate through a key-to-index map and keep the most
  severe of equal diagnostics, merging related information (A7-4).

### Pattern 7: engine answers

- **Three verdicts in SHACL** (A7-5): `check` returns `Verdict { Conforms,
  Violates, Unknown }`; `conforms()` returns `Option<bool>` and caches only
  `Some`; logical and qualified constraints use three-valued logic and emit
  nothing on unknown; a compiled shape is `incomplete` when a constraint was
  dropped (bad regex, failed query preparation, ill-formed path), and
  `deactivated` stays separate. Each unknown counts as one failure (A7-8's
  bad regex becomes a reported failure).
- **Dataset focus** (A7-2): per shape, a shape whose paths are all predicates
  and whose constraints check only values keeps the endpoint filter; bounded
  paths and nested shapes walk backwards with `incoming` from the dataset's
  endpoints to the path depth, with a node cap; a shape that uses
  `sh:sparql`, a closure path, or `sh:class` while the dataset adds
  `rdfs:subClassOf`, or a dataset that adds shapes, or a walk past its cap,
  validates without the filter. A result on a shared focus node is placed at
  the dataset endpoint that reached it, with related information at the
  focus.
- **Triple terms** (A6-1): `Graph::triple_term` finds a triple term's id by
  content (blank nodes through `term_base`); the dataset's constant lookup
  and `VALUES` joins use it.
- **Repeat marking** (A6-5): one `clear_small` replaces the set past 256
  entries, used by both branches of `Graph::mark_repeats` and by
  `analysis::once_each`.

## Testing Decisions

- Every fix starts with a test that fails on `e45b2821`. A slice that
  cannot write one reports the finding as not reproduced and does not fix
  it. Each record names its first test, from grounding:
  - SHACL: `src/shacl/validate/tests.rs` (beside
    `core_results_stop_at_the_budget_too`, `cancelling_stops_inside_one_focus_node`,
    `malformed_and_forbidden_queries_are_failures`), `src/shacl/model.rs`
    tests, `src/features/shacl_validate.rs` tests (beside
    `the_per_file_limit_keeps_errors_over_warnings`,
    `a_dataset_shows_only_the_results_its_data_changes`).
  - Query: `src/query/tests.rs` (beside `a_query_that_keeps_too_many_rows_stops`,
    `a_minus_cut_short_by_the_time_limit_is_an_error_in_every_form`, the
    triple-term tests); `src/rdf/graph.rs` tests.
  - JSON-LD: `src/jsonld/context/tests.rs` (beside
    `a_context_including_itself_overflows`, run on a 256 KiB thread),
    `src/jsonld/rename.rs` tests, `src/jsonld/source.rs` tests.
  - Editor features: `src/features/quickfix.rs`,
    `src/sparql/features/actions.rs`, `src/features/navigation.rs`,
    `src/features/hover.rs`, `src/features/refactor.rs`,
    `src/features/completion.rs`, `src/features/completion/jsonld.rs`,
    `src/features/inlay.rs` tests; `test/prefix-rename.test.mjs` over the
    protocol.
  - Server: `src/server/tests.rs` (`threaded()`), `src/server/review_tests.rs`
    (drives the pass directly), `src/workspace/tests.rs`.
  - Readers: `src/syntax/parser/tests.rs`, `src/analysis.rs` tests (through
    analysis, which gives line-based files their base), `src/rdfxml/xml.rs`
    and `src/rdfxml/grammar/tests.rs` (`oxrdfxml_reads_what_this_parser_reports`).
  - CLI: `test/cli.test.mjs` (exit codes; `chmod 000` folder with the
    existing root and Windows skip); a `src/batch.rs` unit test for A9-1
    (APFS refuses non-UTF-8 names, so the CLI case is Linux only).
  - VS Code for the Web: `editors/vscode/test/web-layers.test.mjs` (the
    test that pins today's wrong mapping is rewritten).
  - Browser Editor: `web/test/editor-workspace.test.mjs`,
    `web/test/editor.test.mjs` (in-place save), `web/test/editor-diff.test.mjs`,
    `web/test/editor-search.test.mjs`, with the OPFS stand-in for the folder
    picker; prior art for version checks in `web/test/editor-stale.test.mjs`.
- A good test drives the public seam (a request, a CLI run, a validation
  call) and asserts the outcome the user sees; no test reads a private field.
  Counters behind `cfg(test)` are allowed only for the "no extra work" claims
  of phase 2.
- Guards against false positives stay green: the W3C RDF/XML suite, the
  oxrdfxml corpus comparison, the OWL/XML oracle and robot tests, the chaos
  tests, the SHACL cost tests beside the dataset tests.
- Timing tests are named `timing_` and run one at a time.

## Out of Scope

- The phase 2 performance items (A4-2, A1-9, A3-13, A10-11, A2-12, A2-14,
  A2-15, A8-14): [audit-performance.md](audit-performance.md). A6-5 is fixed
  here and measured there.
- SHOULD FIX items not named above, including A3-10's siblings A5-8 and
  A3-8, A6-13/14, A7-7, A7-13, A7-15/16/18, A8-1, A8-4, A8-6, A8-8, A8-13,
  A9-5, A9-10, A9-12, A10-8, A10-13, A10-15, A10-16. They stay in the triage
  files.
- Versioned `documentChanges` for every multi-file edit from the Rust
  server (grounding found unversioned `changes` for non-RDF/XML renames;
  M, a follow-up).
- Exit 2 for a bad `turtle-lsp.json` or for skipped SHACL: both change
  documented behaviour; the maintainer decides.
- A graph build that can stop part way (A6-4's large half), and full support
  for non-UTF-8 paths.
- One shared XML encoder for `rdfxml` and `owx` (both are correct today).

## Further Notes

- The browser and VS Code for the Web rules cannot share a function with
  the Rust rule; the rule is the same, the owner differs per runtime.
- Lock files and the waves are in the ticket README.
- The CHANGELOG entry and the ARCHITECTURE rows for the two new files
  (`syntax::strings`, `shacl::validate::meter`) belong to the close-out ticket.

## Principles

- **fix-root-causes:** each pattern is fixed at its seam, and every instance
  grounding found moves to it (the SPARQL twin of A3-3, the SPARQL prefix
  sites, the unknown-term fix, `sh:closed`, `sh:uniqueLang`, the SHACL-SPARQL
  tuple cap, `once_each`).
- **subtract-before-you-add:** the scope seam deletes `prefixes_at`, the copied
  prefix-term filters, `scope_at` and the hand cursors; the encoder seams
  absorb `string_value`, `Lit`'s offset code, `json_escape` and two quoting
  helpers; the SHACL meter replaces the `emit`/`each` closures and three cap
  checks; one RDF/XML helper replaces two copied conflict loops.
- **migrate-callers-then-delete-legacy-apis:** every caller of a replaced
  helper moves in the same ticket, and the old helper is deleted, not kept
  beside the seam.
- **model-the-domain, type-system-discipline:** `Verdict` and `conforms() ->
  Option<bool>` make "unknown" a case the compiler makes each logical
  constraint handle; `Binding` names where a prefix comes from; `Quote` names
  the delimiter; `Values` is opaque so a value loop can only be `Run::each`;
  the constraint table test has no wildcard.
- **boundary-discipline:** the CLI decides "incomplete" in one place; the
  client's diagnostic is checked at the code-action boundary before any edit
  is built; non-UTF-8 arguments are refused at `main`.
- **encode-lessons-in-structure:** the exhaustive constraint table test makes
  "every constraint loop is bounded" a compile-time duty; the encoders and the
  scope seam make the safe way the only helper there is.
- **foundational-thinking:** the seam tickets (scope, encoders, SHACL meter)
  go first and block the fixes that use them.
- **separate-before-serializing-shared-state:** each ticket owns its files
  or separate hunks of a lock file (README); in the browser, one owner holds
  ownership and persistence, and one writer holds the disk handle.
- **make-operations-idempotent:** a browser save or handover that fails
  leaves the tab owning its edits, and a rerun converges; an interrupted
  workspace pass resumes without redoing or losing what it swept.
- **outcome-oriented-execution:** two phases with a full validation at each
  end; correctness first, performance second.
