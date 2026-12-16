# Audit fix 10: SHACL

Status: tickets 01-23 and the close-out (24) done on `fix/audit-10-shacl`,
with the fixes of the review of the whole PR; all 43 findings closed. User
story 15 is only partly met: the shared shapes are compiled once, but a
recursive or SPARQL shape is still validated again for each dataset (N
focus nodes and N datasets cost N x N, as on the base). Three timing tests
(tickets 04, 06 and 23) need one run on a quiet machine; at load 4 the
test of 04 failed 2 runs of 19. Tickets,
departures, follow-ups, open points and validation:
[../tickets/audit-fix-10-shacl/](../tickets/audit-fix-10-shacl/README.md).
PR 10 of 12 for the audit of 15 December 2026 (issue #228):
[ROOT-CAUSE-PLAN.md](../audits/2026-12-15/ROOT-CAUSE-PLAN.md) foundation F9
(old PRs 20 and 21); rows in
[all-bugs.tsv](../audits/2026-12-15/all-bugs.tsv). Built in PR wave D beside
11 (`parsers`) and 12 (`imports-and-leftovers`), after PRs 01 to 09. Every
finding was read again in the planning tree (`main` 8d0766c5, with #216,
#219, #220, #221 and #227 merged): the 43 are still open there. Eleven
statements of the plan do not match the code; they are listed under
"Corrections to the plan" and the decisions below use the corrected form.

## Problem Statement

A SHACL user asks one question: "does my data conform, and if not, where?"
The audit found 43 defects in the answer (1 high, 28 medium, 14 low; two
more rows are duplicates). They have five causes.

1. **A shape the validator cannot read is dropped, or read as another
   shape, without a word.** `sh:maxCount -0` and a count past 2^64 disable
   the constraint (A4-11). `sh:in "a"` (not a list) makes every value a
   violation, and `sh:nodeKind sh:NodeShape`, `sh:datatype "xsd:integer"`
   or `sh:closed "true"` vanish (B1-S7-2, B1-S7-3). A one-member, cyclic or
   two-operator path gives a data violation (A4-03). A SPARQL target type
   selects nothing (S7-14), a computed target is dropped (A4-10), a string
   `"true"` in `?failure` hides a violation (A4-04), a computed `?value` is
   lost (B1-S7-7). XSD class subtraction in `sh:pattern` is read as another
   pattern (S7-8).
2. **The same graph gives different answers.** A recursive shape's result
   depends on the order of the shapes (S7-1). A custom component checks
   only the first value of its parameter, by triple order (A4-01). A Core
   component that `shacl.ttl` declares with a validator reports twice
   (S7-2). Shape typing ignores `rdfs:subClassOf` (A4-02) and gives an
   untyped class an implicit target (S7-3). An IRI in the validator's
   private namespace changes ordinary query answers (A1-01). Dates past
   year 2.5e16, fractions past a nanosecond, `24:00:00` and `PT1.S` compare
   or parse wrongly (S7-16, A4-18, A4-19, B1-S7-9).
3. **Work repeats.** Cyclic data under a recursive shape spends the whole
   step budget, and a large valid workspace spends it on linear work; the
   shapes after that are not validated (B1-S7-1, B1-S7-5). Each dataset
   file compiles all shapes again and asks every shared document for
   shapes again (S7-12, S7-11). Qualified siblings are rebuilt per child
   (A4-12). Completion and the shape lint rescan a statement or a file per
   property shape (T2-13, b2-T5-7), and highlighting embedded queries is
   quadratic in their prefix nodes (b2-T4-6).
4. **The editor's shape features do not read shapes as the validator
   does.** Completion ranks a deactivated shape's property as required
   (T2-08) and loses a sequence path on a named property shape (T2-09).
   The lint calls a property shape with its path in another file a node
   shape (S7-7), and finds a subquery by counting the word SELECT (S7-6).
   `$PATH` is replaced inside strings and `?PATH` is not replaced (S7-4).
   An embedded query's hover uses the file's prefix over the declared one
   (A1-08).
5. **The report is not honest about what was checked, or not readable.**
   The Toolbox says "conforms" when a shape was skipped (b2-T10-1, high).
   `check` never reports reasoning findings (S10b-3), ignores
   `lint.ignore` for a context file (b2-T5-2), and passes a violation on a
   literal focus node (S7-13). A warnings-only document gains an error
   note (b2-T5-6). Messages write `"1"^^xsd:decimal` as `1`, Thai text
   with Rust escapes, full IRIs for JSON-LD, and no `sh:message` of the
   shape or the component (S7-10, B1-S7-4, B1-S7-8, S7-5, B1-S7-6).

## Solution

1. **Every parameter is read into one of three outcomes: a constraint,
   "nothing to check", or a failure the user sees.** The compiler's
   `match` returns that, so a new parameter cannot be dropped without a
   decision. Lists and paths are read strictly; SPARQL rows and targets
   that cannot be used are counted and reported.
2. **The validator's answer depends on the graph only.** A cached answer
   that rested on an assumption is withdrawn when the assumption fails.
   Components run once per value. Shape typing follows
   `rdf:type/rdfs:subClassOf*` in the three places that ask. XSD values
   compare exactly.
3. **Work is done once.** Unknown answers are remembered for one root
   focus node; the step allowance is per root focus node; the shared
   shapes are compiled once per run; sibling sets, shape paths, path
   subjects and prefix declarations are read through an index that is
   built once.
4. **The editor features read the shape model and the lexer's tokens**,
   not a second scan of the text.
5. **Every surface shows "incomplete" as incomplete**, and one writer
   prints a literal as Turtle reads it.

## User Stories

1. As a SHACL author, I want `sh:maxCount -0` to mean zero, so that a valid integer never turns a constraint off.
2. As a SHACL author, I want a count that is not an integer reported as a failure on its triple, so that I see my mistake.
3. As a SHACL author, I want `sh:in`, `sh:languageIn`, `sh:or`, `sh:xone` or `sh:ignoredProperties` with a value that is not a list reported as a failure, so that my data does not get false violations.
4. As a SHACL author, I want a parameter of the wrong kind (`sh:nodeKind sh:NodeShape`, `sh:datatype "xsd:integer"`, `sh:closed "true"`) reported, so that the constraint does not vanish.
5. As a SHACL author, I want a path with one list member, a list that does not end, or two operators reported as an invalid path, so that it is not checked as another path.
6. As a SHACL author who subclasses `sh:NodeShape`, I want my typed classes to get their implicit class target.
7. As a data owner, I want an `owl:Class` that only has an explicit target not to validate its instances, so that results match the SHACL rules.
8. As a user of `shacl.ttl` or DASH in the workspace, I want each Core violation once, so that the list is not doubled and no query runs per value.
9. As an author of a custom component, I want every value of its parameter checked, so that the result does not depend on triple order.
10. As an author of a custom component or a SPARQL constraint, I want the message of the shape, the validator or the component used, so that results say what I wrote.
11. As a user of recursive shapes, I want the same results whatever the order of the shapes in the file.
12. As a user with cyclic data (a social graph) under a recursive shape, I want validation to finish and the shapes after it validated.
13. As a user with a million valid nodes, I want validation not to stop at a step count.
14. As a user whose one shape is too expensive, I want only that shape cut, with a message, and the others validated.
15. As a CLI user with thousands of dataset files, I want the run time to grow with the files, not with files times shapes.
16. As a user of qualified value shapes, I want thousands of disjoint siblings compiled quickly.
17. As a data owner, I want a violation on a literal focus node shown on the literal in my data file, so that `check data.ttl` fails.
18. As an editor user, I want completion not to call a property "required" by a deactivated shape.
19. As an editor user, I want completion along a sequence path also when the property shape has its own statement, and fast with thousands of property shapes.
20. As a shape author who splits a shape over two files, I want no "this is a node shape" warning for a property shape whose path is in the other file.
21. As a shape author with thousands of property shapes, I want the shape lint to stay fast.
22. As a CLI user checking one file, I want `lint.ignore` to hold for the files read as context, so that `check data.ttl` and `check .` agree.
23. As a CLI user with `reasoning.diagnostics` on, I want `check` to report what the editor reports, and `--select turbowl/…` accepted.
24. As a CLI user, I want a reasoning run that was skipped shown as a warning that no severity filter hides, as a skipped SHACL run is, so that CI does not pass in silence.
25. As an editor user with 1,001 warnings, I want the "more" note to be a warning that says how many are hidden.
26. As a Toolbox user, I want the SHACL tab to say "Incomplete" and list the reason when a shape could not be checked, so that I never read "conforms" for an unchecked shape.
27. As a reader of a result message, I want a literal written as Turtle would read it, and text in my script unescaped.
28. As a JSON-LD user, I want SHACL messages to use the prefixes my file uses.
29. As a SHACL-SPARQL author, I want `?PATH` replaced like `$PATH`, and neither replaced inside a string or a comment.
30. As a SHACL-SPARQL author, I want the "subquery drops $this" warning on the subquery that drops it.
31. As a SHACL-SPARQL author, I want a string `"true"` in `?failure` not to hide my violation.
32. As a SHACL-SPARQL author, I want a computed `?value` shown in the message, and two results with different values kept apart.
33. As a SHACL-SPARQL author, I want a target that selects nodes outside the data graph, or that has no query, reported, so that I know nothing was validated.
34. As a SHACL-SPARQL author, I want hover and colour in an embedded query to use the prefixes I declared, before the file's.
35. As a user with thousands of embedded queries, I want highlighting to stay fast.
36. As a query user, I want an IRI that starts with `urn:x-shacl:blank:` treated as an ordinary IRI.
37. As a SHACL user, I want dates far in the future, fractions past a nanosecond and `24:00:00` compared exactly, and `PT1.S` refused.
38. As a SHACL user, I want `[a-z-[aeiou]]` in `sh:pattern` to mean what XSD says.
39. As a maintainer, I want a table test that fails when a new SHACL parameter has no "malformed value" row.
40. As a maintainer, I want the order-independence and the check-and-editor agreement kept by tests, so that the class stays closed.

## Implementation Decisions

Numbers are ticket numbers. Line ranges are in the ticket files.

### Part 1: the compiler says what it could not read (tickets 01 to 04, 22)

1. **Parameters (01).** The `match` of `Compiler::build` yields
   `Result<Option<Constraint>, String>`. An error goes once to the
   existing `Shape::left_out` as a `FailureKind::Constraint` on the
   parameter triple; the shape is incomplete, as for a pattern that does
   not compile today. Counts are read as `xsd:integer` with the integer
   reader `shacl::literal` already has. A strict list reader in
   `shacl::model` returns "not a list" apart from "empty"; the lenient
   reader stays for shape discovery. A path needs a closed list of two or
   more members and exactly one operator, else it is the existing
   `Path::Invalid`. `Failure` stays in `shacl::validate`; the model gets no
   failure type.
2. **Shape typing (02).** One function gives the subclasses of a class;
   discovery, the typed flags, the roots and the component discovery use
   it. The implicit class target needs the shape typed and a class.
3. **Components (03).** Components in the `sh:` namespace are skipped. A
   one-parameter component gets a check per distinct value. One helper
   picks messages; decision 10-A sets the order.
4. **Qualified siblings (04).** One sibling list per parent, shared by its
   children; the evaluation skips the shape itself.
22. **Patterns (22).** XSD class syntax is translated to the `regex`
   crate's in the loop that already tracks class depth (10-E).

### Part 2: the run (tickets 05 to 07)

5. **Recursion (05).** `Run` keeps a provisional log of cached answers
   that used a recursion assumption, and withdraws them when the assumed
   frame does not conform. `Run` also keeps, for one root focus node, the
   pairs whose answer was unknown. Three pinned tests change their
   assertions because the exponential case they used becomes linear.
6. **Budget (06).** Shape checks draw on an allowance per root focus
   node; using it up cuts that root shape for that focus node and the run
   goes on (10-B). The constraint table test records the linear kinds as
   "polled", not "charged".
7. **Compile once (07).** `compile(graph) -> Compiled` is cut out of
   `report_known`; the per-run shared state holds one. An overlay reuses
   it unless it adds a shape triple, and "adds a shape triple" also
   counts a triple whose object is an `sh:` IRI. `validate_report` keeps
   its public signature.

### Part 3: where a result is shown and how it reads (tickets 08, 15, 16, 19)

8. **Literal focus (08).** A literal focus node is placed on the first
   workspace data triple that has it as object, as a blank node is.
15. **Literal writer (15).** `syntax::strings::literal` is the one writer
   of a literal in Turtle form; SHACL messages, query rendering and
   completion use it and their copies go.
16. **JSON-LD prefixes (16).** SHACL messages shorten IRIs with
   `curation::prefixes_of`.
19. **SPARQL rows and targets (19).** `?failure` needs the boolean
   datatype. A computed `?value` is kept on the result in an added field
   and written with decision 15's writer. A target outside the graph, or
   without a query, is a failure (10-C).

### Part 4: the editor reads the model and the tokens (tickets 09, 10, 17, 20)

9. **Shape facts (09).** The completion index stores a property shape's
   path as its list of IRIs, read by subject, and leaves deactivated
   shapes out. The request-time statement scan is deleted.
10. **Shape lint (10).** One per-document set of subjects that have
   `sh:path`; both arms ask it. `shacl-misplaced` waits for the index
   (10-F).
17. **Tokens (17).** `$PATH` is replaced on variable tokens, before the
   parse. The subquery lint reads `SELECT` keyword tokens. Four text
   scanners are deleted.
20. **Embedded prefixes (20).** The Turtle scope at the literal first,
   then the SHACL declarations; declarations are found through the
   by-subject index that exists.

### Part 5: honest status (tickets 11 to 14, 18, 21)

11. **Context files (11).** One predicate `diagnose::shown` filters a
   diagnostic by the settings; the composer and the context route call it.
12. **Reasoning in `check` (12).** `batch::Input` gets a reasoning step
   beside its SHACL step (decision D3(a)); a skipped run is a warning that is
   never hidden, as `shacl-skipped` is. The project-prefix loop of the server becomes a helper
   both call. `--select` accepts `turbowl/` codes (10-D).
13. **Cap note (13).** The note's severity is the most severe hidden one.
14. **Toolbox (14).** One exported status function: with a violation
   "does not conform", with any of the four "not checked" codes
   "incomplete", else "conforms".
18. **Blank alias (18).** The alias is a flag of the dataset index that
   only the SHACL run sets.
21. **XSD values (21).** Day counts in `i128`; the fraction digits past
   the ninth are kept for ties; `24:00:00` is midnight for `xsd:time`; a
   duration fraction needs digits on both sides.

## Seams under test

The maintainer confirms these when approving the plan.

1. **The CLI**: `check` (text and `--format json`, `--select`, a subset
   of files, a dataset file, exit codes), `codes`.
2. **LSP requests** through `test/lsp-client.mjs`: published diagnostics
   (SHACL results, the shape lints, the cap note), `completion`, `hover`
   and `semanticTokens` in an embedded query.
3. **Crate-public functions** whose contract is the behaviour:
   `shacl::validate::validate_report` (the unit tests' `results`,
   `bounded`, `report` helpers call it), `shacl::literal::{compare,
   well_formed}`, `features::shacl_validate::run`,
   `features::shacl_lint::lint`, `features::completion::ranking::{predicates_for,
   objects_for}`, `features::embedded::{hover, semantic_tokens}`,
   `query::run`, `syntax::strings::literal`, `batch::analyse`.
4. **The browser Toolbox page** through `web/test/browser.test.mjs`, and
   the browser engine through `web/test/engine.test.mjs`.
5. **The W3C SHACL suite** (`tests/w3c_shacl.rs`).

No test reads a private field. The work counters the grounding proposed
(`cfg(test)` counters in `has_shapes` and `build_pending`) are not used:
the scaling tests measure the public call.

## Testing Decisions

- Each ticket starts with a test made from the audit repro that fails on
  the base commit; the implementer shows it red. For a scaling finding the
  red test is the scaling test (`t(2N) <= 2.2 * t(N)`, best of three,
  `t(N)` at least 20 ms, named `timing_…`). A ticket that cannot make its
  test fail reports the finding as not reproduced and does not fix it.
- Then the smallest fix at the cause, then one class-level test per
  ticket (named in the ticket). Ticket 23 holds the four that span
  tickets: statement-order shuffle, `check`-and-editor agreement with
  settings, one message in three syntaxes, one cost test over the whole
  run.
- Prior art the new tests sit beside:
  `src/shacl/validate/tests.rs` (`a_pattern_that_does_not_compile_is_a_failure`,
  `owl_class_is_an_implicit_target`, `sparql_target`,
  `sparql_constraint_with_message_template`,
  `the_depth_limit_is_reported_and_never_cached`,
  `results_before_the_step_budget_ran_out_are_kept`,
  `every_constraint_loop_is_metered`,
  `timing_equals_over_large_value_sets_is_linear`, `pattern_flags`);
  `src/shacl/model.rs` (`a_cyclic_or_too_large_path_is_invalid`);
  `src/shacl/literal.rs` (`ordering`, `lexical_forms`);
  `src/features/shacl_validate.rs`
  (`violation_on_the_triple_with_related_shape`,
  `severity_paths_and_skips`,
  `jsonld_results_on_the_key_value_id_or_brace`,
  `two_hundred_datasets_index_no_more_than_their_own_triples`,
  `a_dataset_shows_only_the_results_its_data_changes`);
  `src/features/shacl_lint.rs`
  (`a_misplaced_parameter_written_two_times_is_marked_twice`);
  `src/features/embedded.rs` (`timing_semantic_tokens_of_a_long_query`);
  `src/features/completion/ranking.rs`
  (`sh_in_literals_are_deduplicated_once_each`); `src/knowledge/tests.rs`
  (`the_builder_finds_the_shapes_of_the_model_that_target_classes`);
  `src/query/tests.rs` (`ask_true_and_false`);
  `tests/diagnostics_agree.rs`
  (`an_open_document_has_the_diagnostics_check_reports`); `tests/w3c_shacl.rs`;
  `test/cli.test.mjs`, `test/shacl-validate.test.mjs`,
  `test/shacl-lint.test.mjs`, `test/shacl-sparql.test.mjs`,
  `test/shacl-sparql-lint.test.mjs`, `test/shacl-sparql-editor.test.mjs`,
  `test/completion-ranking.test.mjs`, `test/lsp.test.mjs`,
  `web/test/browser.test.mjs`.
- Guards that stay green: the W3C SHACL Core and SPARQL suites, the chaos
  tests, `tests/memory_growth.rs`, the SHACL cost tests beside the dataset
  tests.
- Three tests that pin today's behaviour are rewritten in ticket 05 and
  two expected texts in ticket 13; each is named in its ticket. No test is
  ignored.

## Budgets (pass or fail)

- Each scaling finding has its `timing_` test at 2.2x per doubling:
  A4-12, B1-S7-5, S7-11 with S7-12, T2-13, b2-T5-7, b2-T4-6, and the cost
  test of ticket 23. B1-S7-1 is closed by a behaviour test (600 cyclic
  persons validate under the default budget).
- The audit's 1,000,000 nodes by 45 property shapes validate with no
  "steps" failure (run by hand once, recorded in the tickets README).
- `node bench/perf.mjs`: the scenarios `editing`, `check-cli`, `shacl`,
  `trig-shacl`, `typed-completion` and `requests-100k` (its rows
  `embedded-completion-100k` and `hover-100k`) do not move outside the
  run-to-run spread (5 alternating runs against the base,
  quiet machine); `--only big-file-peak` stays under 64 bytes per input
  byte.
- `check` with reasoning off costs what it costs on the base (ticket 12
  adds no work unless the settings ask).
- Every test run stays under 120 s.

## Decisions this spec depends on

- **D3(a)** (CLI `check` runs reasoning): recommended yes; ticket 12 is
  written for it and states the other branch (documents only).
- **D4** (`shacl.maxTriples: 0` means no limit; PR 04): no ticket here
  depends on the answer; the tests use `1`.
- Local choices 10-A to 10-G, in the tickets README. 10-A (message
  order) and 10-B (budget rule) change what users see and need the
  maintainer's word.
- turbowl#22: not needed.

## Corrections to the plan

1. `Failure` lives in `src/shacl/validate.rs`, not in the model; the
   model keeps `Path::Invalid` (decision 1).
2. "Skip a component whose parameters are all Core" cannot use
   `vocab::PARAMS` (it lacks the qualified and SPARQL parameters); the
   `sh:` namespace test is used (decision 3).
3. `Graph::list` is public and used by the W3C test; the strict reader is
   a new function of the model (decision 1).
4. An "assumed" counter alone caches nothing in a cyclic valid graph; a
   provisional log is used (decision 5).
5. "Bill only super-linear work" is unsafe (recursion through
   `sh:property` has known, uncached answers; the CLI has no cancel); an
   allowance per root focus node is used (decision 6).
6. `Added::shapes` exists but misses a dataset that types a new node as a
   shape; it is widened before the reuse (decision 7).
7. `DiagnosticInputs::new` already exists; the fault of b2-T5-2 is a
   second route with no filter (decision 11).
8. The blank-alias fix does not edit `src/query/mod.rs` (decision 18).
9. The plan's `sh:message` order is the reverse of SHACL 2.1.5 and of the
   code (10-A).
10. The tokens `prepare` has are those of the text after the
   replacement; the fix tokenizes first. A subquery cannot be reported in
   text order from the algebra; the lint reads tokens (decision 17).
11. `syntax::strings` has no literal writer today; one of the two copies
   moves there (decision 15). The by-subject index of `embedded.rs`
   exists; only one function ignores it (decision 20). Checked `i128`
   arithmetic is not needed (decision 21). turbowl#22 is not a
   prerequisite.

## Principles

- **fix-root-causes:** the cause of the silent drops is an `Option` that
  means both "nothing to check" and "could not read"; the fix is at that
  type, and the table test covers every parameter, not the eight the
  audit named.
- **test-behavior-not-implementation:** tests call `validate_report`,
  `run`, the CLI or a request, and assert results, failures, messages and
  exit codes; the proposed work counters are replaced by scaling tests.
- **subtract-before-you-add:** deleted: the special case in the `Pattern`
  arm, the inline subclass walk, the per-child sibling lists,
  `constraint_path`'s scan, two literal writers and their helpers, four
  text scanners of the SPARQL lint, `replace_path`'s search, two full
  scans in `declarations_in`.
- **foundational-thinking, model-the-domain:** the three-outcome
  parameter result (01), the provisional log and the per-root memo (05),
  `Compiled` (07), the path as a list of IRIs (09) are data shapes that
  make the later code short; each is the first ticket of its lane.
- **type-system-discipline:** `Result<Option<C>, String>` makes "dropped
  without a reason" not expressible; the added computed-value field keeps
  the public `value` type.
- **migrate-callers-then-delete-legacy-apis:** every caller of the two
  literal writers, of `constraint_path` and of `path_elsewhere` moves in
  the ticket that replaces it.
- **sequence-verifiable-units:** three lanes in `validate.rs`, each a
  chain of tickets that ends green; the red test, then the fix, then the
  class test.
- **boundary-discipline:** the settings filter is applied where a
  diagnostic leaves `batch` for the CLI, in one predicate.
- **explain-the-number:** each timing test states N, the ratio and the
  base ratio from the audit; the bench comparison keeps its run count and
  spread.
- **encode-lessons-in-structure:** the malformed-parameter table and the
  constraint meter table fail when a new parameter or constraint has no
  row.
- **separate-before-serializing-shared-state:** tickets own functions or
  hunks (tickets README); the three PRs of the wave share only the files
  listed there.
- **laziness-protocol:** the first option that fully works is taken:
  existing `left_out`, `literal::integer`, `Scope::at`, `prefixes_of`,
  `embedded::Index`, the `Term::Blank` placement; deeper changes are
  follow-ups.

## Out of Scope

- Validating a SPARQL target node that is not in the data graph;
  SHACL-AF target types; a component with several multi-valued
  parameters (follow-ups).
- `Run::instances` subclass cache and an index for `Placer::described`
  (plan P3 notes without an audit row).
- The `vocab.tsv` datatype kind (`S7-15`): PR 07.
- Stored SHACL results that follow edits, `worker::Latest`: PR 04.
- `check --fix` filters and the fix round: PR 08.
- The SPARQL parser set-up shared with `shacl::sparql`: PR 11 builds it,
  PR 12 moves the two SHACL call sites after both are merged.
- Exit 2 for skipped SHACL: unchanged.

## Further Notes

- The two SHACL lints that could also report malformed parameters
  statically (counts, lists) are optional in ticket 01: the validator's
  failure already reaches the editor and `check`.
- Lock files, lanes and ticket waves are in the tickets README.
- The CHANGELOG lines and the README and ARCHITECTURE edits belong to the
  close-out ticket.

## Audit bugs closed (43 distinct: 0 critical, 1 high, 28 medium, 14 low; 2 merged duplicates)

- **Old PR 20 (25):** `B2/T10/b2-T10-1` (high); `A1/S7/S7-2`,
  `A1/S7/S7-3`, `A1/A4/A4-01`, `A1/A4/A4-02`, `A1/A4/A4-03`,
  `A1/A4/A4-11` (+dup `A1/S7/S7-9`), `B1/S7/B1-S7-2`, `A1/S7/S7-1`,
  `A1/A4/A4-12`, `B1/S7/B1-S7-1`, `B1/S7/B1-S7-5`, `B2/T2/T2-08`,
  `B2/T2/T2-09`, `B2/T2/T2-13`, `B2/T5/b2-T5-7`, `A1/S7/S7-13`,
  `B1/S10/S10b-3`, `B2/T5/b2-T5-2`, `B2/T5/b2-T5-6` (medium);
  `B1/S7/B1-S7-3`, `A1/S7/S7-14`, `A1/S7/S7-11`, `A1/S7/S7-12`,
  `A1/S7/S7-7` (low).
- **Old PR 21 (18):** `A1/S7/S7-4` (+dup `A1/A4/A4-09`), `A1/A1/A1-01`,
  `A1/A1/A1-08`, `A1/A4/A4-04`, `A1/A4/A4-10`, `B2/T4/b2-T4-6`,
  `A1/A4/A4-18`, `A1/A4/A4-19`, `A1/S7/S7-8` (medium); `A1/S7/S7-5`,
  `A1/S7/S7-6`, `B1/S7/B1-S7-6`, `B1/S7/B1-S7-7`, `A1/S7/S7-16`,
  `B1/S7/B1-S7-9`, `A1/S7/S7-10`, `B1/S7/B1-S7-4`, `B1/S7/B1-S7-8` (low).
