# Audit fix 07: prefix scopes and the knowledge index

Status: tickets 01-16 and the close-out (17) done on
`fix/audit-07-prefixes-and-index`; 32 of the 33 findings are closed.
`B1/S5/S5b-5` (decision D7c, part of ticket 06) moved to PR 06: it needs
PR 06's completion seam, and its code and tests are written. The
departures from this plan, the follow-ups, the checks and the benchmark
against `main` are in the tickets README:
[../tickets/audit-fix-07-prefixes-and-index/](../tickets/audit-fix-07-prefixes-and-index/README.md).
PR 07 of 12 for the audit of 15 December 2026 (issue #228):
[ROOT-CAUSE-PLAN.md](../audits/2026-12-15/ROOT-CAUSE-PLAN.md) foundations F7
(old PR 15) and F8 (old PR 19); rows in
[all-bugs.tsv](../audits/2026-12-15/all-bugs.tsv). Built in PR wave C beside
06 (`completion`), 08 (`safe-fixes`) and 09 (`safe-rename`). The sites were
checked in the planning tree (`main` 8d0766c5, with #216 and #227
merged). 32 source files differ from the audit's baseline `60018c14`; of
this PR's files those are `src/knowledge/read.rs`,
`src/extensions/{graph,query}.rs`, `src/features/{refactor,hierarchy,shacl_lint}.rs`,
`src/features/completion/ofn.rs`, `src/sparql/features/{actions,rename,display}.rs`
and `src/sparql/structure.rs`. The findings in them were read again
(A5-8, T2-15, b2-T4-5, A3-10, A3-13, S10-6, b2-T6-15, b2-T3-11, b2-T3-9,
B6, S7-15, A3-4, S5b-5, A1-11, b2-T1-7, S2b-6): all are open, and their
lines here are the tree's. The other files are byte for byte the
baseline's, so the audit's sites hold; the functions named were located
in the tree. Three statements of the plan do not match the code and are
corrected below (decisions 1, 3 and 5).

## Problem Statement

Two kinds of questions are answered again and again, each time by a scan:
"how is this IRI written with the prefixes here?" and "what kind of term is
this, and what is known about it?". The audit found 33 defects in the
answers (2 high, 18 medium, 13 low; one more row is a duplicate).

1. **Prefix lookups scan.** `Shortener::split` tries every prefix for every
   IRI (T2-14). SPARQL diagnostics, code actions and the term rename build
   the scope again from every earlier `PREFIX` line for each reference
   (S2-1, A1-11, b2-T1-7). `declaration_keyword` scans the tokens from the
   start for each fix (S1-5). Organise prefixes searches the declaration
   list from the start for each prefix (b2-T3-11). OWL Functional
   completion scans a namespace's terms once per OBO-style prefix (A3-10).
   With a few thousand prefixes or uses these take seconds on the main
   loop.
2. **Prefix answers are wrong at the edges.** Two different IRIs are shown
   as the same name when a local prefix shadows a vocabulary's (A1-07). A
   comment inside `@base` hides Organise prefixes (b2-T3-9). The imports
   fold and the `prefixes` symbol cover the statements between two
   declarations (S8-6). The `undeclared-prefix` message says `@prefix` in a
   file written with `PREFIX` (S8-10). OWL completion misses local names
   that hold a colon (A3-13) and never offers the project's prefixes in a
   `.ofn` file (S5b-5).
3. **A term's kind is guessed from the end of its type's IRI.** An instance
   of `ex:BusinessClass` is a class and an instance of `ex:RentalProperty`
   a property in the outline, the workspace symbols, the type hierarchy,
   completion and the graph view (B6, S10-6). A declared data property is
   offered as an object property (A3-4, high). The SHACL lint accepts every
   vocabulary class as a datatype (S7-15).
4. **Ordered lists are searched to test membership.** Go to Implementation
   (A5-8), predicate completion (T2-15), a one-token semantic range
   (b2-T4-5), a CONSTRUCT result (A1-15) and a `turtle/query` over many
   files (b2-T6-15) take quadratic time.
5. **What is shown does not follow what was read.** A Turtle outline
   repeats the whole type list on every statement: 11 MB of JSON for a
   24 KB file (A4-20, high). JSON-LD outline nodes land under the wrong
   graph (S3-02); an N-Quads subject is listed twice (A4-16). A JSON-LD
   inlay hint sits inside the string (S8-9) and hints fall outside the
   range asked (A4-14). A triple with an undeclared prefix gives its label
   to an unrelated IRI (A1-16). Terms inside `<< >>` and the datatype of a
   JSON-LD value object get the wrong colour (b2-T4-9, b1-S1-2).
   `undescribed-term` is reported on graph names (S2b-6); the label lints
   count `sh:name` only in other files (S8-7); the SKOS overlap check skips
   blank-node concepts (A4-17).

## Solution

1. **Shortening is an index lookup.** `syntax::names::Shortener` is indexed
   by namespace and keeps today's choice (`shorten_order`). A `Scope`
   keeps its shortener, and a pass over a document or a query advances one
   scope (`Sweep`) instead of building one per reference.
2. **One place finds runs of directives**, and the callers that each found
   them their own way (the fold, the symbol, Organise prefixes) ask it.
3. **One function says what a type IRI makes its subject**, from the exact
   tables the knowledge index already has; the four suffix tests are
   deleted. The vocabulary data records datatypes.
4. **An ordered list that is tested for membership has a set beside it.**
5. **Display code reads the final parse**: the outline caches kind and a
   bounded detail per subject, and graph ranges, hint positions and roles
   are taken after the reader has finished.

## User Stories

1. As a user with 2,000 prefixes and 40,000 described terms, I want local-name completion to answer as fast as with 20 prefixes.
2. As a SPARQL author of an update with a prologue before each of 500 operations, I want diagnostics in linear time, so that typing stays responsive.
3. As a SPARQL author, I want the code-action menu on a query with many prefixes and IRIs in linear time.
4. As a user renaming a term used 20,000 times under many prefixes, in Turtle and in SPARQL files, I want the edit in linear time.
5. As a CLI user, I want `check --fix` and `--format json` on a file with 20,000 uses of an undeclared prefix, whose last declaration is `@prefix`, in linear time.
6. As a user with 3,000 prefix declarations, I want Organise prefixes offered without a pause.
7. As an OBO author with 300 `_`-style prefixes, I want OWL Functional completion to read the terms once.
8. As a query user, I want two IRIs that differ to be shown differently in results and hover, also when my `schema:` is not the vocabulary's `schema:`.
9. As a user, I want the shown name of an IRI to read back as that IRI with my prefixes.
10. As a Turtle author who writes `@base # why\n <http://example.org/> .`, I want Organise prefixes offered.
11. As a Turtle author with prefix declarations in two places, I want each run folded alone and no statement hidden by the imports fold.
12. As a Turtle author, I want the `prefixes` outline symbol to cover declarations only.
13. As a Turtle author who writes `PREFIX`, I want the `undeclared-prefix` message to suggest a `PREFIX` line.
14. As an OWL author, I want completion to offer `ex:Part:1` under `Prefix(ex:=<http://example.org/>)`.
15. As an OWL Functional author in a project with a `prefixes.ttl`, I want the project's prefixes offered, with the `Prefix(…)` line added on accept. (Decision D7c.)
16. As an ontology author, I want an instance of `ex:BusinessClass` shown as an individual, and an instance of `ex:RentalProperty` too, in the outline, workspace symbols, type hierarchy, completion and the graph.
17. As an ontology author, I want `ex:Puppy rdfs:subClassOf ex:Dog` to give `ex:Puppy` its class icon.
18. As an OWL author, I want a functional data property offered where a data property belongs and not where an object property belongs.
19. As a SHACL author, I want `sh:datatype foaf:Person` flagged, and `sh:datatype geo:wktLiteral` accepted.
20. As a user, I want Go to Implementation on a class with 50,000 instances in linear time.
21. As a user, I want predicate completion on a subject with 5,000 direct types in linear time, with the class limit applied to direct types too.
22. As a user, I want semantic tokens for one token of such a subject in linear time.
23. As a query user, I want a CONSTRUCT result with 20,000 predicates on one subject rendered in linear time.
24. As a query user who selects 5,000 files for `turtle/query`, I want the request accepted in linear time, so that cancel can run.
25. As a Turtle author of a subject with 200 types and 500 statements, I want the outline to stay small and to arrive at once. (Decision D7d.)
26. As a JSON-LD author, I want outline nodes under the graph they are written in.
27. As an N-Quads author, I want one outline entry per subject, whatever its spelling.
28. As a JSON-LD author, I want the label hint after the closing quote.
29. As a user, I want inlay hints only inside the range the editor asked for.
30. As a Turtle author with a typo in a prefix, I want no label, type or superclass recorded for the IRI that the raw spelling happens to be.
31. As an RDF 1.2 author, I want the predicate, datatype and class inside `<< … >>` coloured as predicate, datatype and class, without the quoted triple counting as a statement.
32. As a JSON-LD author, I want the `@type` of a value object coloured as a datatype.
33. As a SPARQL author, I want no `undescribed-term` on a graph name, a SERVICE endpoint or a LOAD source.
34. As a vocabulary author, I want `missing-label` and `missing-definition` to give the same answer wherever the `sh:name` or `dcterms:description` is written.
35. As a SKOS author, I want the label overlap check to cover blank-node concepts.
36. As a maintainer, I want one test that asks every feature for the kind of the same terms and fails when two of them disagree.
37. As a maintainer, I want a randomized test that the indexed shortener writes what the linear one wrote.

## Implementation Decisions

### 1. Indexed shortening (tickets 01, 02, 04)

- **`Shortener` (`src/syntax/names.rs` ~:112-138).** `new` builds a map
  from namespace to the name `shorten_order` (~:105) prefers for it.
  `split` looks the IRI up at its candidate cut points, from the longest:
  after the last `#`, `/` or `:` and at the ends of the few namespaces that
  do not end there (OBO `…/GO_`), kept in a short list sorted by length.
  The first cut whose rest is a `PN_LOCAL` wins, as `writes` (~:99)
  decides today. `shorten` (~:88), the unsorted form for one IRI, stays.
- **`Scope` (`src/features/prefixes.rs` ~:17-104).** `Scope::write` (~:98)
  uses an owned reverse index (namespace to preferred name), built on
  first use by the same function `Shortener::new` uses and cleared when a
  declaration is added, so a pass with many uses after the declarations
  builds it once. (`Shortener<'a>` borrows the map, so it is not what the
  `Scope` stores.)
  This also makes the Turtle term rename linear
  (`features/navigation.rs` ~:958 calls `Sweep::at(..).write(..)`) with no
  edit in that file.
- **`Sweep` for queries.** `Sweep` (~:106-145) gets a constructor for a
  `SparqlAnalysis` that applies `PREFIX` lines as the offsets pass them
  (what `Scope::in_query` ~:69-82 does from the start each time). The three
  per-reference callers move to it: SPARQL diagnostics
  (`src/sparql/features/diagnostics.rs` ~:95-115, which then groups the
  uses by run in the same pass), `shortenable`
  (`src/sparql/features/actions.rs` ~:296-316; the lazy "Shorten all"
  test at ~:196-210 stops at the first match) and `sparql_term_edits`
  (`src/sparql/features/rename.rs` ~:299-322). The plan names a new
  `QuerySweep` type; one type with two constructors is enough.
- **`declaration_keyword` (~:390-397)** finds the declaration's first
  token with a binary search (tokens are in text order). The plan also
  moves `quickfix::Fixer::flagged` here; that closes no audit row and
  touches a file PR 08 owns, so it stays a follow-up.

### 2. Directive runs (ticket 03)

- `features::prefixes` gets one iterator over the runs of directives of a
  Turtle-family document: a run ends at the first statement; a comment
  inside or between directives, also between `@base` or `VERSION` and its
  value, does not end it. It advances one cursor over
  `a.parsed.prefixes` with the tokens.
- Callers: `refactor::leading_block` (`src/features/refactor.rs`
  ~:573-616) takes the first run (no `decls.iter().find` per prefix, no
  stop at a comment); `symbols::folding_ranges`
  (`src/features/symbols.rs` ~:336-352) folds each run; the `prefixes`
  symbol of `document_symbols` (~:36-49) covers the first run and counts
  all declarations.

### 3. The shown name (ticket 05)

- The plan lists five copies of the vocabulary fallback. There is one:
  `hover::short` (`src/features/hover.rs` ~:258-269), which query render,
  SPARQL hover, the hierarchy and the graph all call. The fix is there:
  the vocabulary's prefix is used only when `prefixes` does not bind that
  name to another namespace; else `<iri>`.

### 4. OWL completion terms (ticket 06)

- The knowledge index keeps each namespace's terms in hash containers
  that change on every keystroke (`src/knowledge.rs` ~:169-175, ~:243).
  They are not reshaped (the plan's sorted-IRI index would touch every
  index update); the two faults are in how the index is asked.
- **A3-13.** The index is keyed by the namespace `vocab::split_namespace`
  (`src/vocab.rs` ~:161-183) cuts, so `…/Part:1` sits under `…/Part:`.
  `Knowledge::terms_in` (`src/knowledge/read.rs` ~:435-449) answers a
  namespace ending in `#`, `/` or `:` with one exact lookup; it also
  reads the namespaces that extend it with a colon-ended tail.
- **A3-10.** A new `Knowledge::terms_by_namespace` answers several
  namespaces in one pass over each parent's terms.
  `completion/ofn.rs::terms` (~:139-146) asks once for all its prefixes;
  the body of `completion::namespace_terms_where`
  (`src/features/completion.rs` ~:366-450) is extracted into a function
  that takes the terms, and the existing function calls it with
  `k.terms_in(ns)`.
- **Decision D7(c):** (moved to PR 06 in the close-out: a `.ofn`
  document's `a.external` is empty in the server, so the project's
  prefixes must come through PR 06's completion seam.) Recommended, `completion/ofn.rs::complete` (~:63)
  passes the project's prefixes (`a.external`) to `prefix_candidates`,
  `prefixed_terms` and `local_name_candidates` (~:129-138) as importable,
  as the well-known ones are; accepting an item adds the `Prefix(…)` line.
  If the maintainer says no, S5b-5 closes as documented behaviour (the
  module doc, ~:16-19, says so today) and no code changes.

### 5. Term kind (tickets 07, 08)

- The plan asks for a new `Knowledge::term_kind`. It exists
  (`src/knowledge/read.rs` ~:359, bits `TERM_CLASS`, `TERM_PROPERTY`,
  `TERM_CONCEPT`, set in `src/knowledge/facts.rs` ~:770-790 from the exact
  lists `class_types` and `property_types` and from `rdfs:subClassOf` /
  `rdfs:subPropertyOf`). The graph view already reads it. What is missing
  is the same test on a bare list of types, for callers that hold types
  and no knowledge (the outline reads `a.types`).
- `knowledge` exports one function: the kind bits a type IRI gives its
  subject (class, property, concept, plus shape and ontology for the
  outline's icons), from those lists. The suffix tests are deleted and
  their callers use it and `Knowledge::term_kind`: `symbols::kind_of`
  (`src/features/symbols.rs` ~:17-29), `hierarchy::{is_property, kind_of}`
  (`src/features/hierarchy.rs` ~:49-68), `completion::guess_kind`
  (`src/features/completion.rs` ~:886-899) and `graph::kind_of_types`
  (`src/extensions/graph.rs` ~:894-903). `semantic::meta_type`
  (`src/features/semantic.rs` ~:379-395) is exact already and moves to the
  same function if that is a call replacement with no change of tokens.
- **Object or data property (A3-4).** `completion/ofn.rs::kinds`
  (~:264-290) unions `Entity::typed_by` (`src/ofn/signature.rs` ~:226-240)
  over all types, and `owl:FunctionalProperty` maps to both property
  kinds. A type that names one kind wins; the ambiguous type counts only
  when no other type decides.
- **Datatypes in the vocabulary data (S7-15).** `tools/build-vocab.mjs`
  writes kind `D` for a term typed `rdfs:Datatype`; `src/vocab.rs` reads
  `D` as a class with a `datatype` flag on `Term` (~:24), not as a fourth
  `TermKind` (no match in other files changes); `shacl_lint::is_datatype`
  (`src/features/shacl_lint.rs` ~:343-361) accepts a vocabulary term only
  when the flag is set, and `NOT_DATATYPES` goes if nothing else needs it.

### 6. Ordered sets (tickets 09, 10)

- A `Vec` that keeps order and is tested with `contains` while it grows
  gets an `FxHashSet` beside it, as `collect_objects` in the same file
  already does: `Knowledge::related_by_doc` (`src/knowledge/read.rs`
  ~:294-320) and `Knowledge::collect` (~:520-537);
  `ranking::superclasses` (`src/features/completion/ranking.rs` ~:513-529,
  which also applies `MAX_CLASSES` to the direct types from `types`
  ~:457-464); the predicate list per subject in `render::turtle`
  (`src/query/render.rs` ~:432-445, indexed by subject and predicate); the
  source list in `extensions::query::request`
  (`src/extensions/query.rs` ~:201-215).

### 7. Display reads the final parse (tickets 11 to 15)

- **Outline (A4-20, A4-16, S3-02).** `document_symbols`
  (`src/features/symbols.rs` ~:90-165) computes kind and detail once per
  subject. **Decision D7(d):** recommended, the detail lists the first 3
  types and `, … (+N)` for the rest; another cap changes one constant.
  `quad_symbols` (~:170-240) groups by the parsed IRI or blank-node
  identity and shows the first spelling. `jsonld::to_rdf`
  (`src/jsonld/to_rdf.rs` ~:102-128) sets each `GraphBlock`'s statement
  range after `sort_statements`, not while statements are pushed
  (~:323-343).
- **Inlay (S8-9, A4-14).** `inlay::placed` (`src/features/inlay.rs`
  ~:45-60) puts a JSON-LD hint after the quote that follows the span;
  `inlay_hints` (~:24-34) filters by the placed position.
- **Unresolved triples (A1-16).** `Analysis::with_document`
  (`src/analysis.rs` ~:327-393) leaves a triple the parser marked
  unresolved out of the label, type and superclass indexes, as
  `src/rdf/graph.rs` ~:299-307 leaves it out of the graph.
- **Roles (b2-T4-9, b1-S1-2).** A reference inside a quoted triple keeps
  its grammatical role for display beside the fact that it is quoted
  (`src/syntax/parser.rs` ~:1343-1350, ~:1384-1395, ~:1507-1511;
  `semantic::raw_tokens` `src/features/semantic.rs` ~:106-201 and `facts`
  ~:348-353 read it; a quoted triple is still no assertion). JSON-LD
  tokens use the type `classify_iri` returns for a `@type` use
  (~:236-246).
- **Lints (S2b-6, S8-7, A4-17).** The SPARQL `undescribed-term` lint
  leaves `TermRole::Graph` references out
  (`src/sparql/features/diagnostics.rs` ~:72-90). `Checks::missing`
  (`src/features/curation.rs` ~:305-359) reads this document through the
  same `a.label` / `a.comment_en` as the others.
  `Structure::label_overlap` (`src/features/skos_structure.rs` ~:149-169)
  keys a concept by IRI or by document-local blank node.

## Seams under test

The maintainer confirms these when approving the plan.

1. **LSP requests** through `test/lsp-client.mjs`: `documentSymbol`,
   `workspace/symbol`, `foldingRange`, `completion`, `typeHierarchy`,
   `implementation`, `inlayHint`, `semanticTokens`, `hover`, `codeAction`,
   `rename`, published diagnostics, and the extension requests
   `turtle/graph` and `turtle/query`.
2. **The CLI**: `check` (`--format json`, `--fix`) and `query`.
3. **Crate-public functions** whose contract is the behaviour:
   `syntax::names::{Shortener, shorten}`, `features::prefixes::{Scope,
   Sweep}`, `Knowledge::{terms_in, term_kind, related_by_doc, types}`,
   `features::{symbols, inlay, semantic, hover}` entry functions,
   `query::render::turtle`.
4. **`tools/check-vocab.sh`** and `test/vocab-build.test.mjs` for the
   vocabulary data.

## Testing Decisions

- Each ticket starts with a test made from the audit repro that fails on
  the base commit. For a scaling bug the red test is the scaling test
  itself (`t(2N) <= 2.2 * t(N)` fails on quadratic code, where the ratio is
  near 4). A ticket whose test is green on the base reports "not
  reproduced" and changes no code.
- Prior tests the new ones sit beside: `src/syntax/names.rs`
  (`the_shortener_splits_as_shorten_writes` ~:578,
  `shorten_takes_the_longest_namespace_that_leaves_a_pn_local` ~:549);
  `src/features/prefixes.rs` (`scope_holds_the_declarations_above_the_offset`
  ~:541); `src/features/refactor.rs`
  (`organise_keeps_the_file_header_when_dropping_or_sorting_prefixes`
  ~:935); `src/features/symbols.rs`
  (`timing_the_outline_of_a_20000_graph_trig_file_is_quick`);
  `src/features/skos_structure.rs`
  (`timing_20000_typed_concepts_are_not_quadratic`);
  `src/features/curation.rs` (`timing_many_spaced_labels_are_not_quadratic`);
  `src/knowledge/tests.rs` (the `in_class_hierarchy` table, ~:1527);
  `src/sparql/features/actions.rs`
  (`timing_the_fixes_of_many_undeclared_uses_take_linear_time` ~:720);
  `src/batch.rs` (`timing_many_undeclared_uses_are_not_quadratic` ~:1540,
  run, not edited); `tests/vocabulary.rs`. Protocol:
  `test/knowledge.test.mjs`, `test/hierarchy.test.mjs`,
  `test/graph.test.mjs`, `test/display.test.mjs`, `test/refactor.test.mjs`,
  `test/sparql-actions.test.mjs`, `test/ofn-completion.test.mjs`,
  `test/shacl-lint.test.mjs`, `test/label-lints.test.mjs`,
  `test/nquads.test.mjs`, `test/query-request.test.mjs`,
  `test/vocab-build.test.mjs`.
- **Class-level tests.** (1) In `src/syntax/names.rs`: for random scopes
  with overlapping namespaces, OBO `_` namespaces and locals with colons,
  `Shortener::split` gives what `shorten` gives (ticket 01). (2) A new
  `test/term-kind.test.mjs`: one workspace with `ex:BusinessClass`,
  `ex:RentalProperty`, a subclass with no type, a functional data
  property, a real datatype and a class; the outline, workspace symbols,
  completion, type hierarchy, `turtle/graph` and the SHACL lint are asked
  for each term's kind and must agree with one table of literals (ticket
  16). (3) In the same ticket: for random scopes, two different IRIs never
  get the same `hover::short` text, and a short name reads back as its
  IRI.
- Scaling tests are named `timing_…` and run one at a time.

## Budgets (pass or fail)

- Each scaling finding has a `timing_` test with `t(2N) <= 2.2 * t(N)`
  (best of three runs each, `t(N)` at least 20 ms): T2-14, S2-1, A1-11,
  b2-T1-7, S1-5, b2-T3-11, A3-10, A5-8, T2-15, b2-T4-5, A1-15, b2-T6-15.
  The plan's bound of 2.6 is not used.
- A4-20: the `documentSymbol` answer for the audit's 24 KB file is under
  100 KB of JSON (11 MB on the base), and
  `node bench/perf.mjs --only document-symbol-rss` stays within its 1.3
  ratio.
- No field of the knowledge index changes type:
  `node bench/perf.mjs --only big-file-peak` stays under 64 bytes per
  input byte, and `tests/memory_growth.rs` passes unchanged.
- `--only typed-completion`, `--only near-miss`, `--only requests-100k`,
  `--only undeclared-prefix` and the rows of `--only editing` do not get
  slower (outside the spread the close-out records); several should get
  faster, and the close-out records by how much.
- `data/vocab.tsv` changes only in the kind column of datatype rows; no
  source URL, version or hash changes.

## Decisions this spec depends on

- **D7(c)** (ROOT-CAUSE-PLAN.md section 6, row 7): project prefixes offered
  in `.ofn` completion. Recommended yes; ticket 06 carries the other
  branch.
- **D7(d)**: the outline's detail cap. Recommended 3 types and
  `, … (+N)`; ticket 11 carries the other branch.
- D7(a) and D7(b) belong to PRs 11 and 12.

## Out of Scope

- Where completion offers items and what an accepted item writes: PR 06.
  This PR changes which terms are candidates and of what kind.
- The quick fixes' own checks and `check --fix`: PR 08. Rename
  correctness: PR 09; this PR only makes the SPARQL half of a term rename
  linear.
- `quickfix::Fixer::flagged` moving to `prefixes` (closes no audit row).
- The query-results view's prefix lookup in JavaScript
  (`editors/vscode/src/query-results-view.js`), a perf note with no audit
  row: follow-up after PR 05.
- `batch::Input::index_of`, `curation::Checks::multiple` and the
  workspace-diagnostics list, which the plan lists as linear scans with no
  audit row: follow-ups.
- A fourth `TermKind` for datatypes, and deleting the duplicate `Cst`
  parser.
- SHACL validation and SHACL-SPARQL: PR 10.

## Further Notes

- Lock files, ticket waves and the files shared with PRs 06, 08 and 09 are
  in the ticket README.
- The CHANGELOG entry, the README rows (the outline's detail, the
  `undeclared-prefix` message, `.ofn` completion under D7c) and the
  `ARCHITECTURE.md` rows of `syntax::names`, `features::prefixes` and
  `knowledge` belong to the close-out ticket.
- A shared doubling helper for `timing_` tests is a follow-up once wave C
  has merged; if PR 03 landed one, the tickets use it.

## Principles

- **fix-root-causes:** each stall is fixed in the lookup that scanned
  (the shortener, the scope, the keyword search, the per-prefix `terms_in`
  calls, the ordered lists), not by caching in one caller; the kind is fixed where it is
  decided, for all five features at once.
- **subtract-before-you-add:** four suffix tests, the per-reference
  `Scope::in_query` calls, the hand-made run scans in the fold and in
  `leading_block`, and `NOT_DATATYPES` are deleted; no `QuerySweep`, no
  second `term_kind`, no fourth `TermKind`.
- **foundational-thinking, model-the-domain:** the data shape follows the
  access path: a namespace index for "which prefix writes this IRI", one
  pass per parent namespace for "the terms of these prefixes", an ordered
  list with a set for "in order, each once". The seam tickets (01, 07) land
  first.
- **migrate-callers-then-delete-legacy-apis:** every caller of a replaced
  helper moves in the ticket that adds the new one.
- **test-behavior-not-implementation:** scaling is tested by doubling the
  input at a public entry, kinds by asking the features; no test counts
  hash lookups.
- **explain-the-number:** each scaling test states N, three runs and the
  2.2 bound; bench figures are recorded with their spread and compared on
  a quiet machine; the A4-20 budget is a size, which does not depend on
  the machine.
- **type-system-discipline:** the kind is a typed answer from one
  function, not a string test; the datatype flag is parsed once at the
  vocabulary boundary.
- **boundary-discipline:** `vocab.tsv` is generated data; its new kind is
  read in the one parser.
- **encode-lessons-in-structure:** the cross-feature kind table and the
  shortener equivalence property make the two classes of this PR checks
  that run in CI.
- **sequence-verifiable-units:** seams first, then callers on separate
  hunks, each ticket green alone.
- **laziness-protocol:** corrections 1, 3 and 5 each replace a planned new
  type or five edits with one change in the function that already exists;
  the knowledge index keeps its containers, and `terms_in` is asked
  better instead.

## Audit bugs closed (33 distinct: 0 critical, 2 high, 18 medium, 13 low; 1 merged duplicate)

High: `A1/A3/A3-4`, `A1/A4/A4-20`.
Medium: `A1/S2/S2-1`, `A1/A1/A1-11`, `A1/A3/A3-10`, `A1/A3/A3-13`,
`B2/T1/b2-T1-7`, `B2/T2/T2-14`, `A1/S1/S1-5`, `B2/T3/b2-T3-11`,
`A1/A1/A1-07`, `A1/S10/S10-6`, `A1/A1/A1-16`, `A1/A5/A5-8`, `B2/T2/T2-15`,
`B2/T4/b2-T4-5`, `A1/A1/A1-15`, `B2/T6/b2-T6-15`, `A1/S3/S3-02`,
`A1/A4/A4-17`.
Low: `B2/T3/b2-T3-9`, `A1/S8/S8-6` (with `A1/A4/A4-15`), `A1/S8/S8-10`,
`B1/S5/S5b-5`, `B1/S8/B6`, `A1/S7/S7-15`, `A1/S8/S8-9`, `A1/A4/A4-14`,
`A1/A4/A4-16`, `A1/S8/S8-7`, `B1/S1/b1-S1-2`, `B1/S2/S2b-6`,
`B2/T4/b2-T4-9`.
