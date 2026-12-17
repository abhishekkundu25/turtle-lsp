# Tickets: audit fix 11, the readers (JSON-LD, RDF/XML, OWL, SPARQL)

Spec: [docs/specs/audit-fix-11-parsers.md](../../specs/audit-fix-11-parsers.md).
Findings: [all-bugs.tsv](../../audits/2026-12-15/all-bugs.tsv), by
`audit/report/id`; plan: [ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md)
F10 (old PRs 22, 23 and 24) and issue #217. Lock files in **bold**.
Integration branch: `fix/audit-11-parsers`, built in PR wave D beside 10
(`shacl`) and 12 (`imports-and-leftovers`), after waves A to C (PRs 01 to
09) are merged. Line numbers (`~:N`) are those of the planning tree
(`main` 8d0766c5); the earlier waves move some of them.

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [A work counter every reader's test can use; one pair of IRI budget constants](01-counted-work-and-iri-budget.md) | — (seam) | done | — | **`src/owx/timing.rs`** (`work`), `src/syntax/mod.rs`, **`src/rdfxml/grammar.rs`** (~:145-151), **`src/ofn/rdf.rs`** (~:136-141), **`src/owx/reader.rs`** (imports) |
| 02 | [One function says whether a string is a compact IRI](02-compact-iri-split.md) | — (seam; plan item O9) | done | — | **`src/jsonld/context.rs`** (~:282, ~:833-846, ~:1865-1871), **`src/jsonld/expand.rs`** (~:365-379), `src/jsonld/source.rs`, **`src/jsonld/lint.rs`** (~:221-235), `src/jsonld/rename.rs` |
| 03 | [One bad term definition does not undo the context; a bad default language is reported](03-context-fault-isolation.md) | `A1/S3/S3-11` (+dup `B1/S3/S3-K2`), `A1/A2/A2-16` | done | 02 (lock) | **`src/jsonld/context.rs`** (~:1238, ~:1786-1834, ~:1946-1953, ~:2248-2262, ~:2315-2323), **`src/jsonld/mod.rs`**, `src/jsonld/context/tests.rs`, `test/jsonld.test.mjs` |
| 04 | [Many terms with scoped contexts are processed in linear time](04-scoped-context-freeze.md) | `A1/S3/S3-07` | done | 03 (lock), 01 | **`src/jsonld/context.rs`** (`Terms` ~:623-673, step 21 ~:2215-2246), `src/jsonld/context/tests.rs` |
| 05 | [A dropped JSON-LD value says the right reason, about the right IRI](05-drop-reasons.md) | `A1/S3/S3-12`, `A1/S3/S3-13` | done | 02 (lock) | **`src/jsonld/expand.rs`** (~:716-725, ~:849, ~:1345-1360), **`src/jsonld/lint.rs`** (`dropped` ~:61-109), `src/features/diagnostics.rs` (~:709), `tests/jsonld_lints.rs` |
| 06 | [The IRIs a JSON-LD parse makes are charged to a budget](06-expanded-iri-budget.md) | `A1/A2/A2-14` | done | 01, 05 | **`src/jsonld/expand.rs`** (`Expander` ~:305-323, `expand_kind` ~:396-429), **`src/jsonld/mod.rs`** (tests) |
| 07 | [Two different `@index` values for one node are an error](07-conflicting-indexes.md) | `A1/A2/A2-17` | done | 05 (lock) | **`src/jsonld/expand.rs`** (~:110-127, ~:289-303, ~:919-928, ~:1183), `src/jsonld/to_rdf.rs` (~:143-155, ~:251-352), **`src/jsonld/mod.rs`** (tests), `tests/w3c_jsonld.rs` |
| 08 | [One set-up of the SPARQL parser; a bad prefix setting is one readable error](08-sparql-parser-setup.md) | `A1/S2/S2-8`, `A1/S2/S2-6` | done | — | `src/sparql/spargebra_input.rs`, **`src/sparql/diagnostics.rs`** (~:56-79, ~:204-227), `src/sparql/format.rs` (~:157-172), `src/query/mod.rs` (~:429-470), **`src/query/tests.rs`**, **`src/sparql/tests.rs`**, `test/query-cli.test.mjs` |
| 09 | [Vendored spargebra: blank node labels per pattern, and `GROUP BY (?v AS ?alias)`](09-spargebra-labels-and-alias.md) | `A1/S2/S2-5`, `B1/S2/S2b-1`, `B1/S2/S2b-2` | done | — | **`vendor/spargebra/src/parser.rs`** (~:1100, ~:1255-1267, ~:2383-2385), `vendor/spargebra/blank-node-scopes.patch` (new), `vendor/spargebra/group-alias.patch` (new), **`vendor/spargebra/PATCH.md`**, **`tools/check-vendor.sh`**, **`src/sparql/validate.rs`** (~:162-166), **`src/sparql/tests.rs`**, **`src/query/tests.rs`**, `tests/w3c_sparql.rs` |
| 10 | [A syntax error is reported where the query stops making sense](10-keyword-failures.md) | `A1/S2/S2-3` (+dup `A1/S2/S2-9`) | done (step 1) | 09, 08 (lock) | **`src/sparql/validate.rs`** (`locate` ~:162-178), **`vendor/spargebra/src/parser.rs`** (~:2598-2609), `vendor/spargebra/keyword-start.patch` (new), **`vendor/spargebra/PATCH.md`**, **`tools/check-vendor.sh`**, **`src/sparql/tests.rs`** |
| 11 | [A bad `PREFIX` or `BASE` after an update separator is an error](11-update-prologues.md) | `A1/A1/A1-03` | done | 08 (lock) | **`src/sparql/diagnostics.rs`** (~:85-128), `src/sparql/structure.rs` (~:707-775), **`src/sparql/tests.rs`** |
| 12 | [The W3C SPARQL 1.2 evaluation tests run](12-sparql12-eval.md) | — (CI gap 6) | done | — | `tests/w3c_sparql_eval.rs`, `tests/w3c/sparql-tests/sparql12/eval-status.tsv` (new) |
| 13 | [RDF/XML: the grammar reports what the specification refuses, and keeps what it keeps](13-rdfxml-grammar.md) | `A1/S4/S4-2`, `A1/S4/S4-3`, `A1/S4/S4-4` (+dup `A1/A2/A2-10`), `B1/S4/S4b-2` | done | PR 06 (tickets 01, 04) | **`src/rdfxml/grammar.rs`**, `src/rdfxml/expected.rs` (`fixes_object` ~:517-542), **`src/rdfxml/xml.rs`** (one accessor), **`src/rdfxml/grammar/tests.rs`** |
| 14 | [RDF/XML: long lists, large entities and unexpanded references](14-rdfxml-limits-and-entities.md) | `B1/S4/S4b-1`, `B1/S4/S4b-6`, `A1/S4/S4-5` | done | 13 (lock); PR 06 (ticket 01) | **`src/rdfxml/xml.rs`** (`Scanner`, `Refs`, `entity_decl`, `expand`, `start_tag`), **`src/rdfxml/grammar.rs`** (~:218-221, ~:876-911, ~:1119-1152, ~:1508-1515), `src/rdfxml/rename.rs` (~:517-538), `src/rdfxml/mod.rs`, **`src/rdfxml/grammar/tests.rs`**, `src/owx/tests.rs` (~:1279) |
| 15 | [OWL Functional: one typing mistake costs one error and loses one item](15-ofn-recovery.md) | `A1/S5/S5-1`, `B1/S5/S5b-1`, `A1/S5/S5-3`, `A1/A3/A3-9`, `A1/A3/A3-8` (+dup `A1/S5/S5-6`) | done | — | `src/ofn/grammar.rs`, `src/ofn/tests.rs`, `src/ofn/rdf_tests.rs`, `test/ofn-editor.test.mjs` |
| 16 | [The OWL mapper: budgets in source order, a notice at the error cap, linear time](16-ofn-mapper.md) | `A1/A3/A3-5`, `A1/A3/A3-7`, `A1/A3/A3-6` | done | 01 (lock) | **`src/ofn/rdf.rs`** (`map_with`, `Mapper`, `iri`, `declarations`, `lang_literal`), `src/ofn/mod.rs` (~:104-183), **`src/owx/reader.rs`** (`finish` ~:596-603), `src/ofn/tests.rs`, `src/ofn/rdf_tests.rs`, **`src/owx/timing.rs`** |
| 17 | [OWL literals: an unused language does not break the literal, and `rdf:langString` keeps its language](17-language-literals.md) | `B1/S6/S6-N1`, `B1/S6/S6-N2` (+dup `B1/S5/S5b-4`) | done | 16 (lock) | **`src/owx/reader.rs`** (`literal_body` ~:1538-1552), **`src/ofn/rdf.rs`** (`literal`, `plain_literals` ~:825-913), `src/owx/annotation_tests.rs`, `src/ofn/rdf_tests.rs` |
| 18 | [Issue #217: measure the JSON-LD keystroke on x86, and name what limits it](18-jsonld-keystroke-measure.md) | — (issue #217) | done | 01 | **`src/jsonld/mod.rs`** (tests), this README |
| 19 | [Issue #217: the JSON reader borrows its strings from the text](19-jsonld-borrowed-strings.md) | — (issue #217) | closed, not needed (gate of 18) | 18, 03-07 (lock) | `src/jsonld/json.rs`, **`src/jsonld/context.rs`**, **`src/jsonld/expand.rs`**, `src/jsonld/to_rdf.rs`, `src/jsonld/source.rs`, `src/jsonld/rename.rs`, **`src/jsonld/mod.rs`**, `src/jsonld/format.rs`, `tests/format.rs` |
| 20 | [Issue #217: re-read one `@graph` item on a keystroke](20-jsonld-graph-splice.md) | — (issue #217) | todo (gated by D8(a); 18's gate: over 10 ms; its own PR if built) | 19 | if built: `src/analysis.rs`, `src/oracle.rs`, `src/syntax/splice.rs`, `src/jsonld/mod.rs`, `src/jsonld/expand.rs`, `src/jsonld/to_rdf.rs`, `src/jsonld/source.rs`, `tests/chaos.rs`, `tests/jsonld_budget.rs` |
| 21 | [Close-out, PR 11](21-close-out.md) | — | done | 01-19; the gate of 20 recorded | `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, `docs/specs/jsonld.md`, the spec, this README |

Sizes (changed source lines, tests not counted): S: 01 (moves only), 02
(net deletion), 04, 05, 06, 07, 09 (plus the patch records), 11, 17. M:
03 (about 120), 08 (about 120; three inline set-ups go), 10 (S for its
step 1, M with the vendor patch of step 2), 13 (about 150), 14, 15, 16.
**L: 19** (about 250 to 400 lines, nearly all signatures: one type gets a
lifetime in seven files; it cannot land in halves, it changes no
behaviour, and it is built only if ticket 18's measurement asks for it).
**L: 20** (two tickets if built; not built by default, decision D8(a)).
12 and 18 are test code only; 21 is documents only.

## How the lock files stay apart

Four lanes that share no file: JSON-LD (02 to 07, 18 to 20), SPARQL (08
to 12), RDF/XML (13, 14), OWL (15 to 17). Ticket 01 touches one line
range in the RDF/XML and OWL lanes before they start.

- **`src/jsonld/context.rs`**: 02 (the helper at ~:282 and two call
  sites), then 03 (~:1238, ~:1786-1834, ~:1946-1953, ~:2248-2262,
  ~:2315-2323), then 04 (`Terms` ~:623-673 and step 21 ~:2215-2246, which
  lies beside 03's step 22), then 19 (the types).
- **`src/jsonld/expand.rs`**: 02 (`pname_colon` ~:365-379), then 05
  (~:716-725, ~:849, ~:1345-1360), then 06 (`Expander` ~:305-323,
  `expand_kind` ~:396-429) beside 07 (`NodeObject` ~:110-127, `Map`
  ~:289-303, the `@index` arm ~:919-928, ~:1183), then 19.
- **`src/jsonld/lint.rs`**: 02 (`form_of`), then 05 (`dropped`).
- **`src/jsonld/mod.rs`**: 03 edits ~:163 and adds tests; 06, 07 and 18
  add tests at separate places; 19 changes signatures last.
- **`vendor/spargebra/src/parser.rs`**, **`PATCH.md`**,
  **`tools/check-vendor.sh`**, **`src/sparql/validate.rs`**: 09, then 10.
  Each patch file is its own file; the `CRATES` row gets one name per
  patch, in order.
- **`src/sparql/diagnostics.rs`**: 08 (the set-up ~:56-79 and
  `syntax_message`), then 11 (the blanked loop ~:85-128).
- **`src/sparql/tests.rs`**, **`src/query/tests.rs`**: 08, 09, 10 and 11
  each add tests beside the test their file names.
- **`src/rdfxml/grammar.rs`**, **`src/rdfxml/xml.rs`**,
  **`src/rdfxml/grammar/tests.rs`**: 13, then 14. 01 only replaces two
  constants of `grammar.rs` (~:145-151) by an import, a hunk no line of
  13 touches, so 01 and 13 run together.
- **`src/ofn/rdf.rs`**: 01 (~:136-141), then 16, then 17.
- **`src/owx/reader.rs`**: 01 (an import, if any), 16 (`finish`
  ~:596-603, one call), 17 (`literal_body` ~:1538-1552). Separate
  functions; 17 after 16.
- **`src/owx/timing.rs`**: 01 (the visibility of `work`), then 16 (one
  new test).

### Files shared with PR 10 and PR 12 (same PR wave)

- `src/features/diagnostics.rs`: ticket 05 here (`jsonld_lints` ~:709,
  one call); PR 10 ticket 13 (`syntax_errors` ~:574-624). Separate
  functions.
- `src/owx/reader.rs`: tickets 16 and 17 here (`finish`,
  `literal_body`); PR 12 ticket 15 (`joins` ~:962-990). Separate
  functions.
- `src/owx/tests.rs`: ticket 14 here (one count at ~:1279); PR 12
  ticket 15 (a new test and one expected list at ~:636).
- `src/owx/timing.rs`: tickets 01 and 16 here; PR 12 ticket 15 extends
  one test (~:454).
- `src/sparql/tests.rs`: tickets 08 to 11 here; PR 12 ticket 10 (a test
  beside `many_short_chains_are_no_long_chain` ~:1313).
- `src/query/tests.rs`: tickets 08 and 09 here; PR 10 ticket 18 (a test
  beside `ask_true_and_false`). New tests at separate places.
- `tests/format.rs`: ticket 19 here (one line at ~:555, if built); PR 12
  tickets 09 and 14 (new tests).
- `src/syntax/splice.rs`: only ticket 20 here, if it is built (~:201-204);
  PR 12 ticket 08 (`Splice::new`, `relex`).
- `src/jsonld/format.rs`: PR 12 ticket 14 (`format` ~:21-26 and one
  test). Here only ticket 19, if it is built (`write` ~:63, `same` ~:112:
  the tree's types). Separate functions; 19 is the last source ticket of
  this PR and rebases over PR 12's one line if PR 12 is merged first.
- `src/jsonld/mod.rs` (`Dropped` ~:64-69, module doc ~:29-30),
  `src/ofn/mod.rs` (module doc), `src/sparql/mod.rs` (~:75): PR 12
  ticket 19 edits them, only after this PR is merged.
- `src/shacl/sparql.rs` and `src/features/shacl_lint/sparql.rs`: not
  edited here. Ticket 08 leaves their inline parser set-up; PR 12
  ticket 19 moves them to `spargebra_input::parser_with` after PRs 10
  and 11 are merged.
- `tests/chaos.rs`, `src/analysis.rs`, `src/oracle.rs`: only ticket 20
  here, and only if it is built; PR 12 ticket 17 edits `tests/chaos.rs`
  and `src/oracle.rs`. If 20 is built, it lands after PR 12's ticket 17:
  PR 12 merges after this PR (its ticket 19 waits for this PR's merge), so
  a built 20 is a PR of its own on `main` after PR 12, and the close-out
  here does not wait for it.
- `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`: the three close-outs.

## Ticket waves

At most 8 slices at a time.

1. **A:** 01, 02, 08, 09, 12, 13, 15.
2. **B:** 03 and 05 (after 02; different files but for `mod.rs` tests),
   10 (after 08, 09), 11 (after 08), 14 (after 13), 16 (after 01), 18
   (after 01).
3. **C:** 04 (after 03), 06 beside 07 (after 05), 17 (after 16).
4. **D:** 19, if ticket 18's gate asks for it.
5. **E:** 20, only if decision D8(a) and ticket 19's numbers ask for it.
6. **F:** 21, after the full validation.

## Seams this PR builds on

- PR 06 (wave C): ticket 01 there adds the one start-tag scan to
  `src/rdfxml/xml.rs` and edits `src/rdfxml/expected.rs`; tickets 13 and
  14 here edit `Scanner` and `fixes_object` after it. Ticket 05 there
  edits `src/ofn/expected.rs`, whose paren stack mirrors the grammar's
  recovery; ticket 15 here must leave PR 06's completion oracle (ticket
  11 there) green.
- PR 01 (wave A): `jsonld::json::path_to`; ticket 19 gives it the
  lifetime of the tree.
- PR 09 (wave C): ticket 11 there edits `src/jsonld/expand.rs`
  (~:1015-1019 and `index_map` ~:1108-1212), `source.rs` and `to_rdf.rs`
  (~:269-284); tickets 12 and 14 there edit `src/jsonld/rename.rs`
  (~:97-160, ~:327-430, ~:480-510, ~:539-650); ticket 03 there edits
  `src/rdfxml/xml.rs` (~:243-256, ~:1360-1375) and `src/rdfxml/rename.rs`;
  ticket 10 there edits `src/sparql/structure.rs`. Tickets 02, 05, 07,
  11, 13, 14 and 19 here edit those files as PR 09 leaves them (02's
  three rename closures and 14's `Refs` match are found again by name).
- PR 07 (wave C): ticket 11 there edits `src/jsonld/to_rdf.rs`
  (~:102-128, ~:323-343); ticket 07 here edits other parts. The scope
  sweep of ticket 02 there is what ticket 08 here finds in the SPARQL
  diagnostics.
- PR 03 (wave B): ticket 02 there edits other lines of
  `src/query/mod.rs`; `analysis::LineStarts` is used as it is.
- PR #219 (merged): mimalloc under the lib tests and the per-thread
  counter in `src/owx/timing.rs` (ticket 01). PR #220 (merged): the
  SPARQL lexer and checkpoints tickets 08 to 11 build on.

## Open choices local to this PR

- **11-A (ticket 03):** the warning for an ill-formed default language
  has the code `invalid-language-tag`; the smaller option is
  `jsonld-context`.
- **11-B (ticket 13):** an attribute on `rdf:RDF` is an error; the other
  option is a warning (an error blocks rename).
- **11-C (ticket 17):** `rdf:langString` with no language is an error;
  the other option is OWL API's split at the last `@`.
- **11-D (ticket 08):** an empty query is refused with the "unsupported"
  kind; the other option is a syntax error.
- **11-E (ticket 03):** a term error is isolated only in the document's
  own context; a remote context still fails whole.
- **11-F (ticket 14):** RDF/XML depth 16,384 and triple-term depth 128;
  entity floor 1 MiB.
- **11-G (tickets 18 to 20):** whether the JSON-LD budget becomes the
  portable allocation ratio; it is decision D8(a)'s second branch.

## Issue #217: the numbers

**x86, end to end.** CI job "Performance (ubuntu-latest, noisy)", row
`jsonld-keystroke` of `bench/perf.mjs` (25 keystrokes per run, p50), the
shipped profile (the server binary, mimalloc), 4 CPUs at a load average
of about 1.1; 10 runs of `main` after #219, 2026-12-15 20:27 to
2026-12-16 14:58 UTC (commits a024900d to 7d408706, two of them the
nightly schedule):

| Row (ms) | median | min | max |
|---|---|---|---|
| `jsonld-keystroke` p50 | 15.6 | 10.4 | 19.4 |
| `jsonld-open` p50 | 21.4 | 14.6 | 25.9 |

Per run (keystroke / open): 17.1 / 22.4, 19.4 / 25.9, 13.3 / 18.7,
10.4 / 14.6, 16.8 / 22.7, 15.2 / 20.4, 12.2 / 15.6, 16.0 / 22.3,
12.6 / 18.5, 17.1 / 22.4. The keystroke is over 10 ms in 9 of the 10
runs; even the fastest run is over it.

**The stages.** `jsonld::tests::the_stages_of_a_30000_line_parse_are_counted`
on the bench document (30,009 lines, 648,825 bytes, 23,984 triples). The
allocation counts come from the lib tests' counter (`owx::timing::work`)
and are the same on every machine and every run; the stages of the parse
sum to the whole, which the test asserts. The times are arm64 macOS (this
Mac, the no-LTO test profile, mimalloc under the counter, load average 50
to 67 from other builds): best of 7 inside a run, then the min and median
of 10 runs.

| Stage | allocations | bytes | min ms | median ms |
|---|---|---|---|---|
| JSON reader (`json::parse`) | 40,527 | 3,183,148 | 1.16 | 1.92 |
| expansion and source index (one walk) | 30,182 | 7,959,229 | 1.77 | 1.98 |
| RDF conversion | 10,544 | 4,560,646 | 0.72 | 1.17 |
| sorting what is recorded | 0 | 0 | not timed | not timed |
| **the parse** (`parse_document_with`) | 81,253 | 15,703,023 | 3.67 | 4.39 |
| keystroke: analysis (the parse, lines, facts) | 85,913 | 17,142,391 | 4.01 | 4.65 |
| keystroke: `Knowledge::set` | 42 | 240,049 | 0.14 | 0.17 |
| keystroke: diagnostics (1,499 `undescribed-term`) | 4,606 | 1,696,639 | 0.69 | 0.96 |
| **keystroke, in process** (sum of the three) | 90,561 | 19,079,079 | 4.84 | 5.78 |
| every key, string and number of the tree, copied once | 33,015 | 825,996 | 0.26 | 0.31 |

The last row is the most ticket 19 could save: a reader that borrowed
every string would still read the same bytes, so it saves at most one
allocation and one free per key, string and number. Those are 33,015 of
the reader's 40,527 allocations, and 36% of the keystroke's allocations,
but 0.26 to 0.31 ms of its 4.8 to 5.8 ms (5% to 6%): about 9 ns each.

**The limiter.** A keystroke parses the whole document again
(`splice::applies` answers `Fallback::Syntax` for JSON-LD). In the table
the parse is about three quarters of the in-process keystroke (3.67 of
4.84 ms, 4.39 of 5.78). The server does one more thing the table leaves
out: it turns the 1,499 diagnostics (307,697 bytes of JSON on every
publish) into a `serde_json::Value` and writes it. A profile of the server
(macOS `sample`, 6 s of keystrokes in the bench document, a no-LTO build
with line tables) puts its work at: the parse 65% (expansion with the
source index 27%, JSON reader 15%, RDF conversion 15%, freeing the trees
6%), the diagnostics 12%, their JSON 17% (`send_diagnostics` and the
writer thread), the facts and the rest 6%. The server's CPU time is 12.5
ms per keystroke here (shipped profile, load average 45, `ps` before and
after 100 keystrokes), more than the table's 4.8 ms: the table keeps the
best of 7 undisturbed runs, the server's figure is a mean under load; the
shares agree. The bench row on this Mac, at load average 64 to 83, is 24
to 37 ms: the rest is waiting for a CPU.

**What else the number could be measuring, ruled out:**
- The allocator (#219): the server binary, the lib tests and
  `tests/jsonld_budget.rs` all run mimalloc (`src/main.rs`,
  `owx::timing`, the test's `#[global_allocator]`), and every x86 run
  above is after #219.
- A debug build: `bench/perf.mjs` runs the release binary of the shipped
  profile; the lib tests and `jsonld_budget` refuse to time in a debug
  build (`#![cfg(not(debug_assertions))]`, release-only commands).
- A noisy runner: 10 runs, min 10.4 ms; the spread (9 ms) is wide, but
  no run is at or under 10 ms, so noise does not make the median over.
- The test's own generation of the document: the text is made before the
  clock starts, in the bench (`bench/jsonld-gen.mjs` writes the file
  first) and in the tests (`people_jsonld` before the timed closures).
- Cached work on the second keystroke: there is none to hide. Every
  keystroke re-reads the whole text; what is kept between keystrokes is
  the interned IRIs and the context cache, which the first keystroke after
  the open already has. The stage test parses once before it counts, so
  its numbers are those of every keystroke after the open.

**The gate** (criterion written before the per-stage measurement): the
x86 median, 15.6 ms, is over 10 ms by 56%: it must lose 36%. Ticket 19 is
built only if the
reader's key and string allocations are (a) the largest single cost in the
table, or (b) at least 36% of the keystroke, so that 19 alone could reach
10 ms. They are neither: (a) 0.3 ms against about 2 ms for expansion and
for the reader's other work; (b) 5% to 6%. Put in counts, which do not
depend on the machine: to remove 36% of 15.6 ms (5.6 ms), 33,015
allocations would have to cost about 170 ns each on x86, where they cost
about 9 ns each here.

Result: **over 10 ms, and the JSON reader's strings are not a real part
of it (the table names another limiter): ticket 19 closes unbuilt, the
limiter the table names is recorded as a follow-up with its numbers, and
decision D8(a) decides ticket 20.** Ticket 20 stays gated by D8(a); if it
is built, it is its own PR after this PR's merge (ticket 20, "Blocked
by").

## A2-14: the memory of the audit's input (ticket 06)

Measured by hand with `/usr/bin/time -l turtle-lsp check --no-shacl --root . data.jsonld`,
one file in its folder, arm64 macOS, the no-LTO test profile, three runs each
(they agree within 0.3 MB). The input is the audit's `iri.py` at N = 8,000:
8,000 ids `ex:NNNNN` under a namespace of 8,000 bytes, 160,053 bytes of text.

| Document | Before ticket 06 | After |
|---|---|---|
| the audit's input | 158.2 MB | 29.9 MB |
| the same 8,000 ids under a namespace of 20 bytes (152,054 bytes) | 27.6 MB | 28.0 MB |
| `{"@id":"urn:s","urn:p":1}` | 11.4 MB | 11.4 MB |

The ticket's line is 64 bytes per input byte plus 16 MiB, 27.0 MB for this
input. The measured 29.9 MB is over it by 2.9 MB, and so is the document
that has no long IRI at all (28.0 MB against 26.5 MB): `check` takes about
2 KB of resident memory per node reference, whatever its IRI, and that
cost was not counted when the line was set. What this ticket bounds is the
IRIs: at most 3.6 MB of them (`text * 16 + 1 MiB`), held once in the
expansion cache and once in the interner while the parse runs; 449 of the
8,000 ids fit, and the other 7,551 give no triple. The per-reference cost
of `check` is a follow-up, not part of A2-14.

## Departures

- Ticket 18: there are no x86 per-stage times and no Windows x86 figure.
  The CI test jobs run `tests/jsonld_budget.rs` without `--nocapture`, so
  its medians are in no log, and no x86 machine was at hand; the x86
  figure is the Linux bench row above. The per-stage split is by
  allocation count (the same on every machine) with arm64 times.
- Ticket 18: expansion builds the source index in the same walk, so the
  table has them as one stage; splitting them needs a product change.
- Ticket 14: the pinned limits move with the new floor and depth.
  `nested_entities_keep_their_limits` and
  `timing_entity_expansion_work_is_bounded` bound the triples by the
  expansion budget with its 1 MiB floor (`xml::MIN_EXPANSION`), not by
  `text * 16 / 10`; `limits_hold` bounds the expanded text the same way;
  `deep_nesting_is_survived_on_a_small_stack` bounds triple terms by
  `grammar::MAX_TRIPLE_DEPTH` (128). `references_past_the_expansion_limit_break_their_items`
  (`src/owx/tests.rs`) passes unchanged (its count stays in `10..40`).
- Ticket 15: `what_is_expected_is_named` writes the missing-`(` typo with
  its `)` (`SubClassOf :A :B)`); the last axiom written with neither
  parenthesis now takes the ontology's `)` (one more error at the end).
- Ticket 17: `a_literal_with_another_datatype_does_not_use_the_language`
  no longer pins `"x"^^rdf:langString`.
- Ticket 10: with the syntax error on the token where the query stops
  making sense, `tests/completion_oracle.rs` found SPARQL items the
  grammar refuses there, fixed in completion (`11/10:` commits). One case
  is S2-9's (step 2, open), not completion's: a function that is no
  aggregate in place of the projection's `COUNT` under `GROUP BY ?s`
  (`SELECT ?s (CONCAT(?o) AS ?n) … GROUP BY ?s`) leaves `?o` unbound, which
  the parser reports as `unexpected 'CONCAT'`. The oracle names it as an
  allowance for exactly that edit.
- Ticket 13: two pinned values changed. `xml_literals_are_exclusive_canonical_xml`
  now expects the comment in the XML literal (`<!-- c -->`), and
  `rdf_12_terms_read_as_oxrdfxml_reads_them` no longer has text under an
  inherited `its:dir` (`<ex:r>u</ex:r>`): oxrdfxml gives that text no
  direction, so the case is a row of `oxrdfxml_departures`.
- Ticket 03: `top_level_context_errors_are_diagnostics` pinned the stop at
  the first bad term; it now expects the warning of the term after it.
- Ticket 21: `bench/perf.mjs` has no `sparql` scenario. SPARQL is measured
  in `editing` (the workspace query) and `typed-completion` (a SPARQL
  word), and both ran.
- Ticket 21: CI's chaos run (`CHAOS_ITERS=30000 … -- mutated_`) ran one
  family at a time (`-- mutated_turtle_`, `mutated_jsonld_`, …), so that
  each run stays under 120 s. The seed and the iterations are CI's.
- The two-size wall-clock tests this PR added are counts of work now,
  for CI's macOS and Windows runners: `timing_many_terms_with_scoped_contexts_process_in_linear_time`
  is removed beside its counted twin
  `many_terms_with_scoped_contexts_allocate_in_proportion`, and the seven
  others are renamed `…_in_linear_work` (`ofn::tests`, `owx::timing`,
  `rdfxml`, `sparql::tests`), each asserting at most 2.05 times a count per
  doubling (bytes allocated, or units that a `#[cfg(test)]` hook counts:
  bytes hashed, map slots cleared, elements walked, names compared).

## Follow-ups

- Review of PR 11, finding 4: step 21 now folds a shared base once the
  overlay's copies would cost more than it, but sibling contexts that each
  start again from the same shared base still copy their overlays: about
  S^1.5 for S scoped terms over them (not a regression; measure first).
- Issue #217, the limiter of ticket 18: a JSON-LD keystroke parses the
  whole document again (65% of the server's work per keystroke: reader,
  expansion and index, RDF conversion), and the x86 bench row is 15.6 ms
  (10 runs, 10.4 to 19.4). Ticket 20 (the `@graph` splice) removes most of
  the parse; decision D8(a) decides it. A second cost, 17%: the server
  builds a `serde_json::Value` of every diagnostic on each publish (1,499
  in the bench document, 307,697 bytes) before it writes it.
- Context term definitions under one long namespace expand inside
  `Processor`, which has no text length to budget against (the second
  site of `A2-14`'s shape; measure first).
- Reading parameter entities in an RDF/XML DOCTYPE (ticket 14 only stops
  the made-up IRI).
- A comment inside an entity's replacement text is still dropped from an
  XML literal (ticket 13).
- RDF/XML also accepts `rdf:datatype="…langString"` (ticket 17 is
  OWL only).
- `validate::check_tokens` throws its parsed query away and
  `query::parse` parses again (plan P6; no audit row).
- A runtime `signature::check` behind an environment variable for the
  integration chaos tests (ticket 15 adds the lib property test).
- The RDF 1.2 RDF/XML suite (`rdf12-xml-dir-*`) is not vendored; only the
  RDF 1.1 suite runs.
- The duplicate later-prologue loop of `sparql::format` (~:173-197) and
  `diagnostics` (~:85-128), with different rules.
- The SPARQL 1.2 evaluation tests (ticket 12): 65 found, 42 pass, 23
  known failures, in `tests/w3c/sparql-tests/sparql12/eval-status.tsv`.
  21 are the test harness's: its `.srj` and `.srx` readers read no triple
  term in a result (18 and 2) and it reads no `.nt` result (1). One is
  spargebra's (`select-variable-reuse`, also allowed in the syntax suite).
  One is `query::run`'s: `GRAPH ?g` over the named graphs of a TriG data
  file matches nothing (`eval-triple-terms` `expr-1`).
- `A1/S2/S2-9` (ticket 10, step 2) stays open; step 1 alone closes S2-3.
  Measured over every known query cut after each token (81,729 messages),
  against step 1. The keyword-start patch alone (`keyword_text` as a
  lookahead, `/ expected!(literal)`) with `locate` unchanged changed
  39,676 messages, nearly all for the worse: the old subtraction moves the
  error left, and the keywords make every list too vague to show. With
  `locate` made to match (no subtraction; keywords left out of a list that
  has other items) it changed 2,451: the grammar's own messages now show
  (about 130: "BIND is overriding an existing variable", "Already used
  blank node id", "IRI parsing failed"), but about 2,150 cuts inside a
  `CONCAT(` or `COALESCE(` call move from "unexpected 'CONCAT'" to the `(`
  with a list of name characters (`['-' | '0' ..= '9' | …] or ['_']`).
  Not landed, as some messages get worse. Next: leave the name characters
  out of `describe`, and find why the call's `(` is the furthest failure.
- RDF/XML: the silence after a triple term past 128 levels is cleared
  only when the whole nest of triple terms closes (`Grammar::too_deep`); an
  empty `parseType="Triple"` later in the same outer triple term is not
  reported. A per-term flag would report it (review 11, re-check).
- Lane follow-ups not listed above:
  - Ticket 02: `expand.rs` `index_map` records an index map key that
    names a property with the form `Iri`, where the source index says
    `Compact`. The class test allows it.
  - Ticket 03: a context array whose later item fails whole (a half-typed
    remote URL) still drops the whole context: the last trigger of
    S3-K2. A term that names a term in error can get a second error of
    its own.
  - Ticket 07: a node object with only `@id` and `@index` that stands
    alone is dropped by expansion before the conflicting-indexes check.
    The W3C flatten suite is not vendored; a table in
    `tests/w3c_jsonld.rs` stands in for `flatten#te001`.
  - Lane 11b: OWL Functional completion after `SubClassOf :A :B)` offers
    no axiom keyword (the paren stack of `ofn/expected.rs`, PR 06's
    area).

## Open points for the maintainer

1. **Ticket 06's memory line is not met.** The audit's input takes
   29.9 MB in `check`, against the line of 27.0 MB (64 bytes per input
   byte plus 16 MiB). The same ids under a 20-byte namespace take
   28.0 MB, so the excess is `check`'s cost of about 2 KB per node
   reference, not the IRIs, which ticket 06 bounds (see "A2-14"). Accept
   the measured figure, or open the per-reference cost as its own item.
2. **Issue #217 stays open.** The x86 keystroke is 15.6 ms (CI, 10 runs,
   10.4 to 19.4) against 10 ms. Ticket 19 closed unbuilt by ticket 18's
   gate. Ticket 20 (re-read one `@graph` item) is its own PR after PR 12
   (decision D8(a)); the second cost is the JSON of the diagnostics
   (17%). The 10 ms budget in `docs/specs/jsonld.md` and `README.md` is
   unchanged, with the measurement beside it (open choice 11-G). The
   comment for #217, with the table of ticket 18 and this decision, is
   for the maintainer to post: this PR posts nothing.
3. **S2-9 (ticket 10, step 2) stays open.** Step 1 closes S2-3. The
   completion oracle names one allowance for it: an item that is no
   aggregate in place of the projection's `COUNT` under `GROUP BY`
   (`SELECT ?s (CONCAT(?o) AS ?n) … GROUP BY ?s`), which the parser
   reports as `unexpected 'CONCAT'` (see Departures). Remove the
   allowance when step 2 lands.
4. **The follow-ups above** are not in this PR.
5. **PR 08 and JSON-LD context errors.** PR 08's README (on
   `fix/audit-08-safe-fixes`, not yet on `main`) says that any JSON-LD
   context error hides every `jsonld-undefined-prefix` warning, and asks
   to revisit this when PR 11 merges. PR 08 sets
   `SourceIndex::context_failed` in `Expander::context_error`. After
   ticket 03, a term definition in error in a context the document writes
   does not reach `context_error`: `Processor::process` succeeds, and the
   error comes from `Processor::take_errors` in `jsonld::parse`. So with
   both PRs merged, the flag is expected to be set only where a context is
   dropped whole (a remote context that does not load or has an error, a
   scoped context, a spent limit), which is what PR 08's note asks for,
   with no change to PR 08's code. This is read from the code, not tested
   with both branches. The merge needs a test: a context with one bad term
   definition and a use of an undefined prefix still gets the
   `jsonld-undefined-prefix` warning and its fix. Both branches edit
   `Expander::context_error` in `src/jsonld/expand.rs`, so the second to
   merge has a small conflict there.
6. **`check` on an RDF/XML file was 3% to 5% slower than on `main`;
   fixed.** The cause: the rare paths tickets 13 and 14 added (the
   refusal of `rdf:RDF`'s attributes, the triple term too deep, the
   comments written to an XML literal) were compiled into the hot
   `Grammar::start`, `prop_elt` and the event loop of `read`. A profile of
   an unstripped build of the shipped profile (line tables) gave
   `Grammar::start` twice its self time on `main`, for 0.8% more
   instructions; the extra cycles were the larger hot code, not work. They
   are now `#[cold]` functions, and the event loop only compares a count
   of comments. Shipped profile, `check --no-shacl`, rotated rounds, load
   average 4 to 8, cycles median against `main` (instructions):

   | File | Before the fix | After the fix | Control (`main` again) |
   |---|---|---|---|
   | PATO (20.9 MB), 24 rounds | 1.055 (1.008) | 0.999 (1.005) | 0.997 (1.000) |
   | The `big-rdfxml` generator at 60,000 classes (23.7 MB), 24 rounds | 1.041 (1.008) | 1.006 (1.006) | 1.001 (1.000) |
   | The same, 30 rounds | | 1.004 (1.006) | 1.003 (1.000) |

   Wall clock medians: 90 ms for `main`, the fix and the control on PATO
   (100 ms before the fix); 140 ms on the generated file.
7. **The browser engine is close to its size budget.** On this Mac,
   `node web/build.mjs` gives 3,888,884 bytes gzipped on this branch and
   3,878,454 on `main` (10.4 KB more), against the budget of 3,900,000:
   11.1 KB are left. CI prints the size of the Linux build to one decimal
   only (3.9 MB on `main`), so the margin there is not known until the
   first CI run of this PR.

## Validation (17 December 2026)

The checks ran on `78eb318e` (this branch with `origin/main` af795de8
merged in; the close-out changes documents only), one at a time, each
test run under `timeout 120`. The test builds were release builds
without LTO, as in CI's test jobs. Load average 6 to 36 on 12 cores from
other agents' work.

| Check | Result |
|---|---|
| `cargo fmt --check`, Clippy on all targets with warnings denied | Passed |
| Library unit tests (`--skip timing_`) | 1,939 passed |
| `timing_` tests, each alone (`--exact`, one thread) | 94 passed, 25 s in all; none failed, so none was run again |
| Public interface (`--doc`) | 1 passed |
| The 24 files of `tests/` but `chaos`, one at a time | 100 passed, 1 failed: `vocabulary` `three_corpus_files_get_only_the_listed_unknown_terms` (see below). The longest run took 16 s (`corpus_edits`) |
| `tests/chaos.rs` without `mutated_` (default iterations) | 47 passed |
| CI's chaos run, `CHAOS_ITERS=30000 -- mutated_`, default seed, one family at a time | 24 passed: turtle, jsonld, sparql, rdfxml, functional and owlxml, 4 shards each; the longest family (rdfxml) took 31 s |
| `test/*.test.mjs` but `latency`, one file at a time, with the pending reporter (70 files) | 1,042 tests: 1,038 passed, 1 pending (`invalid-literal:xml-literal`, still failing), 3 skipped (a Windows-only test, the private fixtures, and the release tag check without `RELEASE_TAG`) |
| `npm run test:latency` | 13 passed |
| `node web/build.mjs`, then `web/test/engine.test.mjs` | Passed: engine 3,888,884 bytes gzipped (budget 3,900,000; `main` 3,878,454); 46 passed |
| VS Code: `npm run build` and the 18 Node test files | 194 passed |
| `tools/check-vendor.sh` | Passed: spargebra 0.4.7 with its 7 patches (`blank-node-scopes`, `group-alias` among them), spareval 0.2.7 with its 2 |
| Coverage: `python3 -I docs/audits/2026-12-15/coverage.py`, and the wave D script (`coverage.py <tree> 11`) | Both passed: 31 bugs (2 high, 20 medium, 9 low) and 5 duplicates, each in one ticket. Each ID but `A1/S2/S2-9` (open) is under Unreleased in `CHANGELOG.md` once |

`three_corpus_files_get_only_the_listed_unknown_terms` fails as PR 07's
close-out recorded it on `main`: the local copy of `brick.ttl` is newer
than the test's list (`rdf:Class` 4 times, `unit:CentiM_H20_4DEG_C` 12
times, `unit:Kilo-FT3` twice). This branch changes no file the test reads.

Suite counts the documents give: W3C SPARQL syntax 429/430 (the four
DAWG `syn-blabel-cross-*` tests of ticket 09 added), SPARQL 1.1
evaluation 176/183, SPARQL 1.2 evaluation 42/65 (ticket 12), JSON-LD
toRdf 443, expand 365 (2 known failures), remote-doc 6, the JSON-LD
corpus 339 of 364 isomorphic to oxjsonld (25 known), W3C Turtle family
1137/1137.

### Benchmark against `main`

`origin/main` (af795de8) and this branch were built with the shipped
profile (`cargo build --release --locked`, fat LTO), each in its own
target folder; a copy of the `main` binary was the A/A control. `node
bench/perf.mjs --only
editing,jsonld,jsonld-contexts,big-functional,big-owlxml,big-rdfxml,check-cli,typed-completion,xml-completion,big-file-peak`
ran 12 rounds, with the order of `main`, branch and control rotated each
round. Each cell is the minimum and the median over the 12 runs of the
row's p50 (ms), or of its memory figure. Load average 3 to 8.

| Row | main min / median | branch min / median | control min / median | Verdict |
|---|---|---|---|---|
| editing: didOpen -> diagnostics (30,005 lines) | 6.2 / 6.4 | 6.2 / 6.4 | 6.3 / 6.5 | same |
| editing: keystroke -> diagnostics | 1.5 / 1.6 | 1.5 / 1.6 | 1.5 / 1.6 | same |
| editing: completion of an object | 0.4 / 0.5 | 0.5 / 0.5 | 0.4 / 0.5 | same |
| editing: format (30,005 lines) | 4.5 / 4.7 | 4.6 / 4.6 | 4.6 / 4.6 | same |
| editing: run query (SPARQL join over the workspace) | 16.8 / 17.1 | 16.9 / 16.9 | 16.8 / 17.0 | same |
| jsonld: didOpen -> diagnostics (30010 lines, 634 KB) | 6.5 / 6.6 | 6.6 / 6.7 | 6.6 / 6.7 | same |
| jsonld: keystroke -> diagnostics | 4.7 / 4.8 | 4.7 / 4.8 | 4.7 / 4.7 | same |
| jsonld: completion in a key | 0.5 / 0.5 | 0.5 / 0.6 | 0.5 / 0.6 | same |
| jsonld-contexts: Turtle keystroke beside 200 JSON-LD context users | 0.1 / 0.1 | 0.1 / 0.1 | 0.1 / 0.1 | same |
| OWL Functional: didOpen -> diagnostics (3182 classes, 1.2 MB) | 13.0 / 13.2 | 13.0 / 13.3 | 12.9 / 13.4 | same |
| OWL Functional: keystroke -> diagnostics (3182 classes, 1.2 MB) | 10.2 / 10.4 | 10.0 / 10.2 | 10.2 / 10.4 | same |
| OWL/XML: didOpen -> diagnostics (955 classes, 1.1 MB) | 7.5 / 7.6 | 7.4 / 7.5 | 7.5 / 7.6 | same |
| OWL/XML: keystroke -> diagnostics (955 classes, 1.1 MB) | 5.2 / 5.2 | 5.2 / 5.2 | 5.2 / 5.3 | same |
| RDF/XML: didOpen -> diagnostics (8000 classes, 3.0 MB) | 19.6 / 20.1 | 19.4 / 20.1 | 19.6 / 20.2 | same |
| RDF/XML: keystroke -> diagnostics (8000 classes, 3.0 MB) | 13.6 / 13.8 | 13.6 / 13.8 | 13.6 / 13.9 | same |
| typed completion: SPARQL word as object of ex:partOf | 2.1 / 2.2 | 2.1 / 2.2 | 2.1 / 2.2 | same |
| typed completion: JSON-LD key ex: over the ex: namespace | 3.2 / 3.5 | 3.2 / 3.3 | 3.2 / 3.2 | same |
| OWL/XML: IRI value completion at the end (2182 classes, 2.5 MB) | 5.7 / 5.8 | 5.8 / 5.8 | 5.7 / 5.8 | same |
| RDF/XML: element name completion at the end (8000 classes, 3.0 MB) | 5.5 / 5.6 | 5.5 / 5.6 | 5.5 / 5.7 | same |
| check-cli: 202 files, 180,000 triples, 1 shape | 51.6 / 52.1 | 51.4 / 51.9 | 51.3 / 52.1 | same |
| big-file-peak: format --check, committed bytes per input byte | 54.4 / 54.4 | 54.4 / 54.4 | 54.4 / 54.4 | same |
| big-file-peak: check --no-shacl, committed bytes per input byte | 41.6 / 41.7 | 41.7 / 41.7 | 41.6 / 41.7 | same |

Every row of the 50 the scenarios print is within the control's spread;
the table keeps the rows of the paths this PR changes. The bench has no
row for `check` on one large RDF/XML file, where open point 6 finds a
regression. `jsonld:
completion in a key` is 0.5 ms at its minimum for all three binaries;
its medians differ by one step of the 0.1 ms rounding, in the control
too.

Instructions retired by `turtle-lsp check --no-shacl --root <folder>
<file>` (macOS `/usr/bin/time -l`), one file in its folder, 5 rounds of
`main`, branch and control in rotated order. Peak is the peak memory
footprint.

| File | main: instructions (min / median), peak | branch | control | Verdict |
|---|---|---|---|---|
| `people.jsonld` (6.6 MB, 300,000 lines, `bench/jsonld-gen.mjs`) | 1,294 / 1,302 M, 186.6 MB | 1,298 / 1,299 M, 186.5 MB | 1,298 / 1,300 M, 186.5 MB | same |
| `onto.ofn` (12.4 MB, 30,000 classes, the generator of `big-functional`) | 2,408 / 2,418 M, 227.1 MB | 2,350 / 2,355 M, 217.4 MB | 2,412 / 2,415 M, 227.1 MB | 2.6% fewer instructions, 9.7 MB less (ticket 16) |
| `pato.rdf` (20.9 MB, the corpus's PATO) | 2,304 / 2,313 M, 174.9 MB | 2,327 / 2,331 M, 174.8 MB | 2,307 / 2,309 M, 174.9 MB | regression: 0.76% more instructions (control 0.18% less), and 5% more cycles and wall clock (open point 6) |

The RDF/XML gap was measured again alone, 10 rounds on PATO and 10 on
PATO with its 9,074 comments taken out: instructions 1.008 times `main`
on both, control 1.002 and 1.000, so the comments are not the cause. The
cycles and the wall clock are in open point 6.

## Coverage

31 distinct bugs (0 critical, 2 high, 20 medium, 9 low) and 5 merged
duplicate rows (`B1/S3/S3-K2` beside `A1/S3/S3-11`, `A1/A2/A2-10` beside
`A1/S4/S4-4`, `A1/S5/S5-6` beside `A1/A3/A3-8`, `B1/S5/S5b-4` beside
`B1/S6/S6-N2`, `A1/S2/S2-9` beside `A1/S2/S2-3`), each in exactly one
ticket; plus issue #217 (tickets 18 to 20), which has no TSV row. They are
the 7, 17 and 7 bugs of old PRs 22, 23 and 24. Checked by a script over
`all-bugs.tsv` (`python3 -I SP/waveD/coverage.py <tree> 11`; SP is the
planning scratchpad, and the script goes with the PR description): it
reads the Findings column above, compares it with the F10 ids of
ROOT-CAUSE-PLAN.md section 2, asserts the severity split from the TSV,
that no id is in two tickets or in another PR's README, that each
duplicate sits beside its primary, that each id is named in its ticket
file, and that each ticket with findings has a "Red first" line that says
it fails on the base.

The whole plan (all 12 PRs, each open bug in exactly one ticket) is checked by
`python3 -I docs/audits/2026-12-15/coverage.py`; its last output, the PR waves
and the files shared between PRs are in [the map](../audit-fix/README.md).
