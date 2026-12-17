# Audit fix 11: the readers (JSON-LD, RDF/XML, OWL, SPARQL)

Status: tickets 01-18 and the close-out (21) done on
`fix/audit-11-parsers`; ticket 19 closed unbuilt by ticket 18's gate;
ticket 20 is not built and is its own PR after PR 12 (decision D8(a)).
The 31 findings are closed. The duplicate row `A1/S2/S2-9` (ticket 10,
step 2) stays open, and so does issue #217: the x86 keystroke is 15.6 ms
against 10 ms.
The departures from this plan, the follow-ups, the open points, the
checks and the benchmark against `main` are in the tickets README:
[../tickets/audit-fix-11-parsers/](../tickets/audit-fix-11-parsers/README.md).
PR 11 of 12 for the audit of 15 December 2026 (issue #228):
[ROOT-CAUSE-PLAN.md](../audits/2026-12-15/ROOT-CAUSE-PLAN.md) foundation
F10 (old PRs 22, 23 and 24) and issue #217 (the JSON-LD keystroke on x86);
rows in [all-bugs.tsv](../audits/2026-12-15/all-bugs.tsv). Built in PR
wave D beside 10 (`shacl`) and 12 (`imports-and-leftovers`), after PRs 01
to 09. Every finding was read again in the planning tree (`main` 8d0766c5,
with #216, #219, #220, #221 and #227 merged): the 31 are still open there.
Fourteen statements of the plan do not match the code; they are listed
under "Corrections to the plan".

## Problem Statement

turtle-lsp reads four syntaxes besides Turtle: JSON-LD, RDF/XML, OWL
(Functional and OWL/XML) and SPARQL. The audit found 31 defects in these
readers (2 high, 20 medium, 9 low; five more rows are duplicates), and
issue #217 is open on the JSON-LD keystroke time. They have four causes.

1. **One local mistake undoes much more than itself.** A half-typed
   member of one JSON-LD term definition, or one bad term, makes every
   term of the context undefined (S3-11, S3-K2). In OWL Functional a
   keyword with no `(` closes the ontology (S5-1), an axiom before
   `Ontology(` hides the ontology (S5b-1), a prefix name in the header is
   reported three times (S5-3), and a malformed version IRI leaves a
   broken header in the graph (A3-9). An `xml:lang` in error drops a
   typed literal that does not use it (S6-N1). An unused external entity
   is an error, and an unexpanded `&ex;` becomes a made-up subject IRI
   (S4-5). A blank node label makes every SPARQL syntax error read
   "expected <unreported>" (S2b-1); a missing operand is reported one
   token late as "expected ENCODE_FOR_URI" (S2-3).
2. **A reader accepts, or refuses, what its specification does not.**
   Accepted: an ill-formed default language, which then removes every
   string from the graph in silence (A2-16, high); conflicting `@index`
   values (A2-17); `rdf:Description` as an attribute and any attribute on
   `rdf:RDF` (S4-3, S4-4); a bad `PREFIX` after an update separator
   (A1-03); an invalid IRI through a re-bound standard prefix (A3-8);
   `rdf:langString` with no language (S6-N2). Refused: a 126-item list of
   nested `rdf:rest` (S4b-1); a 5 KB entity used 50 times (S4b-6);
   `GROUP BY (?v AS ?alias)` (S2-5); a blank node label on both sides of
   `FILTER EXISTS` (S2b-2); an empty query, as "UPDATE is not supported"
   (S2-6). Dropped: a comment in an XML literal (S4b-2), an inherited
   `its:dir` (S4-2).
3. **Limits and costs that are missing or billed to the wrong place.**
   JSON-LD has no budget for the IRIs it expands: 160 KB of text take
   158 MB (A2-14, high). N scoped contexts cost N² (S3-07). The OWL
   mapper spends the first axiom's IRI budget on declarations (A3-5),
   maps a pairwise axiom's annotation once per pair (A3-7), and cuts
   errors past 10,000 without saying so (A3-6). And #217: a keystroke in
   a 30,000-line JSON-LD file took 17-24 ms on x86 against a 10 ms
   budget; the parse makes 5.5 times Turtle's allocations.
4. **The same decision written several times.** The SPARQL parser is set
   up in five places with three rules for a refused prefix, so `check`
   accepts a query that "Run query" refuses with a raw parser dump
   (S2-8). "Is this a compact IRI" is written ten times in JSON-LD. A
   dropped value's reason is decided in three places, two of them wrong
   (S3-12), and its message parses the wrong text (S3-13).

## Solution

1. **A reader isolates an error at the smallest unit that holds it**: one
   term definition, one item, one literal, one reference. What comes
   after is read. Each recovery fix has a property test over broken
   inputs, so that the class stays closed.
2. **Where a reader departs from its specification, it says so**: an
   error or a warning at the place, and the departure listed in the
   module's table of departures. Where the specification allows the
   input, the reader accepts it. The vendored SPARQL parser is fixed by
   recorded patches.
3. **Every reader charges what it makes to the same kind of budget**, in
   proportion to the text, reports the limit once, and has a scaling test
   per finding. For #217 the order is fixed by decision D8: measure on
   x86 after #219, then cut the JSON reader's string copies only if the
   measurement asks, then consider a `@graph` splice only if that is
   still not enough.
4. **One function per decision**: the SPARQL parser set-up, the
   compact-IRI split, the reason of a dropped value.

## User Stories

1. As a JSON-LD author typing a term definition, I want the terms I already finished to stay defined, so that the file is not covered in "undefined term" while I type.
2. As a JSON-LD author with one wrong term, I want one error at that term and the other terms used.
3. As a JSON-LD author, I want an ill-formed `@language` reported at the tag, so that I learn why my strings are missing from query results.
4. As a JSON-LD author, I want two different `@index` values for one node reported, as other processors report it.
5. As a JSON-LD author, I want a `@type` value that is a term mapped to `null` not called "keyword-like".
6. As a JSON-LD author, I want an invalid-IRI message to name the IRI, not my term's name.
7. As a user opening an untrusted JSON-LD file, I want memory bounded in proportion to the text, with one error when the bound is hit.
8. As a JSON-LD author with thousands of scoped contexts, I want typing to stay fast.
9. As a JSON-LD user on an x86 machine, I want a keystroke in a 30,000-line file within the budget the specification names, or the budget stated honestly.
10. As a maintainer, I want the JSON-LD budget kept by a test that gives the same answer on every machine.
11. As an RDF/XML author, I want `rdf:Description` as an attribute and attributes on `rdf:RDF` reported.
12. As an RDF/XML author, I want a comment inside an XML literal kept, and a processing instruction written in canonical form.
13. As an RDF/XML 1.2 author, I want text to take the inherited `its:dir`, and `its:dir=""` to clear it.
14. As an RDF/XML user with a long list written as nested `rdf:rest`, I want the whole list read.
15. As an RDF/XML user with a licence text in an entity, I want it expanded fifty times in a small file.
16. As an RDF/XML user, I want an unused external entity to be no error, and an unexpanded `&ex;` never to become part of an IRI in my graph.
17. As an OWL Functional author who forgets a `(`, I want one error and every later axiom still read.
18. As an OWL Functional author who pastes an axiom before `Ontology(`, I want the ontology still read.
19. As an OWL Functional author, I want a mistake in the ontology header reported once, and a broken header kept out of the graph.
20. As an OWL Functional author who re-binds `owl:`, I want names written with it checked again.
21. As an OWL/XML author, I want a typed literal under a bad `xml:lang` kept, and `rdf:langString` with `xml:lang` read as a language-tagged string.
22. As an OWL author, I want `"abc"^^rdf:langString` reported, not written into the graph.
23. As an OWL user with many declarations, I want the first axiom mapped, not cut by a budget the declarations spent.
24. As an OWL user with more than 10,000 mapping errors, I want a notice that more exist.
25. As an OWL user, I want a `SameIndividual` over thousands of individuals with an annotation mapped in linear time.
26. As a SPARQL author, I want a missing operand marked where it is missing, with no odd keyword in the message.
27. As a SPARQL author who uses `_:b`, I want the same helpful syntax messages as without it.
28. As a SPARQL author, I want `GROUP BY (?s AS ?g)` accepted.
29. As a SPARQL author, I want `_:b` before and after `FILTER EXISTS { }` accepted as one pattern.
30. As a SPARQL Update author, I want a bad `PREFIX` or `BASE` after `;` reported like one at the top.
31. As a query user, I want an empty query refused as empty, not as "UPDATE".
32. As a user with a bad `prefixes` setting, I want `check` and "Run query" to give the same one readable error.
33. As a maintainer, I want the W3C SPARQL 1.2 evaluation tests to run.
34. As a maintainer, I want a property test that runs the OWL signature check on trees built from broken texts.
35. As a maintainer, I want each vendored-parser change recorded as a patch that `tools/check-vendor.sh` verifies.

## Implementation Decisions

Numbers are ticket numbers. Line ranges are in the ticket files.

### Part 1: seams (tickets 01, 02, 08)

1. **Counted work and the IRI budget (01).** The per-thread allocation
   counter of the lib tests becomes usable by every module's tests. The
   two IRI budget constants move to `syntax` and their two copies go.
2. **Compact-IRI split (02).** One `compact_split` in `jsonld::context`;
   the six exact copies and the three shorter rename forms call it.
8. **SPARQL parser set-up (08).** `sparql::spargebra_input::parser_with`
   returns the parser and the names it refused to bind. It lives in the
   one SPARQL file the `shacl` library may name. Diagnostics, format and
   query move to it here; the two SHACL call sites move in PR 12 after
   the wave is merged. Diagnostics report a refused setting prefix at
   each use; the run refuses through its first-error path and never binds
   a placeholder. An empty text is refused before the update test.

### Part 2: JSON-LD (tickets 03 to 07)

3. **Fault isolation (03).** Half-typed members are skipped in the two
   checks that read members raw. In the document's own context a term
   error is recorded, the term is marked defined-with-error, and the loop
   goes on. An ill-formed default language is a warning at the tag, where
   it is stored (11-A).
4. **Frozen snapshot (04).** `Terms::freeze` before each scoped-context
   validation.
5. **Drop reasons (05).** One helper picks "null term" or "keyword-like";
   the invalid-IRI message reads the expanded IRI from the source index.
6. **IRI budget (06).** The expander charges each new expanded string to
   `text * 16 + 1 MiB` at the cache miss, reports the limit once, and a
   refused value is not a "null term".
7. **Conflicting indexes (07).** The index value and span are kept
   through expansion; RDF conversion compares per (graph, subject).

### Part 3: SPARQL (tickets 09 to 12)

9. **Labels and alias (09).** Two patches of the vendored parser: label
   sets cleared at the start of each pass and saved around `EXISTS`
   groups; `GROUP BY (?v AS ?a)` keeps the alias.
10. **Keyword failures (10).** First the one-line fix in `locate`; then a
   spike of a third patch that makes a keyword fail at its start; it
   lands only if no message gets worse.
11. **Later prologues (11).** The blanked loop reports an entry whose IRI
   did not resolve; a base gets a validity flag.
12. **SPARQL 1.2 evaluation (12).** The runner takes a suite root and
   base per directory; 65 tests in six folders.

### Part 4: RDF/XML (tickets 13, 14)

13. **Grammar (13).** One list of names that are no attributes, read by
   the grammar and by completion's `fixes_object`. `rdf:RDF` refuses its
   attributes (11-B). Comments reach an open XML literal through a
   scanner accessor, not a new event. `its:dir` follows RDF/XML 1.2
   (decision D7(a)).
14. **Limits and entities (14).** The depth limit is a field of the
   scanner: 256 by default, 16,384 for the RDF/XML grammar, with
   triple-term nesting bounded at 128. The entity floor is 1 MiB. A value
   with an unexpanded reference gives no IRI; an external entity is
   reported at its use.

### Part 5: OWL (tickets 15 to 17)

15. **Recovery (15).** The recovery property test first; then the four
   grammar fixes and the one-line cache fix.
16. **Mapper (16).** The declaration pass resets its charge; a per-node
   IRI cache; the error-cap notice through one helper; an oversized role
   map is replaced; a one-entry language cache.
17. **Literals (17).** The taint is set only when the language is used;
   `rdf:langString` with a language is a language-tagged string, without
   one an error (11-C).

### Part 6: issue #217 (tickets 18 to 20)

18. **Measure (18).** x86 medians after #219 with run count and spread;
   a per-stage split in allocations (portable) and time (x86); the gate.
19. **Borrowed strings (19).** If the gate asks: the JSON tree borrows
   strings and keys that have no escape; a tree that outlives its text is
   made owned where it is stored.
20. **`@graph` splice (20).** Only by decision D8(a), after 19's
   numbers; the oracle must compare the source index first.

## Seams under test

The maintainer confirms these when approving the plan.

1. **The CLI**: `check` (syntax and context diagnostics, exit codes) and
   `query` on files of each syntax.
2. **LSP requests** through `test/lsp-client.mjs`: published diagnostics
   and `documentSymbol` for JSON-LD, RDF/XML, OWL and SPARQL documents.
3. **Crate-public functions** whose contract is the behaviour:
   `jsonld::parse` and `jsonld::json::parse`, `jsonld::lint::dropped`,
   `rdfxml::parse` (the grammar tests' helpers), `ofn::parse` and the
   mapping (`ofn::rdf`), `owx::parse`, `sparql::Document::{parse,
   diagnostics}`, `query::run`, `sparql::spargebra_input::parser_with`.
4. **The conformance suites and oracles**: `tests/w3c_jsonld.rs`,
   `rdfxml_w3c_suite` and the oxrdfxml comparisons in
   `src/rdfxml/grammar/tests.rs`, `tests/w3c_sparql.rs`,
   `tests/w3c_sparql_eval.rs`, `tests/ofn_oracle.rs`,
   `tests/owx_oracle.rs`, `tests/jsonld_oracle.rs`, `tests/chaos.rs`.
5. **`tools/check-vendor.sh`** for the vendored parser.
6. **The lib tests' allocation counter** (ticket 01): a measuring device
   of the test binary, used to state budgets that do not depend on the
   machine. It counts what a public call allocates; it reads no private
   state.

## Testing Decisions

- Each ticket with findings starts with a test made from the audit repro
  that fails on the base commit; the implementer shows it red. For a
  scaling finding the red test is the scaling test
  (`t(2N) <= 2.2 * t(N)`, best of three, `t(N)` at least 20 ms, named
  `timing_…`). Tickets 01, 02, 12 and 18 have no finding: 01 and 02 are
  deduplications kept green by existing tests, 12 adds a suite, 18
  measures.
- Then the smallest fix, then one class-level test per ticket: typing a
  context character by character (03); the dropped-value table (05);
  counted bytes at N and 2N (04, 06, 16); `check` and `query` agree over
  the known queries (08); every query cut at every token (10); a later
  prologue checked as a first one (11); every `rdf:` name where the
  syntax refuses it (13); recovered OWL trees fill their signatures (15);
  the language-by-datatype table (17).
- Prior art the new tests sit beside: `src/jsonld/mod.rs`
  (`context_errors_sit_on_the_term_key_once`,
  `what_json_ld_drops_is_recorded`, `expansion_errors_carry_the_w3c_code`,
  `timing_parses_30000_lines_within_4x_of_turtle`);
  `src/jsonld/context/tests.rs`
  (`timing_doubling_nested_contexts_overflow_quickly`,
  `language_and_direction_defaults`); `src/jsonld/lint.rs`
  (`keyword_like_is_reported_and_null_terms_are_not`,
  `dropped_keys_iris_and_tags_at_their_spans`); `src/sparql/tests.rs`
  (`a_syntax_error_marks_the_token_where_the_query_stops_making_sense`,
  `a_blank_node_shared_by_two_data_blocks_is_marked`,
  `declarations_between_many_update_operations`, `known_queries`);
  `src/query/tests.rs` (`select_with_aggregates`, `update_is_unsupported`,
  `syntax_error_has_its_position`); `src/rdfxml/grammar/tests.rs`
  (`withdrawn_rdf_attributes_are_errors`,
  `xml_literals_are_exclusive_canonical_xml`,
  `rdf_12_terms_read_as_oxrdfxml_reads_them`, `oxrdfxml_departures`,
  `nested_entities_keep_their_limits`,
  `timing_entity_expansion_work_is_bounded`,
  `the_iris_a_parse_makes_are_bounded`); `src/ofn/tests.rs`
  (`each_typo_is_one_error_and_the_rest_is_read`,
  `the_document_has_one_ontology_after_its_prefixes`,
  `every_tree_the_grammar_builds_fills_its_signatures`,
  `errors_stop_at_the_limit_and_say_so`,
  `timing_abbreviated_iris_with_a_long_namespace_check_in_linear_time`);
  `src/ofn/rdf_tests.rs` (`an_item_with_an_error_gives_nothing`,
  `a_source_s_iris_are_charged_to_the_iri_budget`);
  `src/owx/annotation_tests.rs`
  (`an_xml_lang_that_is_no_language_tag_is_an_error_at_its_value`);
  `src/owx/timing.rs`; `tests/jsonld_budget.rs`; `test/jsonld.test.mjs`,
  `test/query-cli.test.mjs`, `test/ofn-editor.test.mjs`.
- Tests that pin today's wrong behaviour are changed in the ticket that
  fixes it and named there: `xml_literals_are_exclusive_canonical_xml`
  (the dropped comment), body 1 of
  `rdf_12_terms_read_as_oxrdfxml_reads_them` (the direction),
  `a_literal_with_another_datatype_does_not_use_the_language`
  (`rdf:langString`), the floor and depth values in `limits_hold` and
  three more tests (ticket 14). No test is ignored.
- Guards that stay green: all conformance suites and oracles above, the
  oxrdfxml corpus comparison, the chaos tests, `tests/memory_growth.rs`.

## Budgets (pass or fail)

- Scaling tests at 2.2x per doubling: S3-07, A3-7, the role-map and
  language-cache items of ticket 16, the deep-element scan of ticket 14.
  Counted bytes at 2.2x per doubling: S3-07, A2-14, A3-7.
- A2-14: the IRI bytes a JSON-LD parse keeps are at most
  `text * 16 + 1 MiB`; the audit's 160 KB input peaks under 64 bytes per
  input byte plus 16 MiB of resident memory (158 MB on the base).
- Issue #217: the gate of ticket 18. If ticket 19 is built: the JSON
  reader allocates less than once per key and string, and the JSON-LD
  parse of the 30,000-line document allocates at most 4.0 times the
  Turtle parse (5.5 times on the base). The 10 ms x86 keystroke is a
  pass-or-fail line only for ticket 20, if decision D8(a) has it built.
- `tests/jsonld_budget.rs` passes unchanged in every state of the PR.
- `node bench/perf.mjs`: the keystroke and open rows of every syntax and
  the SPARQL rows do not move outside the run-to-run spread (5
  alternating runs against the base, quiet machine); `--only
  big-file-peak` stays under 64 bytes per input byte.
- `tools/check-vendor.sh` passes with each new patch.
- Every test run stays under 120 s.

## Decisions this spec depends on

- **D7(a)** (RDF/XML follows the 1.2 specification for `its:dir`, away
  from `oxrdfxml`): recommended yes; ticket 13 states the other branch
  (S4-2 closed as by design, one sentence in the module doc).
- **D8(a)** (#217: measure after #219 and after the cheaper change; a
  `@graph` splice only if x86 is still over 10 ms; else state the
  hardware): tickets 18 to 20 follow it exactly. Nothing of the splice
  is built before the two measurements.
- Local choices 11-A to 11-G, in the tickets README. 11-B (error or
  warning on `rdf:RDF` attributes) and 11-C (`rdf:langString`) change
  what users see.

## Corrections to the plan

1. The SPARQL parser is set up in five places, not three; the shared
   function must live in `sparql::spargebra_input`, or `shacl` cannot
   name it (decision 8).
2. "Patch `keyword_text` to fail at its start" is not a change of its
   error value: the parser generator marks such a failure after the
   consumed input. It needs a lookahead rule and a spike; only six lines
   of `locate` can go (decision 10).
3. A vendor patch is four files, not two: the source, a `.patch` file,
   `PATCH.md`, and the `CRATES` row of `tools/check-vendor.sh`
   (decision 9).
4. There is no folder `eval12` with 60 tests: 65 evaluation tests lie in
   six folders of `sparql12`, and the runner is fixed to `sparql11`
   (decision 12).
5. There is no function `classify_compact_iri`: six exact copies and
   four shorter forms (decision 2).
6. A2-14: charging "before interning" does not bound the expansion
   strings; the charge is at expansion (decision 6).
7. S3-K2 is not the same fix as S3-11 (decision 3).
8. #217: borrowed strings remove about a third of the allocations
   (about 33,000), not 60,000 to 70,000; "intern directly in expand" is
   already done by caches (decision 19).
9. "Move `MAX_DEPTH` to triple-term nesting" would remove a cap the
   OWL/XML reader's recursion relies on; the limit becomes per scanner
   (decision 14).
10. "Raise the entity floor to a few MiB": 1 MiB is the sibling floors'
   value and enough (decision 14).
11. "Share `xml:lang` as `Arc<str>`" (RDF/XML): RDF/XML has no such
   cost; the cost is one intern per literal in the shared OWL mapper
   (decision 16). `Mapper::roles` as a `Vec` needs a sort; an oversized
   map is replaced instead.
12. A3-5 is a reset of three fields, not a reordering of the mapping;
   A3-8 is one `retain`, not a new cache key; A3-9 needs no lexer change
   (decisions 15, 16).
13. "W3C RDF/XML 1.2 suite": only the RDF 1.1 RDF/XML tests are
   vendored; no suite decides S4-2.
14. The `ofn::signature::check` guard cannot be a `debug_assert!` (all
   tests are release builds); it is a lib property test (decision 15).

## Principles

- **fix-root-causes:** each recovery bug is fixed where the reader gives
  up too much (the `?` of the term loop, `recover`'s stop rule, the taint
  set before the datatype is read), not where the missing data shows.
- **test-behavior-not-implementation:** tests parse a text and assert
  diagnostics, triples and symbols; budgets are stated on what a public
  call allocates or how its time grows.
- **subtract-before-you-add:** deleted: six compact-IRI copies, three
  inline parser set-ups (two more in PR 12), two copies of the budget
  constants, the repeated attribute list of `fixes_object`,
  `State::Prop::dir`, six lines of `locate` if the spike lands. Ticket 13
  adds an accessor instead of an event kind that nine matches would have
  to handle.
- **foundational-thinking:** the seams (01, 02, 08) and the recovery
  property test (15) come before the fixes that use them.
- **model-the-domain, type-system-discipline:** `parser_with` returns
  the refused names, so each caller must decide what to do with them;
  `Refs::Unexpanded` makes "this value still holds a reference" a state
  the grammar can see; the JSON tree's lifetime (19) lets the compiler
  find every place a tree outlives its text.
- **migrate-callers-then-delete-legacy-apis:** every caller of a replaced
  copy moves in the same ticket, except the two SHACL parser set-ups,
  which are another PR's files in this wave and move in PR 12 ticket 19.
- **explain-the-number:** #217 is measured before it is changed: run
  count, spread, the limiter named from a per-stage split, and what else
  the number could be measuring ruled out (ticket 18). The 4.0x bound of
  ticket 19 is derived from the measured counts.
- **boundary-discipline:** a bad `prefixes` setting is reported where the
  setting meets a query, once, for `check` and the run alike.
- **encode-lessons-in-structure:** the recovery property test, the
  cut-at-every-token test and the `rdf:` name table fail on the next bug
  of the class without a new instruction.
- **build-the-lever:** the shared counter (01) is the tool that makes
  machine-independent budgets possible; ticket 12's runner change makes
  65 tests run that were only files.
- **sequence-verifiable-units:** four lanes with no shared file; inside a
  lane, a chain where each ticket ends green; #217 in three gated steps.
- **laziness-protocol:** one-line fixes where they fully work (A3-8,
  A3-9, S4b-6, S2-3 step 1); the L tickets are gated on a measurement.
- **separate-before-serializing-shared-state:** the three PRs of the
  wave share only the files the tickets README lists, at separate
  functions.

## Out of Scope

- XML, OWL and JSON-LD completion: PR 06 and PR 01. JSON-LD rename and
  the source index: PR 09.
- Reading parameter entities; the RDF 1.2 RDF/XML suite.
- The two SHACL call sites of the parser set-up (PR 12 ticket 19).
- A second parse of the query in `query::parse` (plan P6, no row).
- Replacing the formatter's own Turtle grammar (`features::format::Cst`):
  decision D8(b), deferred.
- The catalog's XML reader and the import loader: PR 12.

## Further Notes

- `tools/check-vendor.sh` downloads the crate; it runs where the network
  is allowed (CI's audit job), not among the tests.
- If ticket 20 is built it lands after PR 12's ticket 17, which edits
  `tests/chaos.rs` and `src/oracle.rs`. PR 12 merges after this PR (its
  ticket 19 waits for this PR's merge), so a built ticket 20 is a PR of its
  own on `main` after PR 12; this PR's close-out records the gate and does
  not wait for it.
- Lock files, lanes and ticket waves are in the tickets README.

## Audit bugs closed (31 distinct: 0 critical, 2 high, 20 medium, 9 low; 5 merged duplicates)

- **Old PR 22, JSON-LD (7):** `A1/A2/A2-14`, `A1/A2/A2-16` (high);
  `A1/S3/S3-07`, `A1/A2/A2-17` (medium); `A1/S3/S3-11` (+dup
  `B1/S3/S3-K2`), `A1/S3/S3-12`, `A1/S3/S3-13` (low). And issue #217.
- **Old PR 23, RDF/XML and OWL (17):** `A1/S4/S4-2`, `A1/S4/S4-3`,
  `A1/S4/S4-4` (+dup `A1/A2/A2-10`), `A1/S4/S4-5`, `B1/S4/S4b-1`,
  `B1/S4/S4b-2`, `A1/S5/S5-1`, `B1/S5/S5b-1`, `A1/A3/A3-9`,
  `A1/A3/A3-8` (+dup `A1/S5/S5-6`), `B1/S6/S6-N1`, `B1/S6/S6-N2` (+dup
  `B1/S5/S5b-4`), `A1/A3/A3-5`, `A1/A3/A3-7` (medium); `B1/S4/S4b-6`,
  `A1/S5/S5-3`, `A1/A3/A3-6` (low).
- **Old PR 24, SPARQL (7):** `A1/S2/S2-3` (+dup `A1/S2/S2-9`),
  `A1/S2/S2-5`, `B1/S2/S2b-2`, `A1/A1/A1-03` (medium); `B1/S2/S2b-1`,
  `A1/S2/S2-6`, `A1/S2/S2-8` (low).
