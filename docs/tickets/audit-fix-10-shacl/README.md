# Tickets: audit fix 10, SHACL

Spec: [docs/specs/audit-fix-10-shacl.md](../../specs/audit-fix-10-shacl.md).
Findings: [all-bugs.tsv](../../audits/2026-12-15/all-bugs.tsv), by
`audit/report/id`; plan: [ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md)
F9 (old PRs 20 and 21). Lock files in **bold**. Integration branch:
`fix/audit-10-shacl`, built in PR wave D beside 11 (`parsers`) and 12
(`imports-and-leftovers`), after waves A to C (PRs 01 to 09) are merged.
Line numbers (`~:N`) are those of the planning tree (`main` 8d0766c5); the
earlier waves move some of them.

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [A malformed shape parameter is a failure](01-malformed-parameters.md) | `A1/A4/A4-11` (+dup `A1/S7/S7-9`), `B1/S7/B1-S7-2`, `B1/S7/B1-S7-3`, `A1/A4/A4-03` | done | — | **`src/shacl/validate.rs`** (`number` ~:530, `Compiler::build` ~:645-726), `src/shacl/model.rs` (~:221-324), **`src/shacl/literal.rs`** (one visibility), **`src/shacl/validate/tests.rs`** |
| 02 | [A shape is a SHACL instance of its shape class](02-shape-typing.md) | `A1/A4/A4-02`, `A1/S7/S7-3` | done | 01 (lock) | `src/shacl/model.rs` (`Shapes::new`), **`src/shacl/validate.rs`** (`components` ~:297-305, `focus_nodes` ~:1853, `roots` ~:1961-1992), **`src/shacl/validate/tests.rs`** |
| 03 | [Custom components: Core skipped, every value checked, messages inherited](03-custom-components.md) | `A1/S7/S7-2`, `A1/A4/A4-01`, `B1/S7/B1-S7-6`, `A1/S7/S7-5` | done | 02 (lock) | **`src/shacl/validate.rs`** (`Component` ~:212-219, `components` ~:290-330, `sparql_constraint` ~:737-761, `component_uses` ~:763-845), **`src/shacl/validate/tests.rs`**, `tests/w3c_shacl.rs` |
| 04 | [Qualified sibling shapes are found once per parent](04-qualified-siblings.md) | `A1/A4/A4-12` | done | 01 (lock) | **`src/shacl/validate.rs`** (`Compiler` ~:537-548, `qualified` ~:847-891, ~:1500), **`src/shacl/validate/tests.rs`** |
| 05 | [A recursive shape gives one answer, in linear work](05-recursion.md) | `A1/S7/S7-1`, `B1/S7/B1-S7-1` | done | — | **`src/shacl/validate.rs`** (`Run` ~:940-985, `conforms` ~:1184-1204, `check` ~:1264-1323, root loop ~:2211), **`src/shacl/validate/tests.rs`** |
| 06 | [A large valid workspace is not cut by the step budget](06-step-budget.md) | `B1/S7/B1-S7-5` | done | 05 | **`src/shacl/validate.rs`** (`check` ~:1274-1280, `Budget` ~:894-915, root loop ~:2186-2229), `src/shacl/validate/meter.rs`, **`src/shacl/validate/tests.rs`** |
| 07 | [The shared shapes are compiled once for all datasets](07-compiled-shapes.md) | `A1/S7/S7-11`, `A1/S7/S7-12` | done | 03, 04, 06, 18 (lock) | **`src/shacl/validate.rs`** (`report_known` ~:2098-2160, `validate_dataset` ~:2064-2083), `src/shacl/validate/scope.rs`, **`src/features/shacl_validate.rs`** (`Shared`, `validate_unit` ~:424-536), **`src/shacl/validate/tests.rs`** |
| 08 | [A result on a literal focus node is shown in the data file](08-literal-focus.md) | `A1/S7/S7-13` | done | — | **`src/features/shacl_validate.rs`** (`Placer::described` ~:866-892), **`test/cli.test.mjs`** |
| 09 | [Completion reads shapes as the validator does](09-shape-facts.md) | `B2/T2/T2-08`, `B2/T2/T2-09`, `B2/T2/T2-13` | done | — | `src/knowledge/facts.rs` (~:47-58, ~:587-717), **`src/features/completion/ranking.rs`** (~:161-246, ~:729-767), `src/knowledge/tests.rs`, `test/completion-ranking.test.mjs` |
| 10 | [The shape lint knows a path in another file, and reads each file once](10-shape-lint-paths.md) | `A1/S7/S7-7`, `B2/T5/b2-T5-7` | done | — | **`src/features/shacl_lint.rs`** (~:28-36, ~:60-65, ~:154-179, ~:317-329), `test/shacl-lint.test.mjs` |
| 11 | [`check` of some files applies the settings to context files](11-context-file-filter.md) | `B2/T5/b2-T5-2` | done | — | `src/diagnose.rs` (`compose` ~:98-139), **`src/batch.rs`** (`analyse_in` ~:278-292), **`test/cli.test.mjs`**, **`tests/diagnostics_agree.rs`** |
| 12 | [`check` reports the reasoning findings the editor shows](12-check-reasoning.md) | `B1/S10/S10b-3` | done | 11 (lock) | **`src/batch.rs`** (~:274, ~:293-297, ~:648-690), `src/reasoning/mod.rs`, `src/reasoning/worker.rs`, `src/server.rs` (`reason` ~:1962-1990), `src/cli/output.rs` (~:365-546), `src/cli/check.rs` (~:122-133), **`test/cli.test.mjs`**, **`tests/diagnostics_agree.rs`**, `test/cli-codes.test.mjs` |
| 13 | [The "more problems" note takes the severity of what it hides](13-cap-note-severity.md) | `B2/T5/b2-T5-6` | done | — | `src/features/diagnostics.rs` (`syntax_errors` ~:574-624), `src/owx/mod.rs` (a test text), `test/lsp.test.mjs` |
| 14 | [The Toolbox SHACL tab says "Incomplete"](14-toolbox-incomplete.md) | `B2/T10/b2-T10-1` | done | — | `web/app/app.js` (~:355-391, ~:523-551), `web/test/browser.test.mjs`, `web/test/engine.test.mjs` |
| 15 | [One writer for a literal in Turtle form](15-literal-writer.md) | `A1/S7/S7-10`, `B1/S7/B1-S7-4` | done | — | `src/syntax/strings.rs`, **`src/features/shacl_validate.rs`** (`term_name` ~:1052-1079), `src/query/render.rs` (~:49-84), **`src/features/completion/ranking.rs`** (~:787-823) |
| 16 | [SHACL messages on a JSON-LD file use the file's prefixes](16-jsonld-message-prefixes.md) | `B1/S7/B1-S7-8` | done | 08, 10, 15 (lock) | **`src/features/shacl_validate.rs`** (~:896-906), **`src/features/shacl_lint.rs`** (~:68-71) |
| 17 | [`$PATH` and subqueries are found in the tokens](17-sparql-tokens.md) | `A1/S7/S7-4` (+dup `A1/A4/A4-09`), `A1/S7/S7-6` | done | — | `src/shacl/sparql.rs` (~:91-130, ~:355-375), **`src/features/shacl_lint/sparql.rs`** (~:76, ~:162-263), **`src/shacl/validate/tests.rs`**, `test/shacl-sparql-lint.test.mjs` |
| 18 | [The SHACL blank-node alias exists only in SHACL queries](18-blank-alias.md) | `A1/A1/A1-01` | done | — | `src/rdf/dataset.rs` (~:34-86), **`src/shacl/validate.rs`** (~:2129, one line), `src/query/tests.rs` |
| 19 | [SHACL-SPARQL rows and targets: nothing dropped without a word](19-sparql-rows-and-targets.md) | `A1/A4/A4-04`, `B1/S7/B1-S7-7`, `A1/A4/A4-10`, `A1/S7/S7-14` | done | 15, 02 (lock) | **`src/shacl/validate.rs`** (`ValidationResult` ~:63-86, `Run::sparql` ~:1617-1675, `sparql_target` ~:1796-1844, `focus_nodes` ~:1888-1890), **`src/features/shacl_validate.rs`** (~:381-423, ~:970-1029), **`src/shacl/validate/tests.rs`** |
| 20 | [An embedded query's prefixes: declared ones win, found by subject](20-embedded-prefixes.md) | `A1/A1/A1-08`, `B2/T4/b2-T4-6` | done | 17 (lock) | `src/features/embedded.rs` (~:125-289), **`src/features/shacl_lint/sparql.rs`** (~:71), `test/shacl-sparql-editor.test.mjs` |
| 21 | [Dates, times and durations compare as XSD says](21-xsd-literals.md) | `A1/S7/S7-16`, `A1/A4/A4-18`, `A1/A4/A4-19`, `B1/S7/B1-S7-9` | done | — | **`src/shacl/literal.rs`** (~:189-258, ~:359-381, ~:417-462), `test/invalid-literal.test.mjs` |
| 22 | [`sh:pattern` reads a character class as XSD reads it](22-pattern-classes.md) | `A1/S7/S7-8` | done | 01 (lock) | **`src/shacl/validate.rs`** (`regex` ~:488-528), **`src/shacl/validate/tests.rs`** |
| 23 | [The SHACL oracles that span tickets](23-oracles.md) | — | done | 05, 07, 12, 16, 19 | **`src/shacl/validate/tests.rs`**, **`tests/diagnostics_agree.rs`**, `test/shacl-validate.test.mjs`, **`src/features/shacl_validate.rs`** (tests) |
| 24 | [Close-out, PR 10](24-close-out.md) | — | done | 01-23 | `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, the spec, this README |

Sizes (changed source lines, tests not counted): S: 02, 04, 08, 09, 10,
11, 13, 14, 15, 16, 18, 21, 22. M: 01 (about 150), 03, 05, 06, 07, 12
(about 120), 17 (about 120, four text scanners deleted), 19, 20. No
ticket is L. 23 is test code only (about 250 lines); 24 is documents
only. The largest source file, `src/shacl/validate.rs` (2,244 lines), gets
about 500 changed lines over ten tickets.

## How the lock files stay apart

- **`src/shacl/validate.rs`** has three lanes, each a chain:
  - *Compiler lane* (~:212-330 `Component` and `components`, ~:488-533
    `regex` and `number`, ~:537-897 `Compiler`): 01, then 02
    (`components` ~:297-305), then 03 (`Component`, `components`,
    `sparql_constraint`, `component_uses`) beside 04 (`Compiler` field,
    `qualified` ~:847-891, one call at ~:1500); 22 edits only `regex`
    (~:488-528), after 01.
  - *Run lane* (~:940-985 `Run`, ~:1184-1323 `conforms` and `check`,
    ~:2169-2233 the root loop): 05, then 06.
  - *SPARQL lane* (~:63-86 `ValidationResult`, ~:1583-1741 `Run::sparql`,
    ~:1796-1844 `sparql_target`): 19 only. 02 edits `focus_nodes` at
    ~:1853 and `roots`; 19 edits `focus_nodes` at ~:1888-1890, after 02.
  - 18 changes one line (~:2129). 07 is last: it cuts ~:2109-2130 out of
    `report_known` and moves the `Run` initialiser, after 03, 04, 06
    and 18.
- **`src/shacl/validate/tests.rs`**: every engine ticket adds tests beside
  the test its file names; 05 rewrites `shape_checks_stop_at_the_step_budget`
  and `cancelling_stops_inside_shape_checks`; 06 edits the rows of
  `every_constraint_loop_is_metered`; 04 adds one field to its
  `Compiler { .. }` literal (~:1604). 23 adds one new block at the end.
- **`src/shacl/literal.rs`**: 01 changes the visibility of `integer`
  (~:114); 21 edits ~:189-258, ~:359-381 and ~:417-462.
- **`src/features/shacl_validate.rs`**: 19 `ResultKey` and `result_key`
  (~:381-423) and `component_message` (~:970-1029); 07 `Shared` and
  `validate_unit` (~:424-536); 08 `Placer::described` (~:866-892); 16
  `Placer::name` and `path_name` (~:896-906); 15 `term_name`
  (~:1052-1079). Separate functions; 16 waits for 08 and 15 because its
  hunk lies between theirs. 23 adds tests only.
- **`src/features/shacl_lint.rs`**: 10 (~:28-36, ~:60-65, ~:154-179,
  ~:317-329), then 16 (~:68-71, inside `Ctx`, which 10 changes).
- **`src/features/shacl_lint/sparql.rs`**: 17 (`unsupported` and its
  helpers), then 20 (the one call at ~:71).
- **`src/features/completion/ranking.rs`**: 09 (~:161-246, ~:729-767); 15
  (~:787-823). Separate hunks.
- **`src/batch.rs`**: 11 (the context branch of `analyse_in` ~:278-292),
  then 12 (~:274, ~:293-297, `try_diagnostics` ~:648-654, a new
  `Input::reasoning`).
- **`test/cli.test.mjs`**: 08, 11 and 12 each add one test beside the
  test their file names. **`tests/diagnostics_agree.rs`**: 11, then 12,
  then 23, new tests only.

### Files shared with PR 11 and PR 12 (same PR wave)

- `src/features/diagnostics.rs`: ticket 13 here (`syntax_errors`
  ~:574-624); PR 11 ticket 05 (`jsonld_lints` ~:709, one call). Separate
  functions.
- `src/batch.rs`: tickets 11 and 12 here (`analyse_in`,
  `try_diagnostics`); PR 12 ticket 04 (`Input::new` ~:566, one argument)
  and PR 12 ticket 19 (`Problem::code`, after this PR is merged).
- `src/server.rs`: ticket 12 here (`reason` ~:1962-1990); PR 12 ticket 04
  (`sync_imports` ~:1267-1277). Separate functions.
- `src/cli/output.rs`, `src/cli/check.rs`: ticket 12 here; PR 12 ticket 19
  only after this PR is merged.
- `src/features/shacl_validate.rs` (`run` ~:256), `src/shacl/sparql.rs`
  (~:101-106) and `src/features/shacl_lint/sparql.rs` (~:70-75): PR 12
  ticket 19 edits them, only after this PR is merged.
- `test/cli.test.mjs`: tickets 08, 11, 12 here; PR 12 tickets 01, 03, 07,
  14, 16 (and 19 after the merge) add tests. New tests at separate
  places.
- `src/query/tests.rs`: ticket 18 here (a test beside
  `ask_true_and_false`); PR 11 tickets 08 and 09 (tests beside
  `update_is_unsupported` and `select_with_aggregates`).
- `src/owx/mod.rs`: ticket 13 here (the expected text of one test); PR 12
  ticket 19 (a module comment and a test name), only after this PR is
  merged.
- `src/reasoning/worker.rs`: ticket 12 here (one helper); PR 12 ticket 20
  (tests only, and only if PR 04 moves its ticket 22 there).
- `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`: the three close-outs.
  Each adds its own lines under `## Unreleased`; the second and third to
  merge rebase.
- Not shared: `src/query/mod.rs` (ticket 18 does not edit it; the plan
  said it would).

## Ticket waves

At most 8 slices at a time.

1. **A:** 01, 05, 09, 10, 11, 15, 17, 21 (the seams and the lane heads).
2. **B:** 02 (after 01), 06 (after 05), 08, 12 (after 11), 13, 14, 18, 20
   (after 17).
3. **C:** 03 (after 02) beside 04, 16 (after 08, 10, 15), 19 (after 02,
   15), 22.
4. **D:** 07 (after 03, 04, 06, 18).
5. **E:** 23.
6. **F:** 24, after the full validation.

## Seams this PR builds on

- PR 04 (wave B): tickets 17 and 19 there reshape
  `src/features/shacl_validate.rs` (results that follow edits,
  `worker::Latest`); ticket 07 here edits `Shared` and `validate_unit` as
  PR 04 leaves them. Ticket 19 there is optional and can move to PR 12:
  then it is built after this PR is merged (as PR 12's ticket 19 is), and
  no ticket here waits for it. Ticket 04 there makes `shacl.maxTriples: 0` mean "no
  limit" (decision D4); the tests here use `maxTriples: 1`.
- PR 07 (wave C): ticket 07 (`Knowledge::term_kind`) edits
  `src/knowledge/facts.rs`, ticket 08 (`vocab.tsv` datatypes, `S7-15`)
  edits `src/features/shacl_lint.rs` ~:330-361, tickets 09 and 10 edit
  other hunks of `ranking.rs` and `render.rs`. Tickets 09, 10 and 15 here
  rebase on them.
- PR 08 (wave C): tickets 01 to 03 there edit `fix_all_in` and the
  filters in `src/batch.rs`; tickets 11 and 12 here edit `analyse_in` and
  `Input`.
- PR 02 (wave A): its tickets edit `web/app/app.js`; ticket 14 here
  rebases.
- PR 09 (wave C): ticket 07 there adds tests to
  `test/shacl-sparql-editor.test.mjs` (ticket 20 here adds one more).
- PR 03 (wave B): `analysis::LineStarts`; the scaling tests here convert
  positions through it and edit nothing there.
- TurbOWL: nothing beyond the pinned v0.2.3. turbowl#22 is not needed by
  any ticket here.

## Open choices local to this PR

Each has a recommendation the ticket is written for.

- **10-A (ticket 03):** `sh:message` order: the shape's, else the
  constraint's or validator's, else the component's (SHACL 2.1.5). The
  plan wrote the reverse order.
- **10-B (ticket 06):** the step budget is an allowance per root focus
  node; the other option is a global budget that grows with the focus
  nodes.
- **10-C (ticket 19):** a computed SPARQL target that is not in the data
  graph is a failure; validating it is a follow-up (L).
- **10-D (ticket 12):** `--select` accepts the `turbowl/` prefix; the
  other option lists the 17 rule codes.
- **10-E (ticket 22):** XSD class subtraction is translated; the smaller
  option reports it as unsupported.
- **10-F (ticket 10):** `shacl-misplaced` waits for the workspace index.
- **10-G (ticket 19):** `"1"^^xsd:boolean` in `?failure` is true.

## Departures

- **01:** a path node that is a list and also states an operator is still
  read as the sequence: the W3C cases `path-strange-001` and `-002` approve
  that reading. "Exactly one operator" holds for a node that is no list.
  `"1"^^xsd:boolean` and `"0"^^xsd:boolean` on `sh:uniqueLang` and
  `sh:closed` are "nothing to check", not a failure (the W3C case
  `uniqueLang-002`); a term that is no `xsd:boolean` is the failure. The
  audit input `sh:in "a" , "b"` is two parameter triples, so the red test
  sees 4 failures (base: 4 violations), not 3. A count is read by its
  lexical form, as before; its datatype is not checked. The table test
  needs a wrong kind for every parameter, so these are failures too:
  `sh:class` that is no IRI, a range bound that is no literal, `sh:not`,
  `sh:node` or `sh:property` with a literal. `sh:hasValue` has no wrong
  kind. `vocab::PARAMS` is `pub(super)` for the table test.
- **05:** the mechanism taken is the provisional log, with two parts the
  ticket did not name. The log alone gives 2 results for `rec1` in both
  orders, or 2 and 3: the root check of `ex:x` has then already read
  "conforms" for `ex:y`. So (a) each check on the stack has a "relied on"
  flag, and only a check that was relied on withdraws the answers logged
  since its push; (b) a root focus node that relied on itself and then
  violated is checked a second time, with its "does not conform" kept:
  that gives the 3 results both ways. A read of a provisional answer
  makes the reader provisional too (the fourth input of the class test).
  The unknown set is not cut back with the log: an unknown answer only
  hides results, for one root focus node, and its failure is reported.
  Rewritten tests: `shape_checks_stop_at_the_step_budget` and
  `cancelling_stops_inside_shape_checks` keep their assertions on a
  `sh:property` ladder (direct checks keep no answer, so it still
  doubles); the new `a_node_ladder_ends_at_the_depth_limit_not_at_the_step_budget`
  asserts what the `sh:node` ladder does now: no false `sh:not` result, a
  depth failure, no "steps" failure with 1,000 steps. The class test uses
  a chain and a ring inside the depth limit: at the limit the results
  still depend on which constraint comes first (as before; the pinned
  `the_depth_limit_is_reported_and_never_cached` says so). A check that
  was relied on and violates below the root check (entered through
  `sh:property`, so its results are the root focus node's) also makes the
  root focus node be checked again (the "below the root" input of the
  class test). A contradiction through `sh:not` has no right answer and
  still depends on the order: `ex:A sh:targetNode ex:x ; sh:not ex:B .
  ex:B sh:targetNode ex:x ; sh:node ex:A .` gives 1 result with `ex:A`
  first and 0 with `ex:B` first; the class test leaves it out. The order
  bookkeeping after a check runs only while a check was relied on or an
  answer is provisional, and the three stop flags are read as one: on 64k
  instances with 45 property shapes the run retires 1.4% fewer
  instructions than the base, not 1.1% more.
- **09:** with several `sh:path` on one property shape, the stored path
  is the first one, as the model and the validator read it; it was the
  last one that is an IRI. A sequence of one member is no path (ticket
  01), so it gives no ranking. `src/knowledge.rs` loses one name of a
  re-export (`PropertyConstraint`), which only the request-time scan used
  outside `knowledge`.
- **10:** the class test splits the statements of the three shape
  fixtures, and of shapes written in two statements, over two files (40
  splits each): the fixtures alone have no misplaced parameter, so over
  them the check is empty.
- **02:** `grep -rn "sh:targetNode" test/fixtures` finds nothing: no
  fixture relied on an untyped class target. `model::subclasses` gives the
  classes in walk order, not as a set, so that the components keep their
  order.
- **06:** a root focus node that uses up its shape checks stops its root
  shape: the other focus nodes of that shape are not validated, and the
  next root shape is (decision 10-B says "the next focus node"; user story
  14 says "only that shape cut"). An exponential shape costs one
  allowance per shape, not one per focus node: the CLI has no cancel, and
  with 40,000,000 checks a focus node (what one whole validation had
  before) N focus nodes would take N times about 3 s. The results of the
  cut focus node are dropped, as for the step budget. The rows MinCount,
  MaxCount and HasValue of `every_constraint_loop_is_metered` also change
  to `Poll`: their input is 20,000 focus nodes, and their cost was the
  shape check per focus node. `shape_checks_stop_at_the_step_budget` is
  now `shape_checks_stop_at_the_allowance_of_the_focus_node`, with the
  same poll count. The step failure's message says "of property paths and
  constraints"; the new failure says "shape checks". The timing test uses
  N = 64,000 instances, not 500: 500 take under 1 ms, far below the 20 ms
  floor of the spec's scaling tests, and 16,000 (25 ms at load 60) leave
  no margin on a quiet machine. It times the validation alone, as the
  test of 04 does (seven alternating rounds, the median): timed first and
  second in one process, the two sizes failed 1 run in 5 at load 40. The audit's input
  (`audit3/repro/b1-S7/budget/gen.py 1000000 45`, `check .`, no-LTO
  build): one `sh:minCount` violation on `ex:z` and no failure, 7.3 s
  (base: the "40000000 steps" failure and no violation, 6.6 s; machine
  load 60-70).
- **03:** a `sh:sparql` constraint with its own `sh:message`, under a shape
  that has one too, now gives the shape's message (SHACL 2.1.5, decision
  10-A); it gave the constraint's. The W3C SPARQL suite has no case with
  both and passes. The class test in `tests/w3c_shacl.rs` does not read
  `shacl.ttl`: that file is only in the ignored corpus, and it declares no
  validators, so with it alone the base passes too. The test declares the
  29 Core components of `shacl.ttl` with their mandatory parameters and an
  ASK validator that every value violates (as DASH adds validators): 1 of
  98 cases pass on the base, 98 with the fix. The doc comment of
  `ValidationResult::messages` ("for SPARQL, the constraint's or
  validator's") is now short of the order; that hunk is ticket 19's.
- **04:** the timing test uses N = 80,000 children, not the ticket's
  1,600: with the fix 1,600 take about 2 ms, below the 20 ms floor. The
  red was seen at the ticket's N (best of three with the parse: 0.137 s
  for 1,600, 0.851 s for 3,200, 6.2x); the base is cubic and cannot finish
  80,000 in 120 s. The test builds both graphs first, times only the
  validation, runs each size once to warm up, then alternates the two
  sizes for seven rounds and compares the medians: the size timed first
  in a process ran about two times faster on the loaded machine, and the
  minimum picked a lone fast round. It allows 5 ms more, as the other
  scaling tests do. At load 24 the rounds give 2.0 to 2.1 times; at load
  18 the plain 2.2 failed 2 runs in 5 (2.25x and 2.27x); with the 5 ms it
  passed 2 runs in 5 at load 40, where the larger size loses more to cache
  contention (2.4 to 3.2 times). The work is linear: the SHACL part of
  `check` (`check` minus `check --no-shacl`) retires 0.27e9, 0.49e9 and
  0.99e9 instructions for 20,000, 40,000 and 80,000 children. As a wall
  time test it still failed 2 runs of 19 at load 3.5 to 5, so it was
  replaced by `disjoint_qualified_siblings_are_read_in_linear_work`: a
  test counter of the sibling shapes read to make the lists, at 1,600 and
  3,200 children, twice the children at most 2.05 times the reads. With
  ticket 04 reverted it reads 2,560,000 and 10,240,000 (4 times).
- **07:** user story 15 holds for the compile, not for roots times
  datasets: each dataset still visits every root shape. The S7-12 test
  therefore puts its N node shapes under one root (`sh:node` to each);
  with N roots, as the ticket wrote it, the base takes 22 ms for 200 and
  131 ms for 400 and the fix 4.0 ms and 21.8 ms, still 5.4x (about 0.1 to
  0.2 µs for each root and dataset). With one root, a compile per dataset
  takes 25 ms and 143 ms, the reuse under 1 ms for both. The S7-11 test
  passes at 2,000 and 4,000 with the 5 ms term only (3.7 ms and 9.2 ms,
  2.5x): `Graph::overlay` copies the base's `blank_base`, one entry per
  document, for each dataset (overlay time 1, 4, 17 to 74 and 86 to
  110 ms for 2,000, 4,000, 8,000 and 16,000; `src/rdf/graph.rs` is not
  this PR's). Both timing tests use the form of ticket 10 (`2.2 * small +
  0.005`, no floor). The class test is in `src/shacl/validate/tests.rs`,
  not beside the feature test: it forces the shared compile on each
  dataset through `report_known` to show that each row changes the
  shapes. Its rows are the ticket's three and six more: a type that is a
  subclass of `sh:NodeShape`, `rdfs:subClassOf`, a second value of a
  custom parameter, a triple of a node that a shape names but that has no
  triples, `owl:imports` of a `sh:prefixes` node, and a cell of a list
  named by an IRI; `Added::new` counts the last two too. A dataset with
  `rdfs:subClassOf`, or with `owl:imports` when the shapes have a query,
  compiles afresh, as every dataset did before; `owl:imports` does not
  widen the dataset's focus nodes (a query's shape has no bound already). Also added: what each shape reads (`Reaches::known`) is kept
  with the compile, and a run keeps one list of documents instead of a
  copy per dataset. `validate_dataset` takes `Option<&Compiled>`: `None`
  compiles the overlay, as before (the engine tests). The line
  `Index::new(g, Some(sparql::SHAPES_GRAPH))` of `report_known` is as it
  was, for ticket 18.
- Ticket 15: the two old literal writers disagreed on `+.5` as an
  `xsd:decimal` (`query::render` wrote it bare, completion quoted it).
  The one writer follows the Turtle grammar (`DECIMAL ::= [+-]? [0-9]* '.'
  [0-9]+`) and writes it bare.
- Ticket 20: the scaling test measures the fastest of 300 single warm
  calls per size (1,000 and 2,000 queries, alternated) with no slack: a
  call takes well under 20 ms, and a 20 ms sample of many calls was
  preempted more often for the larger size on a loaded machine.
- **23:** the order oracle writes each input one triple a line and
  shuffles the lines, so the statements and the values of each parameter
  move together; a blank node is compared as `_`. The settings oracle
  allows three differences that are by design: `check` shows a skipped
  run as a warning, it shows a file it only reads for its skipped runs
  only, and the editor tells a skipped reasoning run on each open
  document. It found one bug, fixed in its own commit: `check` kept the
  `reasoning-skipped` note on the first file of its input, so `check
  shapes.ttl` and `check .` told it on different files; the file with
  the smallest URI keeps it now (`check b.ttl` can show it on `a.ttl`,
  as context). The cost oracle keeps the recursive shape and the custom
  component on 20 fixed persons: a shape whose reads have no bound makes
  each dataset validate all its focus nodes again, so N persons under it
  and N datasets cost N x N, on the base too (`check .` at N = 200: base
  7.80e9, head 7.75e9 instructions; the component alone 3.7x per
  doubling, recursion alone 2.5x). Its N items, N datasets and N nested
  shapes, each heavy to compile, grow linearly. Each oracle fails with
  its ticket's fix reverted: ticket 05's settle call (order, `rec1` at
  seed 8), ticket 11's context filter (settings), ticket 15's writer in
  `term_name` (message), ticket 07's reuse (cost). The cost test counts
  shape checks and shapes compiled, not the time (see below).

## Follow-ups

- Graph ids for computed terms, so that a SPARQL target outside the data
  graph is validated (10-C).
- A custom component with several parameters that each have several
  values (ticket 03 keeps the first of each).
- `Run::instances` walks the class hierarchy itself and
  `Placer::described` walks all documents for each IRI result (plan P3
  notes, no audit row).
- SHACL-AF target types (`sh:SPARQLTargetType`): ticket 19 reports them as
  not supported.
- `curation::prefixes_of` reads the compact IRIs a JSON-LD file writes,
  not its `@context`; a file that declares a prefix and writes full IRIs
  gets full IRIs in messages (ticket 16).
- `src/knowledge/facts.rs` ~:411 and ~:611 compare `sh:NodeShape` exactly,
  so completion facts miss a shape typed through a subclass (the class of
  `A4-02`, outside its row).
- `has_shapes` does not see a shapes file whose only typing is through a
  subclass declared in another file (ticket 02).
- The lint and the validator differ on `SELECT *` in a subquery that never
  names `$this` (ticket 17).
- The validator's own prefix reader has no Turtle fallback, so the editor
  resolves a name the validator reports as undeclared (ticket 20).
- `timing_semantic_tokens_of_a_long_query` checks an absolute time; it
  should check a ratio.
- A year past `i64` is refused as ill formed; XSD years have no bound.
- TurbOWL exports no list of its rule codes; an export would let `codes`
  list them without a copy (10-D).
- A qualified child of several parents builds its own union of their
  sibling lists (ticket 04); only a child of one parent shares the list.
- A dataset visits every root shape (ticket 07): a lookup from a
  dataset's nodes and types to the roots that can target them would make
  roots times datasets linear.
- `Graph::overlay` copies the base's `blank_base` for each overlay: one
  entry per shared document, so N documents and N datasets cost N times N
  (ticket 07 measured it).
- A shape whose reads have no bound (recursion through `sh:node`, a
  SPARQL constraint or component) makes each dataset validate all its
  focus nodes again: N focus nodes and N datasets cost N x N (ticket 23
  measured it; the same on the base).
- From the Neon re-check of the review fixes (not regressions, left for
  later): an answer kept unknown while a check below a `conforms` call
  (`asked > 0`) rested on an assumption is not asked again in the same
  pass; a literal `sh:qualifiedValueShape` on a sibling property shape is
  read as a sibling with no failure of its own; with
  `sh:qualifiedValueShapesDisjoint "true"` the failure is reported but the
  qualified constraint is still checked, without the siblings; the key of
  a computed `?value` that is a triple term; and the settings oracle does
  not compare a context file's skipped-run notes with the editor.

## Open points for the maintainer

- **User story 15 is only partly met.** The shared shapes are compiled
  once for all datasets (ticket 07), but a shape whose reads have no
  bound (recursion through `sh:node`, a SPARQL constraint or a SPARQL
  component) makes each dataset validate all its focus nodes again. N
  focus nodes under such a shape and N datasets cost N x N, the same as
  on the base (ticket 23: `check .` at N = 200, base 7.80e9 and head
  7.75e9 instructions). Each dataset also still visits every root shape.
  Both are in Follow-ups.
- **The scaling tests count work, not time.** The two-size tests this PR
  added compared wall times, and shared CI runners (macOS, Windows) fail
  such tests of a few milliseconds. Each now counts, with a test-only
  counter, the work its fix made linear, and allows at most 2.05 times
  per doubling: shape checks (06), sibling shapes read (04), shapes
  compiled and shared documents asked (07), shape checks and compiles
  together (23), triples read to place a literal result (the re-check of
  08), triples read for paths stated elsewhere (10), triples read for
  query prefix declarations (20) and path steps read per completion
  request (09). Each fails with its old form put back by hand (the
  commits no longer reverse cleanly): the counts grow 3.4 to 4 times per
  doubling, and the test of 06 is cut by its 100,000-step budget. The
  test of 06 used to time a linear run; it now also asserts that no step
  budget cuts the checks, which the old form did.

## Validation (17 December 2026)

The checks ran on `7aa0b165` (the last code commit, with `origin/main`
7d408706 merged in; the close-out changes documents only), each test run
under `timeout 120`, one file at a time. Native test builds were release
builds without LTO, as in CI's test jobs. Other worktrees built at the
same time: the load average was 15 to 75 during the test runs and 10 to
22 during the `timing_` tests.

| Check | Result |
|---|---|
| `cargo fmt --check`, Clippy on all targets with warnings denied | Passed |
| Library unit tests (`--skip timing_`) | 1,851 passed |
| `timing_` tests, each alone | 77 passed (load 10 to 22) |
| Public interface (`--doc`) | 1 passed |
| `tests/`, 24 files one at a time | 162 of 163 passed: `chaos` 71, `corpus_edits` 4, `diagnostics_agree` 6, `format` 19, `memory_growth` 1, `refresh_oracle` 10, `server_lifecycle` 11, `w3c_shacl` 3 (Core 98/98, Core with declared components 98/98, SPARQL 23/23), and the others. `vocabulary::three_corpus_files_get_only_the_listed_unknown_terms` fails, on `main` too: the local `test/corpus` (a link to the maintainer's download) has `brick.ttl` terms the list does not hold. No file of this PR is involved |
| Node tests, 69 files one at a time (all but `latency`) | 1,021 of 1,025 passed, 0 failed; 3 skipped (`test/fixtures/real` absent, a Windows-only test, the release tag test without `RELEASE_TAG`), 1 `todo` still pending (`invalid-literal:xml-literal`) |
| `npm run test:latency` | 13 passed |
| `node web/build.mjs` | Passed |
| `web/test/*.test.mjs`, 23 files one at a time, `editor.test.mjs` in three parts of 15 tests | 371 passed. In the first run of `editor-workspace.test.mjs`, Chrome closed during its first test and the next four failed with "browser has been closed"; alone it passed 20 of 20. This PR changes no file that test reads |
| VS Code: `npm run build` and the 18 Node test files | 194 passed |
| VS Code for the Web (`npm run test:web`) | Not run: it downloads VS Code for the Web, and no local copy was there. This PR changes no file under `editors/` |
| `python3 -I docs/audits/2026-12-15/coverage.py` | Passed: every open bug is in exactly one ticket of one PR |
| `python3 -I SP/waveD/coverage.py <tree> 10` | 43 bugs, 0C/1H/28M/14L; every check passes but the planning one that each ticket file still says `todo` (11 ticket files say `done`) |
| `CHANGELOG.md` | Each of the 43 IDs and the 2 duplicates is under Unreleased once |
| `#[ignore]` and exempted checks | None added. Departures (05) names the two tests that ticket 05 rewrote and the one it added in their place |
| Processes and temporary files after the runs | No `turtle-lsp` or browser process of these runs left |

### Source lines per ticket

Added and removed lines of source, without tests (a `#[cfg(test)]`
module in a source file counts as tests), from the ticket's commits:

| Ticket | Source | Tests | | Ticket | Source | Tests |
|---|---|---|---|---|---|---|
| 01 | +231 / -124 | +277 / -1 | | 13 | +19 / -6 | +127 / -15 |
| 02 | +50 / -32 | +64 / -0 | | 14 | +30 / -6 | +55 / -0 |
| 03 | +67 / -34 | +178 / -9 | | 15 | +68 / -119 | +102 / -26 |
| 04 | +44 / -17 | +87 / -2 | | 16 | +13 / -7 | +99 / -0 |
| 05 | +201 / -54 | +316 / -62 | | 17 | +90 / -91 | +140 / -2 |
| 06 | +51 / -13 | +163 / -36 | | 18 | +32 / -11 | +56 / -0 |
| 07 | +247 / -70 | +287 / -5 | | 19 | +109 / -19 | +152 / -0 |
| 08 | +21 / -4 | +155 / -0 | | 20 | +58 / -51 | +139 / -9 |
| 09 | +71 / -70 | +134 / -17 | | 21 | +40 / -27 | +179 / -0 |
| 10 | +34 / -19 | +176 / -0 | | 22 | +37 / -18 | +47 / -0 |
| 11 | +11 / -5 | +76 / -0 | | 23 | +11 / -7 | +607 / -14 |
| 12 | +109 / -19 | +125 / -1 | | All | +1,644 / -823 | +3,741 / -199 |

The largest source diffs are 07 (317 lines), 01 (355 lines, estimated at
about 150) and 05 (255 lines). Ticket 23's source lines are the bug its
settings oracle found (`batch.rs`).

### Performance against `main`

Binaries with the shipped profile (fat LTO): `main` 7d408706, this branch,
and a copy of the `main` binary as an A/A control, each in its own
`CARGO_TARGET_DIR` under `target/hand/`. Other worktrees built at the same
time, so the wall-clock rows are noisy; a row counts as slower only when
the branch-to-`main` gap is clearly larger than the `main`-to-control gap.

**Instructions retired** by `check .` (macOS `/usr/bin/time -l`, median
of 9 alternating runs; this count does not depend on the load). The three
binaries print the same problems on each input.

| Input | `main` | Branch | Control | Verdict |
|---|---|---|---|---|
| `lin64k`: 64,000 instances, 45 property shapes (regenerated with `audit3/repro/b1-S7/budget/gen.py 64000 45`; not the lane's input of the same name, which is gone, so these figures do not compare with the 4.07e9 of the lane notes) | 2.540e9 | 2.510e9 | 2.537e9 | 1.2% fewer |
| `dense`: 20,000 nodes, 300 property shapes with `sh:node` (`ab10a/dense`) | 6.454e9 | 6.270e9 | 6.453e9 | 2.8% fewer |
| `qual3k`: 3,000 qualified children of one parent, disjoint | 15.339e9 | 0.435e9 | 15.339e9 | 35 times fewer (ticket 04) |
| `trigmany`: 400 TriG datasets over 300 shared shapes | 2.696e9 | 0.934e9 | 2.695e9 | 2.9 times fewer (ticket 07) |

**`node bench/perf.mjs --only shacl,trig-shacl,trig-shacl-widen,typed-completion,check-cli`**,
p50 in ms, the median of the rounds' p50 (`scratchpad/ab10a/ab.mjs`,
binaries rotated each round), 15 rounds at load 16 to 26 (the instruction counts above are the load-free measure):

| Row | `main` | Branch | Control | Verdict |
|---|---|---|---|---|
| didSave -> SHACL diagnostics (~180k triples, 1 shape) | 17.1 | 16.7 | 18.5 | Within the A/A spread |
| keystroke -> diagnostics while validating (~180k triples, 1 shape) | 9.0 | 9.6 | 8.3 | Within the A/A spread |
| typed completion: initial index of 40000 described subjects | 25.5 | 30.1 | 29.9 | Within the A/A spread |
| typed completion: object of ex:partOf (range ex:Widget) | 1.2 | 1.5 | 1.1 | Slower at load 34, equal in the three solo runs at load 22, 3 and 4 (table below) |
| typed completion: predicate of an ex:Widget | 0.5 | 0.6 | 0.2 | Within the A/A spread |
| typed completion: a word as object of ex:partOf, 40 more prefixes | 6.6 | 8.1 | 6.6 | Slower at load 34, equal in the three solo runs at load 22, 3 and 4 (table below) |
| typed completion: JSON-LD key ex: over the ex: namespace | 12.4 | 9.3 | 7.1 | Within the A/A spread |
| typed completion: JSON-LD key word w under @vocab | 17.3 | 18.6 | 13.1 | Slower at load 34, equal in the three solo runs at load 22, 3 and 4 (table below) |
| typed completion: SPARQL word as object of ex:partOf | 3.6 | 4.0 | 3.8 | Slower at load 34, equal in the three solo runs at load 22, 3 and 4 (table below) |
| TriG: initial index of 200 datasets | 14.7 | 12.3 | 12.4 | Within the A/A spread |
| didSave -> SHACL diagnostics (200 TriG datasets, 30000 triples, 1 shape) | 7.3 | 6.1 | 7.0 | Faster |
| keystroke -> diagnostics while validating (200 TriG datasets, 30000 triples, 1 shape) | 0.4 | 0.4 | 0.3 | Within the A/A spread |
| didSave -> SHACL diagnostics (50 TriG datasets over 30000 shared triples, 2 that widen) | 7.1 | 8.3 | 8.0 | Within the A/A spread |
| keystroke -> diagnostics while validating (50 TriG datasets over 30000 shared triples, 2 that widen) | 0.2 | 0.3 | 0.3 | Within the A/A spread |
| check: 202 files, 180000 triples, 1 shape | 74.6 | 84.2 | 71.2 | Equal in the reruns (load 34: 80.9, 75.8, 77.3; load 5: 52.4, 53.0, 52.8) |

`typed-completion` and `check-cli` looked slower in the first run, so
they ran again alone. `check-cli` (20 rounds, load 34): `main` 80.9,
branch 75.8, control 77.3. `typed-completion` ran alone four times:

| Run | Load | Index | Word, 40 prefixes | JSON-LD word under `@vocab` | SPARQL word |
|---|---|---|---|---|---|
| 20 rounds | 34 | 26.4, 37.9, 28.1 | 7.0, 11.8, 6.4 | 13.2, 21.8, 14.5 | 3.4, 5.6, 3.5 |
| 24 rounds | 22 | 21.6, 21.5, 20.8 | 5.4, 5.6, 5.5 | 10.8, 10.6, 10.4 | 3.0, 3.1, 3.1 |
| 20 rounds | 3 | 19.2, 19.7, 19.2 | 4.2, 4.2, 4.2 | 6.6, 6.7, 6.6 | 2.2, 2.2, 2.2 |
| 20 rounds | 4 | 20.3, 20.6, 20.2 | 4.4, 4.5, 4.6 | 7.0, 7.1, 7.1 | 2.6, 2.4, 2.4 |

(`main`, branch, control.) The branch was slower only in the run at load
34, with the same minimums; at load 22 and below every row is equal. The whole server's instructions over the scenario (6 runs each)
differ by less than their spread (`main` 10.41e9 to 10.74e9, branch
10.44e9 to 10.80e9, control 10.37e9 to 10.78e9). The completion code
this PR changed is the shape facts (ticket 09), read only for shapes,
which the scenario has none of, and the literal writer (ticket 15).

The SHACL and `check-cli` rows again alone, 10 rounds at load 5: SHACL
didSave 11.5, 11.4, 11.7; its keystroke 5.7, 5.5, 5.5; 200 TriG datasets
didSave 4.9, 4.8, 4.9; the widening datasets 6.2, 5.9, 6.2; `check`
52.4, 53.0, 52.8.

`--only big-file-peak`: `format --check` 54.4 bytes committed per input
byte on both, `check --no-shacl` 41.7 on both (budget 64).

`editing` and `requests-100k` (8 rounds, load 22 to 25): every row is
within the A/A spread or faster on the branch (for example `keystroke ->
diagnostics` 4.8, 2.6, 5.0; `completion inside an sh:select query` 3.5,
3.3, 2.8).

Not done here: the whole bench on a quiet machine, as the ticket asks.
No row above is slower than `main` by more than the A/A gap.

## Coverage

43 distinct bugs (0 critical, 1 high, 28 medium, 14 low) and 2 merged
duplicate rows (`A1/S7/S7-9` beside `A1/A4/A4-11`, `A1/A4/A4-09` beside
`A1/S7/S7-4`), each in exactly one ticket. They are the 25 and 18 bugs of
old PRs 20 and 21. Checked by a script over `all-bugs.tsv`
(`python3 -I SP/waveD/coverage.py <tree> 10`; SP is the planning
scratchpad, and the script goes with the PR description): it reads the
Findings column above, compares it with the F9 ids of ROOT-CAUSE-PLAN.md
section 2, asserts the severity split from the TSV, that no id is in two
tickets or in another PR's README, that each duplicate sits beside its
primary, that each id is named in its ticket file, and that each ticket
with findings has a "Red first" line that says it fails on the base.

The whole plan (all 12 PRs, each open bug in exactly one ticket) is checked by
`python3 -I docs/audits/2026-12-15/coverage.py`; its last output, the PR waves
and the files shared between PRs are in [the map](../audit-fix/README.md).
