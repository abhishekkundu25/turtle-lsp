# Audit fix 12: imports, and the leftovers

Status: tickets 01-19 and the close-out (21) done on
`fix/audit-12-imports-and-leftovers`; the 29 findings and the duplicate
`A1/A5/A5-5` are closed. Ticket 20 (the in-round cancel) and the carried
ticket 04/19 (`worker::Latest`) are not built and move to a later PR:
turbowl#22 is not released, and 04/19 closes no finding. The departures,
what ticket 17 found, the follow-ups, the checks and the benchmark
against `main` are in the tickets README:
[../tickets/audit-fix-12-imports-and-leftovers/](../tickets/audit-fix-12-imports-and-leftovers/README.md).
PR 12 of 12 for the audit of 15 December 2026 (issue #228):
[ROOT-CAUSE-PLAN.md](../audits/2026-12-15/ROOT-CAUSE-PLAN.md) foundation
F11 (old PR 25), the 12 singletons of its section 3A and the hygiene and
test-infrastructure items of its section 3C (old PR 27); rows in
[all-bugs.tsv](../audits/2026-12-15/all-bugs.tsv). Built in PR wave D
beside 10 (`shacl`) and 11 (`parsers`), after PRs 01 to 09; it merges
last. Every finding was read again in the planning tree (`main` 8d0766c5,
with #216, #219, #220, #221 and #227 merged): the 29 are still open
there. Many statements of the plan's hygiene list do not match the code;
they are listed under "Corrections to the plan", and the tickets take
only what is true.

## Problem Statement

This PR has three parts.

**Imports (17 bugs: 15 medium, 2 low).** A user writes `owl:imports`, or
a JSON-LD `@context` URL, and expects the imported terms to be known. The
audit found that the import path loses what the rest of the server knows:

1. **The HTTP answer is not read as HTTP.** An HTTP 300 is cached as a
   loaded ontology (b2-T7-7). Only the first `Link` field is read
   (b2-T7-4) and a comma in a link target breaks it (b2-T7-5).
   `HTTP://…` is "not a web address" (b2-T7-8).
2. **A cached copy forgets where it came from and what it is.** A
   redirected JSON-LD import resolves against the wrong URL, fresh and
   from the cache (S9-4); the cached copy, when opened, names its terms
   by a `file:` IRI (b2-T7-12); a cached context stands in for an
   ontology at the same URL (b2-T7-10).
3. **An import is parsed without its surroundings.** No context loader:
   a JSON-LD import with a remote or local context is "loaded" with no
   terms (B1-S9-3). No project prefixes: a workspace ontology that uses
   `prefixes.ttl` is refused (b2-T7-9). The XML catalog has its own tag
   reader that knows no namespace prefix and no `xml:base` (b2-T7-1,
   B1-S9-4).
4. **The worker and its answer lose information.** Two quick retries
   keep one (b2-T7-2); removing the last import leaves downloads running
   (b2-T7-6); an import mapped from a URN to a URL has no Fetch fix
   (b2-T7-3); a failure of an import's own import is shown nowhere
   (b2-T7-13); a second spelling's diagnostic names the first
   (B1-S9-9); and the statuses are matched by a quadratic scan (A5-13).

**Twelve local bugs (6 medium, 6 low)** that no shared seam explains:
`~ []` as a reifier is a syntax error (S1-4); `"x"@base` is read as a
directive (b1-S1-1); a TriG edit after a failed directive leaves a stale
error (b2-T4-3); 2,001 short paths with `FILTER` between them are "too
large" (S2b-3); `format --check` fails on an empty JSON-LD file (S3-10);
the VS Code results panel sorts large integers wrongly (b2-T8-2) and
colours the rest of a line with an escaped IRI as a comment (b2-T8-17);
a named file that is skipped exits 0 though the help says 2 (S10-5);
hover runs labels and comments as Markdown (S8-8); OWL/XML removes dot
segments from an absolute IRI without a word (S6-N3); one reasoning
contradiction is four or five findings (S10b-4), drawn on the wrong
range in OWL files (S10b-6).

**Test infrastructure and hygiene (no audit row).** The chaos tests do
not ask every LSP request and never go through the server's own decode
and routing (issue #97), and the incremental-parse oracle never edits a
second file. A handful of decisions are written more than once (the
code-action `only` filter, a CLI flag reader, the stdout writer, the code
of a problem), four SPARQL files are outside the layer test, and some
module comments describe an older state.

## Solution

1. **One fetch boundary reads an HTTP answer**: only 2xx is a document,
   every `Link` field counts, a URL's scheme is compared as a scheme. The
   cache's sidecar has one reader and one writer; it records where a copy
   came from and whether it is an import or a context, and both are used
   when the copy is read again or opened.
2. **An import is parsed as its file would be in the workspace**: with a
   context loader, the project's prefixes, and the catalog read by the
   XML scanner every other XML reader uses.
3. **The import worker's answer carries what the user needs**: every
   retry, a stop when nothing is wanted, each spelling's own message, a
   failure below a root on the root, and which unresolved imports a Fetch
   can load.
4. **Each local bug is fixed where it is**, with the smallest change,
   and gets one class-level test where a class exists (the RDF 1.2
   grammar table, the splice property test, the exit-code table of the
   help, the reasoning range assertions).
5. **The test nets are widened** to every request and to cross-file
   edits, and what they find is fixed.
6. **The hygiene that is true in the code is done**, in two tickets: one
   in files this wave's other PRs do not touch, and one that waits for
   their merge so that `src/lib.rs` and the shared files are edited once.

## User Stories

1. As a user with `owl:imports <http://…>`, I want a server answer that is not a success never cached as my ontology, so that the import is tried again.
2. As a JSON-LD user, I want a context named in a second `Link` header, or with a comma in its URL, found.
3. As a user, I want `HTTP://example.org/o` fetched like `http://example.org/o`.
4. As a user whose import is redirected, I want its relative IRIs resolved against the final URL, the first time and from the cache, in JSON-LD as in Turtle.
5. As a user who opens a cached import from "go to definition", I want its terms to keep their web IRIs and their references.
6. As a user whose context URL also serves an ontology, I want the import to get the ontology, and the context to stay available offline.
7. As a user who updates turtle-lsp, I want my existing cache to keep working, or to be fetched again, never to give wrong content in silence.
8. As a JSON-LD user, I want an imported JSON-LD ontology read with its remote or local context, or reported as incomplete, never "loaded" with no terms.
9. As a user with a project `prefixes.ttl`, I want a workspace ontology that uses those prefixes importable.
10. As a Protégé user, I want a catalog with a namespace prefix on its entries, or with `xml:base`, to map my imports.
11. As a user who clicks Fetch on two failed imports quickly, I want both retried.
12. As a user who deletes the last import, I want the queued downloads to stop.
13. As a user whose catalog maps a URN to a web address, I want the Fetch quick fix, and a message that names the mapping.
14. As a CLI user, I want `check` to tell me when an import of my import failed, on my import line.
15. As a user who writes an import as `<x>` and `<x/>`, I want each diagnostic to name the spelling it is on.
16. As a user with thousands of local ontologies, I want import resolution to grow with their number, not its square.
17. As an RDF 1.2 author, I want `~ []` accepted and formatted.
18. As an author, I want `"x"@base`, `"x"@prefix` and `"x"@version` read as language tags in all four Turtle-family syntaxes, also while I type.
19. As a TriG author, I want the diagnostics after an edit to be those of a fresh parse, also after a broken directive inside a block.
20. As a SPARQL author, I want thousands of short paths separated by `FILTER` or `BIND` checked.
21. As a CLI user, I want `format --check` to pass on an empty JSON-LD file.
22. As a VS Code user, I want large integers and long decimals sorted exactly, in the panel and in the CSV.
23. As a VS Code user, I want an IRI with `a` coloured as one IRI.
24. As a CI author, I want a file I name and that is skipped to make the run exit 2, as the help says.
25. As a user, I want a comment with `*`, `#` or a link shown as its text in hover and completion.
26. As an OWL/XML user who also uses OWL API tools, I want a warning when an absolute IRI is read with its dot segments removed.
27. As a user of reasoning, I want one finding per contradiction and per term, and never "x and x are the same".
28. As a user of reasoning in OWL files, I want the finding drawn on the term.
29. As a maintainer, I want the chaos tests to ask every request the server knows, through the server.
30. As a maintainer, I want the incremental oracle to cover a change in another file.
31. As a maintainer, I want the four SPARQL source files under the layer test, and no needless `pub` item.
32. As a maintainer, I want `--help` not to panic when its reader closes the pipe.
33. As a maintainer, I want the part of PR 04 that waits for TurbOWL to have a place if it moves.

## Implementation Decisions

Numbers are ticket numbers. Line ranges are in the ticket files.

### Part 1: imports (tickets 01 to 07)

1. **Fetch answers (01).** `fetch::get_from` refuses a final status
   outside 2xx and joins all `Link` fields; the link parser splits
   outside `<…>` and quotes.
2. **Web scheme and mapped Fetch (02).** One case-insensitive `is_web`
   in `jsonld::loader` replaces five literal comparisons. The worker's
   answer carries the set of imports whose target is a web URL (12-D);
   the diagnostic is marked through the existing quick-fix data, and the
   action is offered from the mark.
3. **Cache sidecar (03).** One reader and writer in `fetch`. A cached
   JSON-LD copy is read with the sidecar's final URL as its base, in the
   import path and when opened as a document. A context's file has its
   own name; an import's sidecar says it is an import (12-A).
4. **Parse inputs (04).** One context loader per pass, built from the
   request, passed to the parse; a failed context makes the status
   truncated (12-B for a context beside a mapped file). The request
   carries the settings prefixes and a Turtle or TriG file gets the
   nearest prefix file's, through one overlay function that replaces two
   copies. The memo is keyed by path and base, valid for the same prefix
   map and network flag, and pruned at the end of a pass.
5. **Catalog (05).** `parse_catalog` walks `rdfxml::xml::Scanner`
   events with its own base stack; the hand tag reader is deleted. The
   scanner is not changed.
6. **Jobs (06).** A list of retries; a shared latest generation that
   stops the worker between imports.
7. **Resolve tail (07).** A map from the normalised IRI to its status
   index; a message per spelling; a root import with a failed descendant
   becomes truncated with a message that names it (12-C).

### Part 2: the twelve (tickets 08 to 16)

8. **Lexer context (08).** After a string token, `@base`, `@prefix` and
   `@version` are language tags; the incremental re-lexer is seeded with
   the previous token kind and resyncs on kind as well as offset. A TriG
   block whose first statement does not follow `{` falls back to a full
   parse.
9. **Reifier (09).** One arm in the parser and one in the formatter's
   grammar; a grammar-table test over both.
10. **Path runs (10).** A run also ends at `FILTER` or `BIND`.
11. **Reasoning findings (11).** Deduplicated by code and the sorted set
   of all terms; drawn on the subject's reference inside the statement.
12. **Hover (12).** One escape function for label and comment text.
13. **VS Code (13).** Exact comparison of integers and decimals; the
   two IRI patterns take Unicode escapes.
14. **Empty JSON-LD (14).** An empty document formats to itself.
15. **Dot segments (15).** A warning when an absolute IRI's resolved
   form differs (decision D7(b)).
16. **Skipped named file (16).** Exit 2 (decision D3(c)).

### Part 3: tests and hygiene (tickets 17 to 20)

17. **Coverage (17).** A chaos test through `server::Embedded` over
   every method of the request match, with a table that a unit test
   keeps equal to the match; the oracle's companion file can be edited
   and is referred to.
18. **Early hygiene (18).** The `only` filter in the quick-fix source;
   `codes` on the shared flag reader; the query file through the one
   reader; four stale module comments.
19. **Late hygiene (19).** After PRs 10 and 11: `src/lib.rs` narrowing
   and four layer rows; the two SHACL parser set-ups; `Problem::code`;
   one stdout writer; three module comments.
20. **Placeholder (20).** PR 04's ticket 22, if it moves.

## Seams under test

The maintainer confirms these when approving the plan.

1. **The CLI**: `check`, `format`, `query` (exit codes, text and JSON
   output, `--network`), with a local HTTP listener where a test
   fetches.
2. **LSP requests** through `test/lsp-client.mjs` (private cache
   directory, private hosts allowed): published diagnostics, `hover`,
   `definition`, `references`, `codeAction`,
   `workspace/executeCommand turtle.fetchImport`, `documentSymbol`; and
   every method of the server through `server::Embedded` in the chaos
   test.
3. **Crate-public functions** whose contract is the behaviour:
   `fetch::get`, `jsonld::loader::{alternate_jsonld, is_web}`,
   `imports::parse_catalog`, the import pass (`imports::worker::resolve`,
   as the existing worker tests call it) and `imports::fetch_actions`,
   `syntax::lexer::tokenize`, `syntax::parse`, the splice through its
   test helpers and `oracle::check`, `features::format::format`,
   `sparql::Document::diagnostics`, `features::hover::describe_iri`,
   `features::quickfix::code_actions`, `owx::parse`.
4. **The VS Code extension's Node tests**
   (`editors/vscode/test/query-results.test.mjs`, `grammar.test.mjs`).
5. **The `boundaries` test and the public-interface doctest** of
   `src/lib.rs`.

One test reads a private size (the import memo's length, ticket 04): the
defect is memory held for a thread's life, which no public call shows.

## Testing Decisions

- Each ticket with findings starts with a test made from the audit repro
  that fails on the base commit; the implementer shows it red. Scaling
  findings use `t(2N) <= 2.2 * t(N)` (best of three, `t(N)` at least
  20 ms, named `timing_…`). Tickets 17 to 20 have no finding: 17 is the
  test itself (shown to catch a seeded fault), 18 and 19 are clean-ups
  with one red test each where behaviour changes, 20 is a placeholder.
- No test reaches the internet. A test that fetches serves from a local
  listener: the Rust tests' `serve` helpers (`src/imports/mod.rs`
  `testing`, `src/fetch.rs` tests, `src/jsonld/loader.rs` tests) with
  the private-host policy set in the request, the Node tests'
  `http.createServer` with servers started through
  `test/lsp-client.mjs` or `runAsync`. A test that must see the `Accept`
  header (b2-T7-10) is a Node test: the Rust helpers route by path only.
- Prior art the new tests sit beside: `src/imports/worker.rs`
  (`a_trig_and_a_jsonld_import_are_read_in_their_own_syntax`,
  `a_fetched_trig_or_jsonld_document_is_cached_and_read_in_its_syntax`,
  `imports_resolve_transitively_through_catalog_and_cache_with_cycles`,
  `fetch_loads_only_the_listed_import_and_names_it_by_its_cache_file`,
  `refetch_tries_a_recently_failed_import_again`, `depth_is_limited`);
  `src/imports/mod.rs`
  (`fetch_actions_are_offered_on_unresolved_web_imports`);
  `src/imports/catalog.rs`
  (`catalog_entries_resolve_relative_to_the_catalog`); `src/fetch.rs`
  (`a_document_is_fetched_with_its_type_and_final_url`);
  `src/jsonld/loader.rs` (`link_headers_name_the_jsonld_alternate`,
  `the_link_alternate_is_fetched_through_the_same_rules`,
  `with_the_network_on_a_context_is_fetched_once_then_cached`);
  `src/syntax/lexer.rs` (`trig_braces_and_graph_keyword`);
  `src/syntax/splice.rs` (`a_literal_edit`,
  `trig_braces_fall_back_and_edits_inside_a_block_splice`,
  `random_edits_on_the_fixtures_equal_a_full_parse`);
  `src/syntax/parser/tests.rs` (`rdf12_syntax`); `tests/format.rs`
  (`rdf12_constructs`); `src/sparql/tests.rs`
  (`many_short_chains_are_no_long_chain`); `src/features/hover.rs`
  (`hover_says_an_own_deprecated_term_is_deprecated`);
  `src/owx/tests.rs`
  (`a_reference_owl_api_joins_to_the_base_otherwise_is_a_warning`);
  `src/ide/edit.rs`
  (`only_filters_the_quick_fixes_and_no_only_offers_all_three_sources`);
  `test/imports.test.mjs`, `test/cli.test.mjs`,
  `test/reasoning.test.mjs`, `test/incremental.test.mjs`,
  `test/trig.test.mjs`, `test/display.test.mjs`,
  `editors/vscode/test/query-results.test.mjs`,
  `editors/vscode/test/grammar.test.mjs`, `tests/chaos.rs`.
- Tests that pin today's wrong behaviour are changed in the ticket that
  fixes it and named there: `text_with_errors_is_left_alone` (a byte
  order mark alone is not an error; ticket 14),
  `iris_resolve_against_the_base_in_scope` (gains a warning; ticket 15).
- A fault the chaos or oracle test of ticket 17 finds is fixed with a
  unit test on the reduced input. No test is ignored and no check is
  exempted.

## Budgets (pass or fail)

- A5-13: `t(2N) <= 2.2 * t(N)` for 20,000 and 40,000 local ontologies.
- The import pass builds one context loader per pass; the scenarios
  `editing` and `check-cli` of `node bench/perf.mjs` do not move outside
  the run-to-run spread (5 alternating runs against the base, quiet
  machine).
- The lexer's extra bit and the new TriG fall back:
  `--only big-trig` (row `big-trig-keystroke`) and `--only editing` do
  not move outside the spread; `--only big-file-peak` stays under 64 bytes per
  input byte.
- The OWL/XML warning stays inside the reader's warning budget and
  linear work (`relative_iris_owl_api_reads_otherwise_warn_in_linear_work`).
- The new chaos test stays inside the existing iteration watchdog and
  the 120 s of a test run.
- After the import tests: no listener, server process, cache directory
  or temp file is left (`test/resources.test.mjs`).

## Decisions this spec depends on

- **D3(c)** (a named file that is skipped: exit 2, or change the help):
  recommended exit 2; ticket 16 states both branches and the effect on
  `query`.
- **D7(b)** (warn when OWL/XML removes dot segments from an absolute
  IRI): recommended warn; ticket 15 states the other branch (closed as
  by design).
- **D8(b)** (replace the formatter's own Turtle grammar): deferred, as
  recommended; nothing here builds it, and ticket 09's grammar table is
  the guard meanwhile.
- **D3(a)** is PR 10's; **D8(a)** is PR 11's. Ticket 20 depends on the
  release of turbowl#22 and on PR 04's close-out.
- Local choices 12-A to 12-E, in the tickets README. 12-A (what happens
  to an existing cache) and 12-C (severity of a transitive failure)
  change what users see.

## Corrections to the plan

Imports (F11):

1. "Depends on F5 (`Scanner` exports)": everything the catalog needs is
   `pub(crate)` already, and `imports` may name `rdfxml`. The scanner
   does not apply `xml:base`; the catalog keeps its own stack
   (decision 5).
2. "Replace `Catalog::scan` with `scan_roots_matching` and cache by
   mtime": the function exists, but an mtime cache does not remove the
   directory walk, which is the cost. Left as a follow-up (a lazy scan).
3. "Validate fetched contexts with `json::valid`": slower than the
   streaming check in place. Not done.
4. "Key `Memo::files` by `(PathBuf, base)`" and "eviction" are two
   fixes; rekeying alone makes the growth worse. Both are in decision 4.
5. "Gate `Imports::sync` on an `imports_changed` bit": no such bit
   exists; the gate needs a counter in `knowledge`. Follow-up.
6. Five literal scheme checks, not three (decision 2).
7. b2-T7-13 needs no edit in `src/batch.rs`: the root's status carries
   the failure (decision 7).
8. b2-T7-10: a marker alone is not enough; each writer deletes the
   other's file, so the files need different names (decision 3).

Singletons:

9. S6-N3: the row's fix sits behind an early return that the audit's own
   input takes; the test comes first in `joins` (decision 15).
10. S3-10: an existing test pins the bug under another name
   (decision 14).
11. b1-S1-1: the incremental re-lexer must learn the context too, or
   splice and full parse disagree (decision 8).
12. S2b-3: only `FILTER` and `BIND` need the change (decision 10).
   S1-4 is size S, not M.

Hygiene (section 3C):

13. The `same_*` functions cannot move to `src/oracle.rs`: product code
   calls `same_analysis` (`src/workspace/document.rs` ~:269, under
   `CHECK_INCREMENTAL`), and nothing in the product may name `oracle`.
14. `Analysis::with_loader` has a consumer (`tests/jsonld_lints.rs`);
   `cli::output` is already crate-private; `imports::{Target, Format}`
   cannot be named from outside; none of the "missing" doctest types is
   named by a consumer, which is the doctest's own rule.
15. There is no rule against `std::fs::read_to_string` outside
   `workspace::disk`, and three such reads are right (a catalog, two
   cache sidecars). Two document reads move to the one reader (one in
   PR 01, one in ticket 18).
16. There is no `cli::to_stdout`, no `batch::Problem::code`, and `CODES`
   is already in `src/cli/output.rs`. The true parts (four copies of the
   closed-pipe handling, two panicking prints, three copies of "the code
   of a problem") are ticket 19.
17. The three progress methods are a general progress API, not a
   query-specific change of shared code. Not changed.

## Principles

- **fix-root-causes:** the import bugs are fixed at the three places the
  import path drops knowledge (the HTTP answer, the cache record, the
  parse inputs), and every site of each is moved (five scheme checks, two
  cache writers, two overlay loops), not only the one the audit named.
- **test-behavior-not-implementation:** tests fetch from a local
  listener, run the CLI or a request, and assert statuses, messages, IRIs
  and exit codes. The one private read (the memo's length) is named and
  justified.
- **subtract-before-you-add:** deleted: the catalog's tag reader (about
  75 lines), five literal scheme checks, one of two overlay loops, the
  `only` filter in `ide`, a second flag cursor, three copies of the
  closed-pipe handling, two copies of "the code of a problem", two
  inline parser set-ups, one doctest line. Six plan items are not built
  because they remove nothing or are false (Corrections).
- **boundary-discipline:** HTTP status, `Link` and scheme are decided
  once, where the answer enters; a named file's fate is decided where the
  command line is read.
- **model-the-domain, foundational-thinking:** the sidecar says what a
  cached file is (import or context) and where it came from; the worker's
  answer says which imports a Fetch can load; a job's retries are a list.
  Tickets 01 and 03 are seams the later import tickets build on.
- **make-operations-idempotent:** a retry, a second Fetch, a re-run of
  `check` over the same cache, and a cache written by the old version all
  converge on the same state; a failed answer is never stored.
- **migrate-callers-then-delete-legacy-apis:** each replaced helper's
  callers move in the same ticket; the two SHACL parser call sites are
  the exception PR 11 leaves and ticket 19 finishes.
- **type-system-discipline:** narrowing `pub` items lets the compiler
  prove no consumer names them; `FixData` gets a variant, not a loose
  JSON field.
- **encode-lessons-in-structure:** the layer rows, the request table the
  server test compares with the match, the grammar table over parser and
  formatter, and the exit-code table of the help turn four past
  oversights into failing tests.
- **build-the-lever:** the chaos sweep and the edited companion are
  tools that find the next bug of their class; the coverage script over
  all twelve READMEs proves the plan's coverage at its end.
- **separate-before-serializing-shared-state:** every file this wave's
  other PRs also edit is listed in the tickets README at the function;
  what cannot be kept apart waits in ticket 19 for their merge.
- **sequence-verifiable-units:** imports are a chain (01, 02, 03, 04;
  06, 07) with each ticket green; the nine singleton tickets are
  independent; 19 is one unit after the merge.
- **laziness-protocol:** one line where one line fully works (S3-10,
  S10-5, S2b-3, b2-T7-4); no enum, registry or lint the fix does not
  need.

## Out of Scope

- The catalog scan's cost, the `Imports::sync` gate, the import worker on
  `worker::Latest` (follow-ups).
- Cutting a request that is already on the wire.
- Import quick fixes in linear time (`b2-T7-14`): PR 08.
- Reader faults of JSON-LD, RDF/XML and OWL: PR 11. SHACL: PR 10.
- Replacing `features::format::Cst` (decision D8(b)).
- A registry for diagnostic codes; server state groups for `dirty` and
  `spelling`.
- Reading an absolute OWL/XML IRI as written.

## Further Notes

- This PR merges last of the twelve. Its close-out runs the coverage
  script over all twelve READMEs.
- Ticket 17 will find bugs; its README section lists each with its
  reduced input and fix.
- Lock files and ticket waves are in the tickets README.

## Audit bugs closed (29 distinct: 0 critical, 0 high, 21 medium, 8 low; 1 merged duplicate)

- **Old PR 25, imports (17):** `B1/S9/B1-S9-3`, `A1/S9/S9-4` (+dup
  `A1/A5/A5-5`), `B2/T7/b2-T7-9`, `B2/T7/b2-T7-10`, `B2/T7/b2-T7-12`,
  `B2/T7/b2-T7-4`, `B2/T7/b2-T7-5`, `B2/T7/b2-T7-7`, `B2/T7/b2-T7-8`,
  `B2/T7/b2-T7-1`, `B2/T7/b2-T7-2`, `B2/T7/b2-T7-6`, `B2/T7/b2-T7-3`,
  `B2/T7/b2-T7-13`, `A1/A5/A5-13` (medium); `B1/S9/B1-S9-4`,
  `B1/S9/B1-S9-9` (low).
- **Old PR 27, singletons (12):** `A1/S1/S1-4`, `B1/S1/b1-S1-1`,
  `B2/T4/b2-T4-3`, `B1/S2/S2b-3`, `A1/S3/S3-10`, `B2/T8/b2-T8-2`
  (medium); `A1/S10/S10-5`, `A1/S8/S8-8`, `B1/S6/S6-N3`,
  `B1/S10/S10b-4`, `B1/S10/S10b-6`, `B2/T8/b2-T8-17` (low).
