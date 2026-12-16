# Audit fix 06: completion that follows the grammar

Status: tickets 01-12 done on `fix/audit-06-completion`. All 32 findings
and their 9 duplicates are closed, and so are 11 more bugs that the
completion oracle (ticket 11) found. Two points are open: PR 07's part
S5b-5 lands in this PR after PR 07 merges, and the maintainer decides
whether an `sh:select` string not yet closed gets SPARQL completion (user
story 23). Tickets, departures, open points and validation:
[../tickets/audit-fix-06-completion/](../tickets/audit-fix-06-completion/README.md).
PR 06 of 12 for the audit of 15 December 2026 (issue #228):
[ROOT-CAUSE-PLAN.md](../audits/2026-12-15/ROOT-CAUSE-PLAN.md) foundation F5,
parts F5b (old PR 13: RDF/XML, OWL/XML, OWL Functional) and F5c (old PR 14:
Turtle, TriG, SPARQL); rows in
[all-bugs.tsv](../audits/2026-12-15/all-bugs.tsv). The JSON-LD part of F5
(old PR 5) is PR 01. Built in PR wave C beside 07, 08 and 09. The sites
were checked in the planning tree (`main` 8d0766c5, with #220 and #221
merged). 32 source files differ from the audit's baseline `60018c14`; of
this PR's files those are `src/sparql/features/completion.rs`,
`src/owx/expected.rs`, `src/features/completion/{ofn,owx}.rs` and
`src/rdfxml/xml.rs`. The findings in them were read again (T2-19, T2-06,
A1-06, S2b-4, S2b-5, A3-1, T2-16, A3-11, S6-N4, T2-17, S6-2, S6-K1): all
are open, and their lines here are the tree's. The other files
(`src/features/completion.rs`, `completion/rdfxml.rs`,
`src/rdfxml/expected.rs`, `src/rdfxml/xml/cursor.rs`,
`src/ofn/expected.rs`, `tests/chaos.rs`) are byte for byte the
baseline's, so the audit's sites hold; the functions named were located
in the tree.

## Problem Statement

Completion decides where the cursor is with code of its own, beside each
syntax's reader, and the two disagree. A user who accepts an item can get a
document the reader refuses, or one that says something else. The audit
found 32 such cases (2 high, 20 medium, 10 low; 9 more rows are duplicates).

1. **XML: three hand-written start-tag scans beside the scanner.** An
   attribute offered right after a closing quote is written with no space
   before it (S6-1). In RDF/XML a second object is offered for a property
   that has one (A2-07, high), an attribute that makes a second triple is
   offered inside a triple term (A2-09), a reserved name is offered as a
   property element (T2-04) and `rdf:li` never is (S4b-5). In OWL/XML an
   accepted IRI replaces only the first text run when a comment or CDATA
   section splits the text, so the IRI silently changes (A3-1);
   `versionIRI` is offered on an ontology with no `ontologyIRI` (T2-16);
   the new `<Prefix>` lands inside what an entity expands to (A3-11) or
   before a trailing comment (S6-N4).
2. **XML: the typed value is matched as raw text.** Nothing is offered once
   the typed IRI holds an XML escape (S4-6, S6-K1) or is a relative
   reference such as `#Pu` (S6-2, S4b-3).
3. **OWL Functional: the ontology's phases are not in the cursor.**
   `Import` and `Annotation` are offered after the axioms (A3-3); `Prefix`
   and `Ontology` after the ontology is closed (S5b-2); names are offered
   inside an unfinished `<` (A3-12); a snippet writes a second operand list
   when a comment stands before the `(` (T2-17).
4. **Every syntax: the reference being typed is a candidate.** The
   half-typed IRI itself is offered, above the real terms (S6-4, S4b-4).
5. **Turtle and TriG: no lexical gate, and the slot is read from one
   token.** Items are offered inside a comment and inside a string being
   typed, and accepting one adds a file-wide prefix (A4-08); inside a
   prefix declaration an accepted item writes a second declaration (B4); a
   SHACL enumeration accepted at a string's start leaves two adjacent
   strings (T2-12). After a SPARQL-style `PREFIX` line the next subject is
   completed as a predicate (S8-1); later items of a collection and the
   object after an undeclared prefix are completed as predicates (S8-5);
   around `<< … >>` the slot is wrong on both sides (B5); directives are
   offered inside a TriG graph block (T2-18); a boolean is offered where a
   datatype IRI belongs (T2-03).
6. **SPARQL: the edit range and the slot.** `ORDER BY` accepted before an
   existing `BY` writes `ORDER BY BY` (T2-19, high); a term item on a
   `PREFIX` label rewrites the label and adds a second declaration (T2-06);
   no variable is offered after an adjacent IRI (A1-06); inside a property
   path the position is read as an object (S2b-4); pattern keywords are
   offered in a collection, in a triple term and after `GRAPH` (S2b-5).

## Solution

One rule: **completion offers what the reader would accept at the cursor,
and an accepted item changes only what was typed.** Where the reader has
the knowledge, completion asks the reader's code; where completion had a
copy, the copy is deleted.

1. **One start-tag scan.** `rdfxml::xml` owns the scan of a start tag's
   attributes; the cursor and both `expected` modules call it, and the
   three copies go.
2. **One typed-value reader for both XML completions:** the value as the
   scanner reads it up to the cursor (references expanded), resolved
   against the base in scope, and each offer written in the style that was
   typed.
3. **RDF/XML and OWL/XML offers pass the grammar's own tests:** the
   property-content rule, the triple-term rule and the reserved-name test
   of `rdfxml::grammar`; the reader's `ontologyIRI` rule; a whole-value
   replacement only when the value is one text run.
4. **OWL Functional completion keeps the grammar's `Phase`.**
5. **One filter drops the reference at the cursor** for every syntax.
6. **Turtle and TriG: a lexical gate first, then one walk of the
   statement's tokens** that gives the slot, in place of arms on the token
   before the cursor.
7. **SPARQL: the edit builder looks at the next significant token, the
   prologue has its own offers, and the slot table gets its path and
   bracket rows.**

## User Stories

1. As an RDF/XML author, I want an attribute accepted right after a closing quote to be written with a space before it, so that the tag stays well formed.
2. As an OWL/XML author, I want the same for `IRI=` and `abbreviatedIRI=` attributes.
3. As an RDF/XML author, I want no `rdf:resource`, `rdf:nodeID` or `rdf:datatype` offered on a property element that already has a child node or text, so that no property gets two objects.
4. As an RDF/XML author, I want no property attribute offered where it would put a second triple in a `parseType="Triple"` element.
5. As an RDF/XML author, I want `rdf:RDF`, `rdf:ID`, `rdf:about` and the other reserved names never offered as a property element.
6. As an RDF/XML author, I want `rdf:li` offered as a property element.
7. As an RDF/XML author who typed `rdf:about="http://example.org/a&amp;b`, I want IRIs that start so to be offered.
8. As an OWL/XML author, I want the same in `IRI="…"` and in `<IRI>` text.
9. As an RDF/XML author who typed `rdf:resource="#Pu`, I want the terms of this document's namespace offered and written as `#Purchase`.
10. As an OWL/XML author who typed `IRI="#Pu`, I want the same.
11. As an OWL/XML author completing inside `<IRI>` text that a comment, a processing instruction or a CDATA section splits, I want no whole-value item, so that the IRI I pick is the IRI written.
12. As an OWL/XML author, I want `versionIRI` offered only on an ontology that has `ontologyIRI`.
13. As an OWL/XML author whose prefixes come from an entity, I want a new `<Prefix>` written outside what the entity expands to.
14. As an OWL/XML author, I want a new `<Prefix>` written after the comment that ends the last `<Prefix>` line.
15. As an OWL Functional author, I want `Import` offered only before the first annotation and axiom, and `Annotation` only before the first axiom.
16. As an OWL Functional author, I want nothing offered after the `)` that closes the ontology, and `Ontology` not offered when one follows in the text.
17. As an OWL Functional author, I want nothing offered right after a bare `<`.
18. As an OWL Functional author using snippets, I want a keyword accepted before `/* c */ (` to write no second operand list.
19. As a user of any syntax, I want the IRI I am typing not offered back to me as a term.
20. As an RDF/XML author, I want an empty `rdf:about=""` not to offer the file's own URL.
21. As a Turtle author, I want nothing offered inside a comment.
22. As a Turtle author, I want nothing offered inside a string I have not closed yet, and no prefix added to the file from there.
23. As a SHACL author, I want completion inside `sh:select` strings to keep working.
24. As a Turtle author on the name of a prefix declaration, I want prefix names offered and no second declaration added.
25. As a Turtle author after the name of a prefix declaration, I want the well-known namespace of that name offered.
26. As a SHACL author accepting an `sh:in` value at the start of a string, I want the whole literal replaced, language tag or datatype included.
27. As a Turtle author using `PREFIX`, `BASE` or `VERSION` lines, I want the next statement's first term completed as a subject.
28. As a Turtle author, I want the second and later items of a collection completed as objects.
29. As a Turtle author, I want the object after a predicate with an undeclared prefix completed as an object.
30. As an RDF 1.2 author, I want terms inside `<< … >>` completed as subject, predicate and object in turn, and a predicate offered after `>>`.
31. As a TriG author, I want no `@prefix`, `@base` or `PREFIX` offered inside a graph block.
32. As a Turtle author after `^^`, I want datatypes offered, never `true` or `false`.
33. As a SPARQL author accepting `ORDER BY` before an existing `BY`, I want `ORDER` written once and `BY` kept, with the comments and line breaks between them.
34. As a SPARQL author, I want the same for `GROUP BY`, `INSERT DATA`, `DELETE WHERE` and the other multiword keywords.
35. As a SPARQL author with the cursor on the label of a `PREFIX` line, I want prefix names offered and no term item that rewrites the label.
36. As a SPARQL author, I want `$` and `?` after an adjacent IRI to offer variables where a variable can stand.
37. As a SPARQL author inside a property path, I want `a` and properties offered after `/`, `|`, `^`, `!` and `(`.
38. As a SPARQL author, I want `OPTIONAL`, `FILTER` and the other pattern keywords offered only where a pattern can start, not in a collection, in a triple term or right after `GRAPH`.
39. As a SHACL author, I want the same SPARQL rules inside an embedded query.
40. As a user on a large file, I want completion to take the time it takes today.
41. As a maintainer, I want one test that accepts every offered item at every offset of a small document in each syntax and fails when the result has a new syntax error or a changed neighbour, so that a new item kind cannot bring the class back.

## Implementation Decisions

### 1. XML: one start-tag scan (ticket 01)

- `src/rdfxml/xml.rs` already owns `Scanner` (~:312) and the `Tag`/`Attr`
  types. It gets one `pub(crate)` function that scans a start tag's
  attributes from the end of its name and reports, per attribute, the name
  span, the value span and the white space before it, and how the tag ends
  (`>`, `/>`, cut). `cursor::scan_start_tag` (`src/rdfxml/xml/cursor.rs`
  ~:455-503), `expected::scan_tag` (`src/rdfxml/expected.rs` ~:574-637) and
  `owx::expected::attribute` (`src/owx/expected.rs` ~:783-812) are
  deleted; `attr_name_at` (cursor.rs ~:263-300), `end_tags`
  (rdfxml/expected.rs ~:639) and `declarable`/`all_declared`
  (owx/expected.rs ~:718-782) call it.
- The plan counts five copies. Two more are outside this PR:
  `imports::catalog::{tag_end, attributes}` (PR 12) and the rename's
  `attribute_of` (PR 09 reads the scanner; no shared edit).
- `attr_name_at` offers a new name only when white space stands between
  the previous attribute (or the element name) and the cursor (S6-1).

### 2. XML: values and offers (tickets 02 to 04)

- **Typed value.** One helper in `src/features/completion/rdfxml.rs`,
  `pub(super)`, used by `values`/`iris` (~:461-668) and by
  `completion/owx.rs::{iri, full}` (~:265-380): the typed text decoded as
  the scanner decodes a value, cut at the cursor; when it is a relative
  reference, resolved against the base in scope; the offers matched on the
  result, and each offer written as the typed text plus the rest of the
  candidate after the resolved typed text, so a relative reference stays
  relative and no second writer of references is needed. `rdfxml::expected::Expected` (~:40) and the OWL/XML
  `Expected::Iri` carry the base in scope at the cursor; `matcher`
  (~:684) is deleted.
- **RDF/XML offers.** `expected::tag_attrs` (~:442-491) and the attribute
  branch of `at` (~:233-243, ~:313-318) look at the property's content
  (`property_content` ~:375) and apply `makes_a_triple` (~:493) to
  attributes as the element branch does. `completion/rdfxml.rs::fits`
  (~:796-818) and `elements` (~:314-455) use the grammar's own eligibility
  test (`src/rdfxml/grammar.rs` ~:576-588, ~:1363-1369, made
  `pub(crate)`), and add `rdf:li` to a property slot as `rdf:Description`
  is added to a node slot.
- **OWL/XML offers.** The `At::Text` arm of `owx::expected::at`
  (~:212-234) returns `None` unless the run ends at the element's end tag.
  `ontology_attrs` (~:290-295) offers `versionIRI` only with
  `ontologyIRI`, as `src/owx/reader.rs` ~:1774-1782 reads it. `declare`
  (~:670-706) inserts before an entity reference that supplied the last
  `<Prefix>`, and after a comment that follows it on its line.

### 3. OWL Functional (ticket 05)

- `Frame::Ontology` (`src/ofn/expected.rs` ~:240) carries the grammar's
  `Phase` (`src/ofn/grammar.rs` ~:440-465, made `pub(crate)`); `items()`
  (~:294-300) is filtered by it; `restart` (~:305) starts at the phase of
  the statement it restarts from. `Frame::Document` knows whether an
  ontology was opened and whether one follows.
- `at` (~:342-468) returns `None` when the token before the word is a
  `Kind::Bad` that starts with `<` and ends at the word's start.
- `completion/ofn.rs::snippet` (~:222-232) and its caller (~:97-102) find
  the `(` with the Functional lexer's next token, which skips comments.

### 4. The reference at the cursor (ticket 06)

- `src/features/completion.rs` gets one filter, applied in `finish`
  (~:642-682), which every syntax's list goes through: a candidate whose
  IRI is the IRI of the reference that holds the cursor is dropped unless
  the knowledge describes it somewhere else (another statement, another
  source or a bundled vocabulary). `completion/rdfxml.rs::iris` (~:579) and
  `completion/owx.rs::iri` pass the reference; the empty-value case (the
  document base) is the same rule.

### 5. Turtle and TriG (tickets 07 and 08)

- **Gate.** In `complete_in` (`src/features/completion.rs` ~:150-166),
  after the embedded-query dispatch: nothing inside a `Kind::Comment`
  token or at its end on the same line; nothing inside or at the open end
  of an unterminated string (`Fault::UnterminatedString`); in a directive,
  prefix names at the name and the well-known namespace after it, with no
  import edit. The replace range (~:173-203) covers a whole literal with
  its language tag or datatype when the cursor is at its start and the
  items are literals (`apply_ranking` ~:829-841).
- **Slot.** `slot_at` (~:901-943) becomes one forward walk over the tokens
  of the statement that holds the cursor, from the statement's start (the
  end of the previous `.`, directive, `{` or `}`), with a bracket stack
  for `[ ]`, `( )`, `<< >>` and `{ }` and a term count per level. The
  result adds what the arms could not say: `Slot::Datatype` has no
  keywords (~:243-252); a subject slot inside a graph block offers no
  directives. The walk is bounded by the statement, not the file.

### 6. SPARQL (tickets 09 and 10)

- **Edit builder.** `keywords` (`src/sparql/features/completion.rs`
  ~:220-231) keeps a multiword label; when the items are built (~:196-212)
  a keyword whose second word is the next significant token (comments and
  white space skipped) writes only its first word. Embedded queries go
  through the same builder (`src/features/embedded.rs` ~:557-604).
- **Prologue.** With the cursor on the label of a `PREFIX` line the
  prefixed-term branch (~:151-168) does not run; prefix names are offered,
  with no `add_prefix` edit (`src/sparql/features/edits.rs` ~:19-40).
- **Sigil.** The veto on `?` after `)` or `>` stays for the path operator;
  `$` always starts a variable (~:122-136), and `?` does where the slot is
  not a predicate.
- **Slots.** `slot_at` (~:473-537) returns `Slot::Predicate` after `/`,
  `|`, `^`, `!` and after `(` or `|` inside a path's brackets while the
  triple's predicate is open. `context` (~:330-410) offers `PATTERN` only
  after `{`, `.`, `}` or the `)` of a `FILTER` or `BIND`.

## Seams under test

The maintainer confirms these when approving the plan.

1. **LSP `textDocument/completion`** (and `completionItem/resolve`)
   through `test/lsp-client.mjs`: the items, their `textEdit` and
   `additionalTextEdits`.
2. **`features::completion::complete`** and
   **`sparql::features::completion`** (crate-public, in the "Public
   interface" list): the same answer in Rust, for unit tests and the
   oracle.
3. **The readers**, to judge an accepted item: `syntax::parse` and
   `Analysis` for the eight RDF syntaxes, `sparql::Document` for SPARQL.

`rdfxml::expected::at`, `owx::expected::at`, `ofn::expected::at` and
`rdfxml::xml::cursor` are crate-internal seams with tests today; their
tests stay where they assert what the cursor reports to completion, and
new behaviour is tested through seams 1 and 2.

## Testing Decisions

- Each ticket starts with a test made from the audit repro that fails on
  the base commit; the implementer shows it red before the fix. A ticket
  whose test is green on the base reports "not reproduced" and changes no
  code. Repro scripts: `SP/audit2/repro/`, `SP/audit3/repro/` (reports
  A2, A3, S4, S5, S6, S8, A1, A4 of audit 2; S2, S4, S5, S6, S8 of audit 3
  batch 1; T2 of batch 2).
- Prior tests the new ones sit beside:
  - `src/rdfxml/xml/cursor.rs`: `attribute_names_and_end_tags` (~:815).
  - `src/rdfxml/expected.rs`:
    `a_property_with_text_or_property_attributes_takes_no_node_element`
    (~:1145), `existing_rdf_description_in_parse_type_triple_is_not_retyped`
    (~:1225).
  - `src/owx/expected.rs`:
    `a_prefix_is_declared_after_the_others_or_first_in_the_ontology`
    (~:1360), `ontology_children_respect_elements_after_the_cursor`
    (~:1274).
  - `src/features/completion/owx.rs`:
    `an_iri_element_s_text_only_after_its_start_tag` (~:1443).
  - `src/features/completion/rdfxml.rs`: `a_value_with_an_entity_keeps_it`
    (~:1292), `timing_a_long_typed_value_is_cut_once` (~:2353).
  - `src/ofn/expected.rs`: `the_items_of_the_ontology_and_of_the_document`
    (~:777); `src/features/completion/ofn.rs`:
    `with_snippets_a_keyword_is_written_with_its_operands` (~:539).
  - `src/features/completion.rs`: `nothing_is_offered_inside_an_iri`
    (~:1158), `other_strings_get_no_completion` (~:1355),
    `a_literal_completed_in_a_query_keeps_the_string_it_is_in` (~:1282).
  - `src/sparql/features/completion.rs`: `slots_follow_the_triple`
    (~:949), `pattern_keywords_after_nested_groups_and_filters` (~:868),
    `variables_keep_their_sigil_and_skip_the_one_typed` (~:976).
  - Protocol: `test/rdfxml-completion.test.mjs`,
    `test/owx-completion.test.mjs`, `test/ofn-completion.test.mjs`,
    `test/sparql-completion.test.mjs`, `test/trig.test.mjs`,
    `test/shacl-sparql-editor.test.mjs`, `test/prefix-import.test.mjs`.
- **Class-level test** (ticket 11): a new `tests/completion_oracle.rs`.
  For one small valid document per syntax (the RDF syntaxes but JSON-LD,
  which PR 01's sweep covers, and SPARQL query and update: nine kinds) and for each truncation of it, at every byte
  offset: each offered item is accepted with its additional edits. The
  edits do not overlap; the text outside them is byte for byte the same;
  the result has no syntax error that the document with a neutral
  placeholder at the cursor does not have; a term item reads back as its
  `data.iri` at that place; a keyword item lexes as that keyword. The
  chaos test loses its exemption for attribute-name items
  (`xml_completions_keep_the_parse`, `tests/chaos.rs` ~:838-858): such an
  item is checked with a value written in it.
- Expected values in the red tests are literal texts from the repros.

## Budgets (pass or fail)

- `node bench/perf.mjs --only typed-completion`, `--only xml-completion`
  and `--only requests-100k`, and the completion rows of `--only editing`,
  do not move (within the spread the close-out records).
- `timing_completion_in_a_large_functional_document_is_a_fraction_of_its_analysis`
  and `timing_a_long_typed_value_is_cut_once` pass unchanged.
- The Turtle slot walk reads one statement: a new
  `timing_completion_at_the_end_of_a_long_statement_scales_linearly`
  (N and 2N objects in one statement, `t(2N) <= 2.2 * t(N)`), and
  completion in a file of 100,000 short statements costs the same as
  today (`requests-100k`).
- `tests/completion_oracle.rs` runs under 60 s in release mode.

## Decisions this spec depends on

None of the eight open decisions of ROOT-CAUSE-PLAN.md section 6 changes
this PR. D7(c) (project prefixes offered in `.ofn`) touches OWL Functional
completion and belongs to PR 07 (`B1/S5/S5b-5`); ticket 05 here does not
change which prefixes are offered.

## Out of Scope

- JSON-LD completion (key completion, `@context` edits, value objects,
  escapes): PR 01.
- Which terms are candidates and how they rank: the term kind, the
  namespace lookups and `Shortener` are PR 07 (`A1/A3/A3-4`,
  `A1/A3/A3-10`, `A1/A3/A3-13`, `B2/T2/T2-14`, `B1/S5/S5b-5`).
- The catalog's XML scan (`imports::catalog`): PR 12.
- A slot model shared by Turtle and SPARQL completion. Each keeps its own
  table; a shared one is larger than these fixes (follow-up).
- Reader conformance of RDF/XML, OWL/XML and OWL Functional: PR 11.

## Further Notes

- Lock files, ticket waves and the files shared with PRs 07, 08 and 09 are
  in the ticket README.
- The CHANGELOG entry and the `ARCHITECTURE.md` row of `rdfxml::xml` belong
  to the close-out ticket.
- PR 01 puts its JSON-LD completion sweep in `tests/chaos.rs` (its ticket 10). This PR puts the other syntaxes in a new file,
  `tests/completion_oracle.rs` (PR 01's spec names it too), so that
  the PRs of wave C do not all edit `tests/chaos.rs`; the properties are
  the same four, and `tests/chaos.rs` keeps the random half (PR 01's
  sweep and `xml_completions_keep_the_parse`, without its exemption).

## Principles

- **fix-root-causes:** each wrong offer is fixed where the cursor's place
  is decided (the scan, the phase, the slot walk, the edit builder), not
  by filtering the list afterwards; the sibling cases found in grounding
  move with it (every multiword keyword, every reserved name, both XML
  syntaxes for escapes and relative references).
- **subtract-before-you-add:** three start-tag scans, `matcher`, the
  one-token slot arms and the per-syntax "is this me" checks are deleted
  before anything is added.
- **migrate-callers-then-delete-legacy-apis:** ticket 01 moves the three
  callers to the one scan and deletes the copies in the same ticket.
- **model-the-domain:** the OWL Functional cursor holds the grammar's
  `Phase`; the Turtle slot is the state of one walk with a bracket stack,
  so "inside a collection", "inside `<< >>`" and "inside a graph block"
  are states, not special cases.
- **foundational-thinking:** the scan lands first and blocks the XML
  tickets that read it.
- **test-behavior-not-implementation:** tests ask for completion and read
  the document that accepting an item gives; none asserts a slot or a
  frame.
- **encode-lessons-in-structure:** the oracle accepts every item at every
  offset; the chaos exemption that hid S6-1 is removed.
- **type-system-discipline:** `Slot::Datatype` and the graph-interior
  subject are distinct cases the keyword match must handle.
- **explain-the-number:** the bench rows are compared with their spread,
  three runs each, on a quiet machine.
- **sequence-verifiable-units:** XML and OWL Functional, Turtle, and
  SPARQL are three tracks on disjoint files; each ticket is green alone.
- **laziness-protocol:** no shared slot model, no new module; the reader's
  existing tests (`makes_a_triple`, the grammar's eligibility test, the
  `Phase`) are reused in place.

## Audit bugs closed (32 distinct: 0 critical, 2 high, 20 medium, 10 low; 9 merged duplicates)

High: `A1/A2/A2-07`, `B2/T2/T2-19`.
Medium: `A1/A2/A2-09`, `A1/S6/S6-1` (with `A1/A2/A2-08`), `A1/A3/A3-1`
(with `A1/S6/S6-3`, `B1/S6/S6-K2`, `B2/T2/T2-05`), `A1/A3/A3-11`,
`A1/S4/S4-6`, `A1/S6/S6-2`, `B1/S4/S4b-3`, `B2/T2/T2-04`, `B2/T2/T2-16`,
`A1/A3/A3-12` (with `A1/S5/S5-4`), `A1/A3/A3-3` (with `A1/S5/S5-2`),
`B2/T2/T2-17`, `A1/A4/A4-08` (with `A1/S8/S8-4`, `B2/T2/T2-02`),
`B2/T2/T2-12`, `B2/T2/T2-06`, `B1/S8/B4`, `A1/S8/S8-1`, `B2/T2/T2-03`,
`A1/A1/A1-06`, `B1/S2/S2b-4`.
Low: `B1/S6/S6-N4`, `B1/S6/S6-K1`, `B1/S4/S4b-5`, `A1/S6/S6-4`,
`B1/S4/S4b-4` (with `A1/S4/S4-7`), `B1/S5/S5b-2`, `A1/S8/S8-5`, `B1/S8/B5`,
`B2/T2/T2-18`, `B1/S2/S2b-5`.
