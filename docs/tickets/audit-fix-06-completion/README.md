# Tickets: audit fix 06, completion that follows the grammar

Spec: [docs/specs/audit-fix-06-completion.md](../../specs/audit-fix-06-completion.md).
Findings: [all-bugs.tsv](../../audits/2026-12-15/all-bugs.tsv), by
`audit/report/id`; plan: [ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md)
F5b and F5c (old PRs 13 and 14). Lock files in **bold**. Integration
branch: `fix/audit-06-completion`, built in PR wave C beside 07, 08 and 09.

Line numbers (`~:N`) are those of the planning tree (`main` 8d0766c5).
Waves A and B land first and move some of them; find each hunk by the
function the ticket names.

Every ticket with findings is red, then green. Each acceptance line that
starts with `Red first` names a test that the implementer shows failing on
the base (`main` at the commit the PR branch is cut from) before the fix,
also where the line does not repeat "Fails on the base". A `Red first`
line that names no file is a test in the file that the `Red first` line
before it names. Then comes the smallest fix at the root cause, then the
class test the ticket or the oracle ticket names.

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [One start-tag scan for the XML cursor](01-xml-tag-scan.md) | `A1/S6/S6-1`, `A1/A2/A2-08` | done | — | **`src/rdfxml/xml.rs`** (one new function), **`src/rdfxml/xml/cursor.rs`** (~:263-300, ~:455-503), **`src/rdfxml/expected.rs`** (~:574-700), **`src/owx/expected.rs`** (~:718-812), `test/rdfxml-completion.test.mjs`, `test/owx-completion.test.mjs` |
| 02 | [XML IRI values are matched as the reader reads them](02-xml-typed-value.md) | `A1/S4/S4-6`, `B1/S6/S6-K1`, `A1/S6/S6-2`, `B1/S4/S4b-3` | done | 01, 06 | **`src/features/completion/rdfxml.rs`** (~:461-692), **`src/features/completion/owx.rs`** (~:265-380), **`src/rdfxml/expected.rs`** (~:40-62, value arm of `at`), **`src/owx/expected.rs`** (~:61-88, value arms of `at`), the two Node files |
| 03 | [OWL/XML offers what the reader accepts](03-owx-offers.md) | `A1/A3/A3-1`, `A1/S6/S6-3`, `B1/S6/S6-K2`, `B2/T2/T2-05`, `B2/T2/T2-16`, `A1/A3/A3-11`, `B1/S6/S6-N4` | done | 01 | **`src/owx/expected.rs`** (~:212-234, ~:290-295, ~:670-706), `src/features/completion/owx.rs` (tests), `test/owx-completion.test.mjs` |
| 04 | [RDF/XML offers only what the grammar accepts](04-rdfxml-offers.md) | `A1/A2/A2-07`, `A1/A2/A2-09`, `B2/T2/T2-04`, `B1/S4/S4b-5` | done | 01 | **`src/rdfxml/expected.rs`** (~:233-243, ~:313-318, ~:442-545), **`src/features/completion/rdfxml.rs`** (~:314-455, ~:796-818), `src/rdfxml/grammar.rs` (one visibility), `test/rdfxml-completion.test.mjs` |
| 05 | [OWL Functional completion follows the ontology's phases](05-ofn-phases.md) | `A1/A3/A3-3`, `A1/S5/S5-2`, `B1/S5/S5b-2`, `A1/A3/A3-12`, `A1/S5/S5-4`, `B2/T2/T2-17` | done | — | **`src/ofn/expected.rs`** (~:240-470), **`src/features/completion/ofn.rs`** (~:97-102, ~:222-232), `src/ofn/grammar.rs` (one visibility), `test/ofn-completion.test.mjs` |
| 06 | [The reference being typed is not a candidate](06-self-use.md) | `A1/S6/S6-4`, `B1/S4/S4b-4`, `A1/S4/S4-7` | done | — | **`src/features/completion.rs`** (`finish` ~:642-682), **`src/features/completion/rdfxml.rs`** (two call sites), **`src/features/completion/owx.rs`** (one call site), `test/rdfxml-completion.test.mjs` |
| 07 | [Turtle offers nothing in a comment, an open string or a directive's name](07-turtle-gate.md) | `A1/A4/A4-08`, `A1/S8/S8-4`, `B2/T2/T2-02`, `B1/S8/B4`, `B2/T2/T2-12` | done | — | **`src/features/completion.rs`** (~:150-205, ~:829-841), `test/prefix-import.test.mjs` |
| 08 | [The Turtle slot comes from one walk of the statement](08-turtle-slots.md) | `A1/S8/S8-1`, `A1/S8/S8-5`, `B1/S8/B5`, `B2/T2/T2-18`, `B2/T2/T2-03` | done | — | **`src/features/completion.rs`** (~:76-83, ~:243-252, ~:901-943), `test/trig.test.mjs` |
| 09 | [A SPARQL item replaces what was typed and nothing else](09-sparql-edits.md) | `B2/T2/T2-19`, `B2/T2/T2-06`, `A1/A1/A1-06` | done | — | **`src/sparql/features/completion.rs`** (~:79-232), `src/features/embedded.rs` (~:557-604, if needed), `test/sparql-completion.test.mjs`, `test/shacl-sparql-editor.test.mjs` |
| 10 | [SPARQL slots inside paths, collections and after GRAPH](10-sparql-slots.md) | `B1/S2/S2b-4`, `B1/S2/S2b-5` | done | — | **`src/sparql/features/completion.rs`** (~:330-410, ~:473-537), `test/sparql-completion.test.mjs` |
| 11 | [The completion oracle](11-completion-oracle.md) | — | done | 01-10 | `tests/completion_oracle.rs` (new), **`tests/chaos.rs`** (~:838-858) |
| 12 | [Close-out, PR 06](12-close-out.md) | — | done | 01-11 | `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, the spec, this README |

Sizes (changed source lines, tests not counted): 01 M (net deletion), 02 M,
03 S, 04 M, 05 M, 06 S, 07 M, 08 M, 09 M, 10 S, 11 tests only, 12 docs
only. No L ticket.

## How the lock files stay apart

Inside this PR:

- **`src/features/completion.rs`**: 06 edits `finish` (~:642-682); 07 edits
  the gate and the replace range in `complete_in` (~:150-205) and the
  literal branch of `apply_ranking` (~:829-841); 08 edits the `Slot` enum
  (~:76-83), the keyword match (~:243-252) and `slot_at` (~:901-943).
  Three sets of separate hunks; new tests go beside the tests each ticket
  names, at separate places of the test module.
- **`src/sparql/features/completion.rs`**: 09 edits `completion_at` and
  `keywords` (~:79-232); 10 edits `context` and `slot_at` (~:330-410,
  ~:473-537). `test/sparql-completion.test.mjs`: 09 adds after ~:37, 10 at
  the end.
- **`src/rdfxml/expected.rs`**: 01 first (the scan callers, ~:574-700);
  then 02 (the `Expected` struct and the value arm of `at`) and 04 (the
  attribute branch of `at` ~:233-318 and `tag_attrs` ~:442-545) on
  separate hunks.
- **`src/owx/expected.rs`**: 01 first (~:718-812); then 02 (the `Expected`
  enum ~:61-88 and the attribute-value arms of `at`) and 03 (the `At::Text`
  arm ~:212-234, `ontology_attrs` ~:290-295, `declare` ~:670-706).
- **`src/features/completion/rdfxml.rs`**: 06 first (the call sites in
  `iris` and `elements`); then 02 (`values`, `iris`, `matcher`,
  ~:461-692) and 04 (`elements` ~:314-455, `fits` ~:796-818). 04 rebases
  its `elements` hunk on 06's one-line call.
- **`src/features/completion/owx.rs`**: 06 first (one call in `iri`), then
  02 (`iri`, `full`); 03 adds tests only.
- **`src/rdfxml/xml.rs`**, **`src/rdfxml/xml/cursor.rs`**: 01 only.
- **`src/ofn/expected.rs`**, **`src/features/completion/ofn.rs`**: 05 only
  in this PR.

Shared with other PRs of wave C (each PR on its own branch; the hunks do
not overlap):

- **`src/features/completion.rs`** (PR 07): PR 07 extracts the body of
  `namespace_terms_where` (~:366-412) and edits `guess_kind` (~:886-899,
  the term kind). This PR edits the hunks listed above; none of them is
  in those two functions. (`described_candidates` is not edited by
  either PR: PR 07 fixes its scan inside `Shortener`.)
- **`src/features/completion/ofn.rs`** (PR 07): PR 07 edits the prefix map
  at the top of `complete` (~:63), `terms` (~:115-158) and `kinds`
  (~:264-290). This PR edits the snippet call at the end of `complete`
  (~:97-102, 34 lines below PR 07's line) and `snippet` (~:222-232).
- **`tests/chaos.rs`** (PR 08): this PR edits
  `xml_completions_keep_the_parse` (~:838-858); PR 08 adds one assertion
  in `fix_all_keeps_the_tokens` (~:1318-1333).
- **`test/shacl-sparql-editor.test.mjs`** (PR 09): ticket 09 of this PR adds a
  completion case at the end of the completion section; PR 09 adds a
  rename case at the end of its own section.
- **`CHANGELOG.md`**, **`README.md`**, **`ARCHITECTURE.md`**: each PR's
  close-out adds its own lines; the PR that merges later rebases its
  close-out commit only.

- **`src/rdfxml/xml.rs`** (PR 09): this PR adds one function beside
  `Scanner` (~:312-460). PR 09 adds one field to `Prolog` (~:243-256)
  and sets it in the internal-subset reader (~:1360-1375).

Not shared in wave C: `src/rdfxml/xml/cursor.rs`, `src/rdfxml/expected.rs`,
`src/owx/expected.rs`, `src/features/completion/{rdfxml,owx}.rs`,
`src/ofn/expected.rs`, `src/sparql/features/completion.rs`, the four
completion Node test files.

## Ticket waves

Three tracks on disjoint files: XML and OWL Functional (01-06), Turtle (07,
08), SPARQL (09, 10).

1. **A:** 01, 05, 06, 07, 08, 09, 10 (seven slices).
2. **B:** 02, 03, 04 (after 01; 02 also after 06).
3. **C:** 11.
4. **D:** 12, after the full validation.

## Seams this PR builds on

- PR #220 (merged): the SPARQL subquery checkpoints and
  `navigation::target_at`; 09 and 10 keep its tests green.
- PR #221 (merged): the scanner-based `<Prefix>` detection
  (`owx::expected::{declarable, all_declared}`); 01 moves it to the one
  scan and 03 builds on it.
- PR 01 (wave A): JSON-LD completion, and its sweep in `tests/chaos.rs`
  (its ticket 10). 11 adds the other syntaxes in a new file, not beside
  that sweep, to keep `tests/chaos.rs` out of the wave's shared files as
  far as it can (see the spec's notes).
- PR 04 (wave B): `ClientCaps` carries snippet support to
  `ide::Session::completion`; 05 reads it as today and edits nothing
  there.

## Coverage

32 distinct bugs (0 critical, 2 high, 20 medium, 10 low) and 9 merged
duplicates, each in exactly one ticket, a duplicate beside its primary.
Checked by a script over `all-bugs.tsv`: it reads the Findings column of
the table above, compares it with the scope list of old PRs 13 and 14 (the
F5 ids of ROOT-CAUSE-PLAN.md section 2 minus the 12 JSON-LD rows of old
PR 5, split by section 4's counts), asserts the severity split from the
TSV, that no id is in two tickets, and that each id is named in its ticket
file (`python3 -I SP/waveC/coverage.py 06 <tree>`; SP is the planning
scratchpad, the script goes with the PR description).

The whole plan (all 12 PRs, each open bug in exactly one ticket) is checked by
`python3 -I docs/audits/2026-12-15/coverage.py`; its last output, the PR waves
and the files shared between PRs are in [the map](../audit-fix/README.md).

## Departures

Ticket 01. The one start-tag scan is `rdfxml::xml::raw_attrs`; the test
`raw_attrs_reads_what_the_scanner_reads` holds it to `Scanner`. The copies
in `cursor.rs` (`scan_start_tag`, the loop of `attr_name_at`) and in
`rdfxml/expected.rs` (`scan_tag`) read every tag as the scanner does, so
moving them changes one reading only, the first below. In
`owx/expected.rs`, `attribute` had one caller left, `owl_local`, under
`next_phase` (`declarable` and `all_declared` read the scanner since #221);
`next_phase` had a start-tag scan of its own, which went with them. Its
readings that differed from the scanner's, each now the scanner's:

| Input | Read before | Read now, as the scanner | Test |
|---|---|---|---|
| RDF/XML, inside `rdf:parseType="Triple"`: `<ex:C rdf:about="x>` at the end of the text | a complete start tag, because the text ends in `>`: the name is offered as a rename (no `rdf:Description`) | a tag not closed: a name being typed | `existing_rdf_description_in_parse_type_triple_is_not_retyped` |
| OWL/XML, after the cursor: `<x a=b/>` | an empty element | the value `b/` and `>`: `x` stays open, and what follows is inside it | `the_tags_after_the_cursor_are_read_as_the_scanner_reads_them` |
| OWL/XML: `<Import xmlns="urn:x" xmlns="…owl#">` | the first declaration | the last one | the same |
| OWL/XML: `<Import xmlns="urn:x<…` (no closing quote) | no declaration: the namespace in scope | a declaration, to the `<` | the same |
| OWL/XML: `<x>…</x!y>` | a name ends at the first character no name holds: `</x!y>` closes `x` | a name ends at a byte that ends one (`ends_name`): `</x!y>` closes nothing | the same |

The red tests of ticket 01 use the audit's triggers (white space after the
cursor: `rdf:about="x"| />`, `…owl#"|⏎`). The ticket's own examples
(`<ex:C rdf:about="x"|>`, `<Class IRI="#A"|/>`) offer nothing on the base
and are kept in the tests as controls.

Ticket 02. The helper is `completion::rdfxml::Typed`, built from what the
scanner reads (`Document::decoded`, which decodes `<IRI>` text as it
decodes a value: an IRI holds no white space) and the base that
`base_in` makes of the document's URL and `Expected.bases` (the
`xml:base` values in scope, from `Cursor::bases`). Where the ticket leaves
room:

- The leading-entity path stays: a value that starts with `&name;` still
  offers the terms used in the entity's namespace and writes `&name;local`.
  It offers the namespace's referenced terms, not only the described ones,
  which `Typed` does not.
- A text with no `#`, `/` or `:` is still a search on the local name, and
  its item is written whole. Only a text with a `#` or a `/` and no scheme
  is a relative reference.
- An item keeps the typed text up to its last `#`, `/` or `:` only where
  that text reads as the same part of the IRI and the result resolves back
  to the IRI; else it is written whole, escaped (`http&#58;//…/a&#x26;b`
  offers `http://…/a&amp;bc`).
- In OWL/XML the label of a full IRI is now the text written (escaped, or
  relative as typed), as in RDF/XML;
  `the_workspace_s_terms_by_local_name_or_by_iri` looks the item up by it.

Ticket 03. An `<IRI>` text run that ends at the end of the text or at a
start tag is still completed (an element being typed has no end tag yet);
only a comment, a CDATA section or a processing instruction after the run
gives no item. The ticket's words, "unless the run ends at the element's
end tag", would also have ended completion in `<AbbreviatedIRI>|` at the
end of the text, which `a_value_takes_the_iris_of_its_element_s_kind`
pins.

Ticket 04. The grammar had no function for the element-name test: it was
written at two places of `grammar.rs` and a third time in
`expected::makes_a_triple`. It is now `grammar::names_element`
(`pub(crate)`, named by completion through `rdfxml::expected`), and
`RESERVED_ELEMENTS` is private again. What the attribute offers do where
the ticket leaves room:

- Beside text, `rdf:datatype` is still offered (a typed literal is one
  object); beside a child node it is not. `rdf:resource` and `rdf:nodeID`
  are offered only on an empty body.
- `rdf:parseType` is offered as before, whatever the body: it does not fix
  the object, and its values have their own rule (`parse_type_offer`).
- The body is read only for a complete start tag. In a tag that a `<` or
  the end of the text cuts, what follows is not its content yet (a new
  property element typed above the others), and every attribute is offered
  as before. The same holds for the triple rule, as in the element branch.
- In a triple term, a complete tag is not offered `rdf:type` (a node
  element) or `rdf:ID` (a property element, which reifies): each makes a
  triple of its own.
- `every_item_at_every_offset_adds_no_error` now accepts attribute names
  with a value written in them; its exemption is left only for a tag still
  being typed.

Ticket 11. `tests/completion_oracle.rs` sweeps one small document per
syntax: the cursor at every character boundary of the whole document,
and at the end of each prefix of it cut at a token boundary (the nested
sweep, every offset of every cut, is quadratic; the two sweeps cover the
same places in under 3 s). Where the ticket leaves room:

- N-Triples and N-Quads offer nothing (`features::completes`): for them
  the oracle asserts that no item is offered at any offset, against the
  acceptance line "none is 0".
- Property 3 compares the kinds of error (a message with what it quotes
  replaced by `_`) with those of the placeholders the syntax allows best
  there (the fewest errors): a name, an IRI or a literal; the word as it
  was, when the item only adds to it; no attribute, for an attribute item.
  A keyword's errors count only within it, its operands being still to
  type; at the end of a cut text, one that runs from the keyword to the
  end of the text is not counted (the full sweep covers the same
  offsets). A term's, and an extending item's, count up to the next word.
  Named allowance (Neon review): a SPARQL function and a declaration's
  prefix name count as a keyword, their operands still to type; every
  other item counts up to the next word. Property 4 lexes functions too.
- Named allowances: an XML element's "needs the attribute" while its tag
  is typed; a prefix item (`owl:`) is checked with a local name after it,
  but not in a prefix declaration; an attribute item with a value written
  in it (as in `tests/chaos.rs`); `rdf:li` reads back as `rdf:_n`;
  `rdf:Description` reads back as no term; in the cut sweep a term that
  reads back as nothing (its tag not closed) is counted, not failed.
- Reverts tried: 01 (`attr_name_at` accepting the place right after a
  value) trips property 3; 07 (the comment gate) trips property 4 (a
  comment makes no error); 09 trips property 3 (`PREFIX DELETE DATA <…>`,
  `GROUP BY BY`). No revert trips properties 1 or 2.
- What the oracle found, none of it among the 32 findings, each fixed in
  its own `06/11:` commit with a unit test on the reduced input: an item
  joined to the token at the cursor (`true2020`; `features::completion::
  spaced`); Turtle and TriG offering terms past an object and directives
  after a graph name; OWL Functional offering terms on a constructor's
  name and before a string; SPARQL offering keywords where a prologue IRI
  goes, `WHERE`/`FROM`/`NAMED` out of order, functions after `AS`, `IN`
  before an operand, aggregates in an aggregate, and `UNION` after
  anything but a group of its own.
- `xml_completions_keep_the_parse` (`tests/chaos.rs`) checks an
  attribute-name item with a value written in it; its exemption is gone.
  Named allowance: in a tag still being typed, both sides are read with
  the tag closed empty where it is cut (ticket 04: what follows is not
  its content yet).

## Open points

- **PR 07, ticket 06, part S5b-5** (project prefixes in OWL Functional
  completion): done, in commit `07/06: OWL Functional completion offers
  the project's prefixes (S5b-5)`. `Session::completion` passes
  `Workspace::project_prefixes_for` of a `.ofn` document through
  `completion::complete_with` to `ofn::complete`.
- **Decision for the maintainer: completion in an `sh:select` string not
  yet closed** (user story 23). Ticket 07's gate holds the cursor in a
  string that is not closed, so such a string now gets no completion. On
  `main` it got Turtle terms, never SPARQL: the embedded query reads only
  a closed literal. Checked with one request in
  `sh:select """SELECT $this WHERE { $this ex:p ?o . FI` on both binaries:
  `main` offers 16 Turtle terms (`rdf:first`, `foaf:firstName`, …), the
  branch offers nothing; with the string closed, both offer `FILTER` first
  and the same 17 items. Should a string not yet closed get SPARQL
  completion? That needs the embedded query to read an open literal up to
  the end of the text or the cursor; it is not built.

## Follow-ups

From the Neon re-check of the review fixes; not regressions, so not in
this PR:

- SPARQL: `spaced` runs only before a name character, so an item written
  before a `-` that a prefixed name takes in is joined to it
  (`ex:Pump-1` reads as one name). Wrong on `main` too.
- OWL Functional: the `rdf:langString` filter at a literal's datatype
  reads the `^^` just before the word, so with a comment between them
  (`"1"^^ # c` then `rdf:lang|`) the item is still offered.
- The oracle: Turtle's `true` and `false` are keyword items, so property
  3 reads their errors only within them; one written where the token
  after the cursor already fills the slot is not caught.

## Validation (17 December 2026)

The checks ran on `1cb2b527` (ticket 11 and `origin/main` 7d408706 merged
in; the close-out changes documents only), one at a time, each test run
under `timeout 120`. Native test builds were release builds without LTO,
as in CI's test jobs. The machine was shared with other agents' builds
and benchmarks: load average 33 to 53 on 12 CPUs.

| Check | Result |
|---|---|
| `cargo fmt --check`, Clippy on all targets with warnings denied | Passed |
| Library unit tests (`--skip timing_`) | 1,836 passed |
| `timing_` tests, one thread | 68 of 70 passed; the two failures are flakes under load that fail on `main` too (below) |
| `tests/`, 25 files one at a time (`completion_oracle` among them) | 167 passed, 1 failed: `vocabulary::three_corpus_files_get_only_the_listed_unknown_terms`, which fails the same way on `main` (below). `completion_oracle` 9 passed in 3.7 s, `chaos` 71 passed |
| Public interface (`--doc`) | 1 passed |
| 70 Node files in `test/`, one at a time (`latency` with one thread) | 1,034 passed, 1 todo (still pending), 0 failed |
| `node web/build.mjs`, then `web/test/engine.test.mjs` | Built; 46 passed |
| VS Code: `npm run build` and the 18 Node test files | 194 passed |
| `python3 -I docs/audits/2026-12-15/coverage.py`, and the PR's coverage script (`SP/waveC/coverage.py 06`) | Both passed: 32 distinct bugs (0 critical, 2 high, 20 medium, 10 low) and 9 merged duplicates, each in exactly one ticket. Each of the 41 IDs is under Unreleased in `CHANGELOG.md` once |
| Processes after the runs | No `turtle-lsp` process of these runs left |

Failures, each compared with `main` (`origin/main` 7d408706, its test
binaries built the same way in a separate target folder):

- `reasoning::worker::tests::timing_a_costly_type_stops_only_itself`: alone,
  1 of 3 runs passed on the branch and 2 of 3 on `main`.
- `workspace::tests::timing_typing_in_the_middle_of_a_big_file_is_spliced`:
  alone, 2 of 3 passed on the branch and 1 of 3 on `main`. Both tests are
  wall-clock checks of code this PR does not touch; lanes 06a and 06b saw
  them fail on the wave's base too.
- `vocabulary::three_corpus_files_get_only_the_listed_unknown_terms` fails
  on `main` with the same message: `brick.ttl` of the local corpus
  (downloaded in October) has terms the test does not list
  (`unit:CentiM_H20_4DEG_C`, `unit:Kilo-FT3`, `rdf:Class`). It reads the
  corpus, not the code of this PR.
- The first `query_budget` run timed out while cargo waited for a lock
  held by the benchmark builds; run again alone, it passed (2 tests).

### Benchmark

`node bench/perf.mjs` against `origin/main`, on the loaded machine, not a
quiet one: a departure from the ticket's "quiet machine, three runs". Both
binaries were built with the shipped profile (`cargo build --release
--locked`, fat LTO), each in its own target folder; a second copy of the
`main` binary is the A/A control. Each round runs `main`, the branch and
the control once, the order rotated by one each round; `TURTLE_LSP_BIN`
selects the binary (a run with a binary that does not exist fails, so the
selection is real). First 12 rounds of `--only
typed-completion,xml-completion,requests-100k,editing`; then `editing`,
`typed-completion` and `xml-completion` again alone, 24 rounds each. The
table gives the 24-round figures where they exist. Each figure is the p50
of one run, in ms; min and median are over the rounds.

| Scenario | Row | Rounds | `main` min / median | Branch min / median | Control min / median |
|---|---|---|---|---|---|
| editing | `initialize` | 24 | 3.1 / 11.8 | 3.5 / 12.1 | 3.6 / 12.6 |
| editing | `index-ready` | 24 | 33 / 88.1 | 38.9 / 86.4 | 43.3 / 76.2 |
| editing | `open` | 24 | 10.7 / 15.9 | 11.7 / 15.2 | 11.5 / 16 |
| editing | `keystroke` | 24 | 3.8 / 5.3 | 4.7 / 5.3 | 4.9 / 5.3 |
| editing | `completion-prefixed` | 24 | 0.4 / 0.8 | 0.5 / 0.8 | 0.5 / 0.9 |
| editing | `completion-empty` | 24 | 0.2 / 0.4 | 0.2 / 0.5 | 0.2 / 0.4 |
| editing | `completion-predicate` | 24 | 0.7 / 1.6 | 1 / 1.6 | 1.1 / 1.6 |
| editing | `completion-object` | 24 | 1 / 1.7 | 1.3 / 1.7 | 1.1 / 1.6 |
| editing | `definition` | 24 | 0.1 / 0.4 | 0.1 / 0.3 | 0.1 / 0.3 |
| editing | `document-symbol` | 24 | 14.2 / 16.6 | 15.6 / 16.7 | 15.7 / 16.9 |
| editing | `semantic-tokens` | 24 | 9.6 / 11.2 | 10.7 / 11.3 | 10.5 / 11.3 |
| editing | `inlay-hint` | 24 | 0.2 / 0.5 | 0.2 / 0.6 | 0.2 / 0.6 |
| editing | `format` | 24 | 10 / 12.3 | 11.6 / 12.4 | 11.2 / 12.1 |
| editing | `run-query` | 24 | 36.1 / 39.8 | 35.2 / 40.2 | 34.8 / 39.4 |
| typed-completion | `typed-index` | 24 | 37.3 / 66.7 | 32.3 / 67.6 | 28.4 / 58.9 |
| typed-completion | `typed-object` | 24 | 1.3 / 1.7 | 1.2 / 1.7 | 1.3 / 1.7 |
| typed-completion | `typed-predicate` | 24 | 0.6 / 1 | 0.5 / 1 | 0.6 / 1 |
| typed-completion | `typed-object-word` | 24 | 12.5 / 25.1 | 10.4 / 26.6 | 11.7 / 22.4 |
| typed-completion | `typed-jsonld-prefixed` | 24 | 21.7 / 54.3 | 13.3 / 54.8 | 16.1 / 46.2 |
| typed-completion | `typed-jsonld-word` | 24 | 28.6 / 101.5 | 31.1 / 99.8 | 26.8 / 89.6 |
| typed-completion | `typed-sparql-word` | 24 | 6.1 / 7.7 | 6.7 / 7.6 | 6.3 / 7.6 |
| xml-completion | `owx-completion` | 24 | 12.6 / 20.3 | 10.6 / 17.2 | 12.4 / 16.9 |
| xml-completion | `owx-completion-middle` | 24 | 9.4 / 12.3 | 6.5 / 11.9 | 10.2 / 13.3 |
| xml-completion | `rdfxml-completion` | 24 | 11.7 / 24.5 | 10 / 22 | 12.5 / 25.3 |
| xml-completion | `rdfxml-completion-middle` | 24 | 6.6 / 9.7 | 7.3 / 9.7 | 7.6 / 9.7 |
| requests-100k | `semantic-tokens-range-100k` | 12 | 0.4 / 0.5 | 0.1 / 0.5 | 0.1 / 0.4 |
| requests-100k | `completion-100k` | 12 | 0.9 / 1.2 | 0.7 / 1.1 | 0.6 / 1 |
| requests-100k | `hover-100k` | 12 | 0.2 / 0.4 | 0.1 / 0.4 | 0.1 / 0.3 |
| requests-100k | `embedded-completion-100k` | 12 | 4.5 / 4.8 | 4.2 / 4.8 | 4.1 / 4.8 |

No row is slower on the branch than the gap between `main` and the
control. The rows with a wide spread (`index-ready`, `typed-index`, the
JSON-LD rows, `typed-object-word`, the first request of each XML file)
move by as much between `main` and its own copy as between `main` and the
branch. In the 12-round run three short rows read 0.1 to 0.2 ms higher on
the branch (`completion-prefixed` 0.9 against 0.8, `completion-predicate`
1.7 against 1.5, `typed-predicate` 1.0 against 0.9); in the 24-round runs
alone their medians are equal. In the 24-round run `completion-empty` reads
0.5 on the branch against 0.4 on `main` and on the control. The bench
reports to 0.1 ms, which limits these rows, so the three Turtle completion
requests of `editing` were measured again at a finer grain: the bench's
`big.ttl` (5,000 subjects) with the same last line, 300 requests a round
after 30 not counted, 8 rotated rounds, the p50 of each round in µs:

| Request | `main` min / median | Branch min / median | Control min / median |
|---|---|---|---|
| `ex:new a ` (`completion-empty`, 6 items) | 197 / 461 | 330 / 472 | 218 / 566 |
| `ex:new a foaf:Person ; ` (44 items) | 729 / 988 | 595 / 1,007 | 550 / 1,018 |
| `ex:new a foaf:` (75 items) | 681 / 772 | 691 / 785 | 461 / 669 |

The branch is 11 to 19 µs over `main`, inside the 30 to 105 µs between
`main` and its own copy. The request is mostly the round trip over stdio:
the walk of the statement (`place_at`) and the typed-term check
(`typed_term`) were measured in process by lane 06b at 0.06 and 0.16 µs.

Every row returns the same number of items and bytes on both binaries
(one `--json` run of each), except `embedded-completion-100k`: 89 items on
the branch, 90 on `main`. The item that went is `UNION`, at the start of a
pattern after a triple's `.`, which the oracle's fix of `06/11` removes on
purpose (`UNION` follows a group only).
