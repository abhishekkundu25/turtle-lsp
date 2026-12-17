# Audit fix 09: a rename that keeps the graph

Status: tickets 01-16 done on `fix/audit-09-safe-rename`, and the
findings of the review of the whole PR; the departures, the checks, the
benchmark and the open points are in the tickets README. Tickets:
[../tickets/audit-fix-09-safe-rename/](../tickets/audit-fix-09-safe-rename/README.md).
PR 09 of 12 for the audit of 15 December 2026 (issue #228):
[ROOT-CAUSE-PLAN.md](../audits/2026-12-15/ROOT-CAUSE-PLAN.md) foundation F6,
parts F6b (old PR 17: Turtle, TriG, SPARQL, RDF/XML, OWL) and F6c (old
PR 18: JSON-LD); rows in [all-bugs.tsv](../audits/2026-12-15/all-bugs.tsv).
Built in PR wave C beside 06, 07 and 08. It is the largest PR of the wave
(40 bugs) and is planned for two implementers: track X (other formats,
tickets 02-10) and track J (JSON-LD, tickets 11-14), both on the seam of
ticket 01. The sites were checked in the planning tree (`main` 8d0766c5).
32 source files differ from the audit's baseline `60018c14`; of this PR's
files those are `src/sparql/features/{rename,navigation}.rs`,
`src/sparql/structure.rs` and `src/rdfxml/xml.rs`, and the functions of
the findings in them (A1-04, A1-05, A1-12, b2-T1-5, b2-T1-6, A2-13) were
located again: their lines here are the tree's. The rename code itself
(`src/features/navigation.rs` and `navigation/*`, `src/rdfxml/rename.rs`,
`src/jsonld/*`, `src/ide/navigation.rs`) is byte for byte the baseline's,
so the audit's sites hold and the 40 are open.

## Problem Statement

A rename promises one thing: after it, the workspace says what it said
before, with the new name in place of the old one. The audit found 40 ways
the promise is broken (9 high, 25 medium, 6 low; 5 more rows are
duplicates). In most of them the user gets no message: the edit is applied
and the data is wrong.

1. **The rename writes an edit that changes other triples, and nothing
   checks the result.** A JSON-LD rename captures another node's key and
   turns its literal into a resource (b2-T1-8), makes an ordinary term a
   prefix (b2-T1-9), changes the order of type-scoped contexts
   (b2-T1-2), breaks a protected term (S3-N1), writes a prefix into the
   wrong context (A2-03), renames another context's terms (A2-02) or
   unrelated terms of a namespace (A2-04), or removes every triple of a
   prefix by renaming it to `_` (A2-01). A shared-prefix rename changes
   the IRIs of files it does not edit (A4-06). A new name is written as a
   different IRI: `<nope:x>` for an undeclared prefix (S8-2), an absolute
   IRI whose dot segments resolve elsewhere (A4-07), a relative name that
   doubles its directory when the prepared text is sent back (b2-T1-14),
   a relative IRI turned into a `file:` URL of this machine (B1, S6-5).
2. **The rename misses uses.** Uses in a statement that error recovery
   skipped (B2), in SHACL-SPARQL strings (B3), implied by `a` or a
   literal's shorthand (B7), JSON-LD literals typed by a term's coercion
   (b2-T1-1), `@none` aliases as map keys (S3-06), the property of an
   `@index` map (A2-06), definitions no use goes through (S3-03), a
   context file that names another context (S3-01), a private `MINUS`
   variable taken for the outer one (A1-04), an undeclared SPARQL prefix
   renamed in the wrong operation (A1-05).
3. **The guards for broken files read raw text.** They are quadratic: one
   broken RDF/XML file blocks the server for 22 seconds on any rename in
   the workspace (S4-1), and a refused rename counts lines from the start
   for each occurrence (A2-18). They are wrong both ways: a comment with
   an ATTLIST example blocks a rename (A2-13) and a keyword or a word in a
   comment of a broken `.ofn` file blocks a Turtle rename (S5b-3), while a
   use built with an entity (b2-T1-10), a use in a broken OWL/XML axiom
   (A3-2) or under a relative prefix (A3-14) is not seen.
4. **References, highlights, definition and prepareRename answer for a
   different set than rename.** Prefix references mix shared and local
   bindings (b2-T1-5); JSON-LD references miss SPARQL files (b2-T1-3),
   escaped context keys (b2-T1-13) and uses inside `@context` (S3-N2), and
   repeat a range (S3-N3); prepareRename opens where every rename is
   refused (b2-T1-4, b2-T1-6); SPARQL merges IRIs that query execution
   keeps apart (A1-12); a name is rewritten with another prefix than the
   one it had (B8).

## Solution

1. **Every rename is verified before it is returned.**
   `ide::Session::rename` is the one exit of every rename. It applies the
   planned edit to a copy of each document the edit touches or can rebind,
   reads the copies, and compares each graph with the graph before under
   the rename's effect: `old ↦ new` for a term rename, identity for a
   prefix, a JSON-LD term or a variable. A difference, or a new syntax
   error, refuses the whole rename with the file and line; no edit is
   returned. This closes the class: a planner that is wrong can no longer
   corrupt data in silence.
2. **Each planner then finds every use and writes each name so that it
   reads back**, so that renames succeed instead of being refused: uses in
   recovered statements, embedded queries, coercions, map keys and
   definitions; the new name read as one IRI; a use kept in the form and
   with the prefix it had.
3. **Guards for broken files read tokens**: the XML scanner's decoded
   values and the internal subset, the Functional lexer's names. Each
   text is scanned once.
4. **One target for all five requests.** prepareRename, rename,
   references, highlights and definition resolve the thing under the
   cursor through the same function and the same binding filters.

## User Stories

1. As a user, I want a rename either to keep every triple of my workspace, with the new name for the old, or to be refused with a message that names the file and line, so that a rename can never corrupt data in silence.
2. As a user, I want a refused rename to change no file.
3. As a user, I want renaming A to B and then B to A to give back my files byte for byte.
4. As a user, I want to accept the text that prepareRename shows, unchanged, and get no edit.
5. As a user of a workspace with one broken RDF/XML file that quotes a short IRI 20,000 times, I want a rename in another file to answer at once.
6. As an RDF/XML author, I want a refused rename to name the line of the problem without a pause.
7. As an RDF/XML author, I want a comment that shows an `<!ATTLIST …>` example not to block renames.
8. As an RDF/XML author, I want a real ATTLIST default still to block them.
9. As a user, I want a broken RDF/XML file that spells the IRI with an entity or a long character reference to block a rename it would leave half done.
10. As an OWL/XML author, I want a use in a broken axiom, or under a relative `<Prefix>` IRI, to block a rename it would miss.
11. As a Turtle author, I want a broken `.ofn` file elsewhere not to block my rename because a keyword or a comment word looks like my local name.
12. As a user, I want a new name with a prefix that is not declared to be refused, not written as `<prefix:local>`.
13. As a user, I want `urn:x` and other real absolute IRIs still accepted as new names.
14. As a user, I want a new absolute IRI whose dot segments resolve to another IRI refused.
15. As a JSON-LD author on a relative `@id`, I want the prepared name to be one I can send back unchanged.
16. As a Turtle author who writes `<#a>` and `<other.ttl#b>`, I want a rename to keep those relative, never to write `file:///home/me/…`.
17. As an OWL/XML author with no `xml:base`, I want `IRI="#A"` to stay relative after a rename.
18. As a Turtle author, I want a renamed name to keep the prefix it was written with when that prefix can still write it.
19. As a Turtle author with a syntax error in one statement, I want the uses in that statement renamed too, or the rename refused.
20. As a SHACL author, I want a renamed property renamed inside `sh:select`, `sh:ask` and the other query strings too, so that my constraints stay in force.
21. As a user renaming `rdf:type` or a datatype, I want the rename refused when a file names it through `a` or a literal shorthand, since those have no text to change.
22. As a user renaming a datatype, I want JSON-LD files whose literals get that datatype from a term definition included.
23. As a user renaming a prefix of `prefixes.ttl`, I want the rename refused when any file the prefix file serves would start to read the new name differently, also a file that never used the old name.
24. As a user, I want references and highlights on a prefix to follow the binding at the cursor: the shared one in every file it serves, or the local one in this file only.
25. As a SPARQL author, I want renaming `?x` outside a `SELECT *` subquery not to rename a `?x` that only its `MINUS` sees.
26. As a SPARQL author of an update, I want renaming an undeclared prefix to touch the uses of the operation I am in, not those of a later operation that declares it.
27. As a SPARQL author, I want no rename box on an external prefix that a query cannot rename.
28. As a SPARQL author, I want rename and references to treat two IRIs as one only when query execution does.
29. As a JSON-LD author, I want a prefix rename to touch only the terms that go through that prefix definition.
30. As a JSON-LD author, I want an IRI rename to write the new form into the context where the term is defined, with the prefixes in force there.
31. As a JSON-LD author, I want a namespace rename not to move terms that only share the namespace's text.
32. As a JSON-LD author, I want `_` refused as a prefix name.
33. As a JSON-LD author, I want an alias of `@none` renamed where it is a map key.
34. As a JSON-LD author, I want the property of an `@index` map renamed at its definition, and the map keys left alone.
35. As a JSON-LD author, I want a term of a context file renamed in that file also when no document uses it yet.
36. As a JSON-LD author, I want a prefix of a context file renamed everywhere, also when that file names another context.
37. As a JSON-LD author, I want a rename that would give another object's key a new meaning refused.
38. As a JSON-LD author, I want a rename that would turn a term into a prefix, or change which type-scoped context wins, refused.
39. As a JSON-LD author, I want a protected term that two equal contexts define renamed in both, or the rename refused.
40. As a JSON-LD author, I want Find References on a term definition to list the SPARQL files that use its IRI, the uses inside `@context`, and a context key written with escapes, each range once.
41. As a JSON-LD author, I want no rename box on a term that no new name can rename.
42. As a user of a large workspace, I want a rename to read again only the files it edits or can rebind.
43. As a maintainer, I want one test that renames in a workspace of the eight RDF syntaxes and SPARQL and fails when any graph changes, so that a new planner bug shows as a refusal or a test failure, never as bad data.

## Implementation Decisions

### 1. The verified rename (ticket 01)

- **What exists.** The RDF/XML planner (`src/rdfxml/rename.rs`
  ~:330-372) and the OWL planner (`src/features/navigation/owl.rs`
  ~:91-131) already verify one document: apply the edits, parse, refuse
  on a new error, compare the triples under `rdfxml::rename::renamed`
  (~:445). The code is copied between them. Turtle and JSON-LD renames
  have no such check, and nothing checks a document that is not edited.
- **One comparison.** It becomes one `pub(crate)` function beside
  `renamed`, taking the effect: `Maps(old, new)` for a term rename,
  `Same` for a prefix, a JSON-LD term or a variable. Both planners call
  it and their copies go.
- **Feature code.** `features::navigation::verified` analyses each
  document's text after the edits (`Analysis::with_loader`) with the
  prefixes and contexts it will read after the edits, and calls the
  comparison. A SPARQL document is compared by its resolved term
  references and variable occurrences. Triples are compared in order, as
  the planners do today: an edit moves no statement.
- **Routing.** `ide::Session::rename` (`src/ide/navigation.rs`
  ~:147-168) is the one exit of every rename and stays a router: it
  collects the documents and calls `verified` before `annotated`. The
  documents are those of the edit, and those that take a binding from an
  edited file and use the old or the new name: for a `prefixes.ttl`, the
  documents it serves (`prefix_file_for`, ~:314), found by
  `prefixes::uses_of` without a parse; for a context file, the users the
  workspace records (`src/workspace/contexts.rs`). An edited context is
  served to the re-analysis by a loader that answers for that URL and
  passes the rest to the workspace's loader.
- **Outcome.** `Err` with the file, the line and the reason, in the
  wording the planners use today. No partial edit.
- **Dependents and PR 03.** PR 03 adds no dependency module (its spec
  says so); it adds the barrier: `Server::settle_cross_file`, called beside
  `ensure_indexed` in the cross-file request arms, makes a rename wait
  until the files that read a saved `prefixes.ttl` or an edited context
  file are parsed again. So the stored parses the check compares with are
  current.
- **Cost.** One parse per document checked. A term rename checks the
  documents it edits. A shared-prefix rename checks the served documents
  that use the old or the new name.
- **What stays.** The JSON-LD form checks (`rewrite_use`'s read-back,
  `check_duplicate_keys`, `src/jsonld/rename.rs` ~:163-260) stay: they
  refuse earlier with a more exact reason.

### 2. Track X: Turtle, TriG, SPARQL, RDF/XML, OWL (tickets 02-10)

- **Guards in linear time (`src/rdfxml/rename.rs`).**
  `quoted_prefix_and_alone` (~:187-228) tests `alone(t, tail)` once per
  split point `k`, not once per occurrence of the quoted head. A refusal
  stores its byte offset and priority; `line` (~:100-107) runs once, for
  the refusal that is reported (`plan` ~:291-320). The plan moves these
  helpers to a new `syntax::text_edit`; the move closes no finding, so
  they are fixed where they are.
- **Guards read tokens.** RDF/XML: the scanner's internal-subset reader
  (`src/rdfxml/xml.rs` ~:1360-1375, which skips ATTLIST today) records
  where a default value is declared, on `Prolog` (~:243-256);
  `attlist_default` (rename.rs ~:138-151, a substring search) is deleted.
  `names` and `unescaped` (~:173-182, ~:239-290) read the scanner's
  decoded attribute values and character data, which expand declared
  entities and every character reference, in place of their own decoder.
  OWL: `owl::spells` (`src/features/navigation/owl.rs` ~:338-359) lexes a
  Functional text and looks at `PName` and `FullIri` tokens only;
  `owx::spells` (`owl/owx.rs` ~:67-91) reads the joined character data of
  `IRI` elements as the reader does (`src/owx/reader.rs` ~:723-760);
  `may_spell` (~:312-331) tests suffixes against the resolved namespaces
  of `parsed.prefixes`.
- **The new name (`src/features/navigation.rs`).** `renamed_iri`
  (~:791-815) takes `prefix:local` with an undeclared prefix as an
  absolute IRI when the "scheme" is no prefix in scope. It refuses when
  the part before the colon is a well-known vocabulary prefix or a prefix
  another document of the workspace declares; `urn:x`, `://` forms and a
  name no one uses as a prefix (`nope:x`, pinned by the unit table at
  ~:1030-1038) stay absolute IRIs.
  `checked_iri` (~:825-830) applies the dot-segment test
  `refactor.rs` ~:265-272 has. `prepare_iri_rename` (~:530-540) offers a
  placeholder that `renamed_iri` reads back as the same IRI
  (`prepare_written` ~:505-527 has the round-trip check; a relative
  spelling is offered as the absolute IRI in brackets).
- **The written form.** In `rename_term`'s Turtle loop (~:936-964): a
  `Form::Iri` use that is not written absolute is written relative to the
  base in scope when the new IRI allows it, else the rename is refused; a
  `Form::PName` use first tries its own prefix (its namespace at the use
  is a prefix of the new IRI and the rest is a `PN_LOCAL`), then the
  scope's choice. `owx::base_at` (`owl/owx.rs` ~:183-228) falls back to
  the document URL, as the reader does, in one forward pass.
- **Every use.** `rename_term` (~:852-943) also takes: names in
  statements that error recovery skipped (`prefixes::recovered_names`
  ~:269-296 yields `PName` and `Iri` tokens; each is expanded with the
  scope at its offset); the embedded queries of Turtle and TriG documents
  (`ide::navigation::rdf_rename` ~:284-287 gives
  `sparql_features::rdf_term_rename` the documents' embedded analyses,
  spans mapped back through `syntax::strings::StringMap`). It refuses
  when a document names `old` with no text (`Form::A`, an implied
  datatype), and includes the JSON-LD documents whose literals have `old`
  as datatype through a coercion, so that `jsonld::rename::iri_edits`'
  existing refusal (~:109-121) is reached.
- **Shared prefixes.** The prefix branch of `rename` (~:600-706) checks
  the new name in every document the prefix file serves, also those with
  no use of the old name (today skipped at ~:634-640). `references`
  (~:280-328), `highlights` (~:387-443) and their SPARQL forms
  (`src/sparql/features/navigation.rs` ~:108-125, ~:198-215) use
  `prefixes::binding` as rename and definition do, and a shared
  declaration lists the uses in the files it serves
  (`ide::navigation::references` ~:62-110).
- **SPARQL.** `resolve_scopes` and `projects`
  (`src/sparql/structure.rs` ~:1865-1881, ~:397-404) compute the in-scope
  variables of `SELECT *` without names that occur only inside `MINUS`,
  `FILTER` or `EXISTS`. `rename_prefix`
  (`src/sparql/features/rename.rs` ~:163-232) picks the edit set from the
  source of the prefix at the cursor; `prepare_rename` (~:21-34) refuses
  `PrefixSource::External`. `structure::resolve` (~:648-660) resolves an
  IRI as the evaluator's parser does (`src/query/mod.rs` ~:439-458), so
  the two cannot disagree; a differential test holds them together.

### 3. Track J: JSON-LD (tickets 11-14)

- **The index knows every use (`src/jsonld/expand.rs`,
  `src/jsonld/source.rs`).** A map key that expands to `@none` through an
  alias records a `Use` (alias), in language, index, id, type and graph
  maps (~:1015-1019, ~:1108-1212). The predicate of a property-valued
  `@index` is recorded as a use at the `@index` value in the definition;
  the synthetic property of an index-map entry makes no reference on the
  map key (~:1142-1172). `to_rdf` (`src/jsonld/to_rdf.rs` ~:269-284)
  drops equal `(span, iri, role)` references.
- **A definition is found in its own context (`src/jsonld/rename.rs`,
  `src/features/navigation/jsonld.rs`).** `term_rename`'s `Origin::File`
  arm (~:267-273) uses the context file's own `Analysis::source_index`
  when the knowledge has the file, else expands it with the workspace's
  loader and its URL as base, not `NoNetwork` and no base (`term_edits`
  ~:613-628). `term_edits` renames a compact use only when the key of the
  term's definition is among the spans `context_refs` (~:652) returns for
  the renamed prefix (~:594-605). `iri_edits` (~:97-160) also rewrites
  each `Origin::Document` definition whose IRI is `old` and that has an
  `iri_span`.
- **The new form is checked where it is written.** `definition_edits`
  (~:327-430) expands candidate forms in the context in force at the
  definition (~:347 takes the first use's), and counts prefix references
  in context strings and dependent definitions in workspace context files
  before a namespace rename (~:363-369). `check_term_name` (~:480) refuses
  `_`. `check_term_renamable` (`navigation/jsonld.rs` ~:215-229) runs the
  name-independent `check_renamable` (rename.rs ~:497-505), so
  prepareRename refuses what rename always refuses.
- **Refusals from the seam.** Key capture, a term that becomes a prefix,
  a changed order of type-scoped contexts and a broken protected term are
  refused by ticket 01's check. Where a correct rename is one more edit
  (the identical copy of a protected term), the planner makes it.
- **One target.** `definition_location` (~:69-93) compares decoded keys
  (`json::value`). `use_spans` (~:58-63) adds the context strings whose
  prefix or whole string is the definition. `ide::navigation::rdf_term_at`
  (~:333-345) gives the definition's IRI for a JSON-LD term under the
  cursor, so the SPARQL half of references finds the same term.

## Seams under test

The maintainer confirms these when approving the plan.

1. **LSP `textDocument/rename`, `prepareRename`, `references`,
   `documentHighlight` and `definition`** through `test/lsp-client.mjs`,
   and through `server::Embedded` in Rust (as `tests/server_lifecycle.rs`
   drives the server): the returned edit or error, applied to the files.
2. **The readers**, to judge the result: `Analysis` for the RDF syntaxes
   and `sparql::Document`, compared as graphs.
3. **Crate-public planners** where a unit test needs one syntax alone:
   `features::navigation::{rename, prepare_rename, references,
   highlights}`, `sparql::features::{rename, rdf_term_rename}`,
   `rdfxml::rename::{plan, blocked}`, `jsonld::rename` entry functions.

No test reads the internals of `verified`; it is tested by renames that
must be refused and renames that must pass.

## Testing Decisions

- Each ticket starts with a test made from the audit repro that fails on
  the base commit; the implementer shows it red before the fix. A ticket
  whose test is green on the base reports "not reproduced" and changes no
  code. Repro scripts and inputs: `SP/audit2/repro/`, `SP/audit3/repro/`
  (reports A1, A2, A3, A4, S3, S4, S6, S8 of audit 2; S3, S5, S8 of
  audit 3 batch 1; T1 of batch 2).
- Prior tests the new ones sit beside:
  - `src/rdfxml/rename.rs`:
    `a_broken_document_that_names_the_iri_blocks_a_rename` (~:1546),
    `attribute_defaults_block_a_rename` (~:1662),
    `a_use_from_an_entity_or_with_character_references_is_refused`
    (~:1314), `a_rename_that_cannot_succeed_is_refused_where_it_starts`
    (~:1705).
  - `src/features/navigation/owl.rs`:
    `a_broken_document_that_may_spell_the_iri_is_not_edited` (~:520),
    `a_rename_that_changes_the_graph_is_refused` (~:550).
  - `src/features/navigation.rs`:
    `a_shared_prefix_is_not_renamed_in_rdfxml_or_owl` (~:2073), the
    `renamed_iri` table (~:1030-1038).
  - `src/sparql/features/rename.rs`:
    `a_prefix_rename_edits_only_the_uses_its_declaration_binds` (~:382),
    `a_shared_prefix_rename_edits_the_outside_names_of_a_query` (~:409),
    `a_rename_keeps_every_other_token` (~:508).
  - `src/jsonld/rename.rs`:
    `renaming_a_term_is_refused_where_it_would_change_the_graph` (~:1070),
    `a_use_through_a_term_rewrites_the_definition_once_and_keeps_the_keys`
    (~:989), `a_term_defined_again_in_an_inner_scope_keeps_its_inner_references`
    (~:1086).
  - `src/features/navigation/jsonld.rs`:
    `a_context_file_prefix_is_renamed_in_each_document_s_own_context_too`
    (~:412).
  - Protocol: `test/resolve-rename.test.mjs`, `test/prefix-rename.test.mjs`,
    `test/sparql-rename.test.mjs`, `test/sparql-navigation.test.mjs`,
    `test/owl-editor.test.mjs`, `test/owx-editor.test.mjs`,
    `test/ofn-editor.test.mjs`, `test/jsonld.test.mjs`,
    `test/shacl-sparql-editor.test.mjs`.
  - Chaos: `renames_keep_the_graph` (`tests/chaos.rs` ~:1557), the
    single-document form of the oracle; not edited by this PR.
- **Class-level tests.** A harness in `tests/support/rename.rs` (ticket
  01) opens a workspace in `server::Embedded`, sends a rename, applies the
  answer, opens the result in a fresh server and compares every
  document's graph with the graph before under `old ↦ new`. Two files of
  cases use it: `tests/rename_oracle.rs` (track X) and
  `tests/rename_oracle_jsonld.rs` (track J). Each case also checks: a
  refused rename returns no edit; `rename(A → B)` then `rename(B → A)`
  gives the first texts; the prepareRename placeholder sent back gives no
  edit. Ticket 15 adds the workspace that holds the eight RDF syntaxes
  and SPARQL at once, and the scaling tests.
- Expected graphs are written in the cases as literals (N-Triples lines),
  not computed by the code under test.

## Budgets (pass or fail)

- Scaling tests are named `timing_…`, run one at a time, and assert
  `t(2N) <= 2.2 * t(N)` (best of three runs, `t(N)` at least 20 ms): the
  broken RDF/XML guard per quoted occurrence (S4-1; 22 s on the base for
  the audit's input, under 200 ms after), the refused RDF/XML rename per
  occurrence (A2-18), a term rename per edited file (the verification),
  a shared-prefix rename per served file that uses the name.
- A term rename parses again only the documents it edits: asserted by the
  per-file scaling test with N unrelated files beside the edited ones
  (doubling the unrelated files does not move the time outside 1.2x).
- The rename row of `node bench/perf.mjs --only editing` grows by no more
  than one parse of the edited files; the close-out records the figure
  with its spread and the parse time it is compared with.
- `tests/rename_oracle.rs` and `tests/rename_oracle_jsonld.rs` each run
  under 60 s in release mode.

## Decisions this spec depends on

- **D1** (ROOT-CAUSE-PLAN.md section 6, row 1): virtual `?rev=` URIs.
  Recommended: isolated read-only overlays, which PR 01 implements (its
  ticket 12: the document key keeps the query and the fragment); then a
  rename never reads or edits one, and the verification never lists one
  as a dependent. If the maintainer chooses to index them, a rename
  treats them as any open document and no ticket here changes.
- No other open decision touches this PR. The verification itself is a
  behaviour change the PR's name states: a rename that used to return a
  wrong edit now returns an error. The close-out says so in the
  CHANGELOG.

## Out of Scope

- The range set of `navigation::jsonld::Changes` (A2-15): PR 08.
- The linear SPARQL term rename under many prefixes (b2-T1-7): PR 07.
- Moving `Refusal`, `alone`, `apply` and `line` to a new
  `syntax::text_edit` (the plan's item): no finding needs it; follow-up.
- Removing the JSON-LD form checks the seam may make redundant:
  follow-up, after the oracle has run for a while.
- Versioned `documentChanges` for multi-file edits (audit-essentials
  follow-up).
- Renaming inside RDF/XML or OWL documents through a shared prefix (they
  are refused today, `a_shared_prefix_is_not_renamed_in_rdfxml_or_owl`).
- JSON-LD reader faults and limits: PR 11. JSON-LD completion and
  `context_edit`: PR 01.

## Further Notes

- Lock files, the two tracks, the ticket waves and the files shared with
  PRs 06, 07 and 08 are in the ticket README.
- The CHANGELOG entry, the README's rename section and the
  `ARCHITECTURE.md` row of `ide::navigation` (the verification) belong to
  the close-out ticket.
- Two findings counted with JSON-LD in the plan are fixed in shared rename
  code and sit in track X: `B2/T1/b2-T1-14` (the new-name reader) and
  `B2/T1/b2-T1-1` (which documents a term rename visits).

## Principles

- **fix-root-causes:** the first fault is that no rename is checked
  against its promise; the seam fixes that for every syntax. Then each
  planner is fixed where it lost a use or wrote a wrong form, so the seam
  refuses less. The seam alone would turn silent corruption into
  refusals of renames that should work; both halves are needed.
- **encode-lessons-in-structure:** the promise is a check in the one exit
  of rename and an oracle in CI, not a rule each planner must remember.
- **test-behavior-not-implementation:** tests send renames and read the
  files' graphs; none asserts which helper found a use.
- **subtract-before-you-add:** the two copies of the graph comparison
  become one; `attlist_default`, `unescaped`, the raw
  `spells` searches, the per-occurrence `alone` and `line` calls and the
  `NoNetwork` re-expansion are deleted; no `syntax::text_edit`, no
  `RenamePlan` type beyond the effect the seam needs.
- **model-the-domain, type-system-discipline:** a rename's effect is a
  value (`Maps(old, new)` or `Same`) the planner must state and the seam
  checks; a `Use` exists for every place a term is written, so "a use
  with no text" is a case the planner sees.
- **foundational-thinking:** the seam and its harness land first and
  block both tracks.
- **migrate-callers-then-delete-legacy-apis:** each guard's callers move
  to the token readers in the ticket that adds them.
- **boundary-discipline:** the new name is parsed once, at the request
  boundary (`renamed_iri`), into the IRI every planner then uses.
- **make-operations-idempotent:** rename there and back is the identity,
  and the prepared placeholder is a no-op.
- **separate-before-serializing-shared-state:** two tracks on disjoint
  files, with named hunks in the three files both touch.
- **explain-the-number:** the 22 s stall has its cause named (one `alone`
  scan per occurrence) and a scaling test; the verification's cost is
  stated as "one parse of the edited files" and measured against it.
- **sequence-verifiable-units:** seam, then planners per syntax, each
  with its oracle rows, then the whole-workspace oracle.
- **laziness-protocol:** helpers are fixed where they are; the seam is the
  comparison two planners already have, made one function and called for
  every syntax.

## Audit bugs closed (40 distinct: 0 critical, 9 high, 25 medium, 6 low; 5 merged duplicates)

Track X (21, old PR 17). High: `A1/A4/A4-06`, `A1/S4/S4-1`, `A1/A2/A2-18`.
Medium: `A1/S8/S8-2`, `A1/A4/A4-07`, `B1/S8/B1`, `A1/S6/S6-5`, `B1/S8/B2`,
`B1/S8/B3`, `A1/A1/A1-04`, `A1/A1/A1-05`, `A1/A1/A1-12`, `B2/T1/b2-T1-5`,
`A1/A2/A2-13`, `A1/A3/A3-2`, `A1/A3/A3-14`, `B1/S5/S5b-3`,
`B2/T1/b2-T1-10`. Low: `B1/S8/B7`, `B1/S8/B8`, `B2/T1/b2-T1-6`.

Track J and the shared code (19, old PR 18). High: `A1/S3/S3-01`,
`A1/A2/A2-02` (with `A1/S3/S3-05`), `A1/A2/A2-03` (with `A1/S3/S3-04`),
`B2/T1/b2-T1-1`, `B2/T1/b2-T1-8`, `B2/T1/b2-T1-14`. Medium: `A1/S3/S3-03`,
`A1/S3/S3-06` (with `A1/A2/A2-05`, `B1/S3/S3-K3`), `A1/A2/A2-01`,
`A1/A2/A2-04`, `A1/A2/A2-06` (with `B1/S3/S3-K1`), `B1/S3/S3-N1`,
`B2/T1/b2-T1-2`, `B2/T1/b2-T1-3`, `B2/T1/b2-T1-9`, `B2/T1/b2-T1-13`. Low:
`B1/S3/S3-N2`, `B1/S3/S3-N3`, `B2/T1/b2-T1-4`.
