# Tickets: audit fix 12, imports and the leftovers

Spec: [docs/specs/audit-fix-12-imports-and-leftovers.md](../../specs/audit-fix-12-imports-and-leftovers.md).
Findings: [all-bugs.tsv](../../audits/2026-12-15/all-bugs.tsv), by
`audit/report/id`; plan: [ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md)
F11 (old PR 25), the 12 singletons and the hygiene pass of section 3
(old PR 27). Lock files in **bold**. Integration branch:
`fix/audit-12-imports-and-leftovers`, built in PR wave D beside 10
(`shacl`) and 11 (`parsers`), after waves A to C (PRs 01 to 09) are
merged. It merges last: ticket 19 waits for PRs 10 and 11. Line numbers
(`~:N`) are those of the planning tree (`main` 8d0766c5); the earlier
waves move some of them.

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [A fetch answer is a document only when it is one; every `Link` field is read](01-fetch-answers.md) | `B2/T7/b2-T7-7`, `B2/T7/b2-T7-4`, `B2/T7/b2-T7-5` | done | — | **`src/fetch.rs`** (`get_from` ~:212-249), **`src/jsonld/loader.rs`** (`alternate_jsonld` ~:693-711), **`test/cli.test.mjs`** |
| 02 | [One web-scheme check; the Fetch fix for an import mapped to a URL](02-web-scheme-and-mapped-fetch.md) | `B2/T7/b2-T7-8`, `B2/T7/b2-T7-3` | done | 01 (lock); PR 08 (ticket 08) | **`src/jsonld/loader.rs`** (~:75-86, ~:153-164, ~:186-188), **`src/imports/load.rs`** (~:189, ~:210-221), **`src/imports/mod.rs`** (`Done`, `diagnostics_with`, `fetch_actions` ~:577-652), **`src/features/quickfix.rs`** (`FixData` ~:38-75), **`src/imports/worker.rs`** |
| 03 | [The cache: a copy is read against the URL it came from, and a context is not an ontology](03-cache-sidecar.md) | `A1/S9/S9-4` (+dup `A1/A5/A5-5`), `B2/T7/b2-T7-12`, `B2/T7/b2-T7-10` | done | 02 (lock) | **`src/fetch.rs`** (~:571-598), **`src/imports/load.rs`** (`load`, `cached`, `store`, `belongs_to`, `load_file`), **`src/jsonld/loader.rs`** (~:481-511), `src/workspace.rs` (`open_doc_from` ~:438-479), `src/workspace/document.rs` (~:16-33, ~:226-301), **`src/imports/worker.rs`** (tests), **`test/imports.test.mjs`**, **`test/cli.test.mjs`** |
| 04 | [An import is parsed with its contexts and project prefixes](04-import-parse-inputs.md) | `B1/S9/B1-S9-3`, `B2/T7/b2-T7-9` | done | 03, 07 (lock) | **`src/imports/load.rs`** (`load`, `load_file`, `parse`), **`src/imports/worker.rs`** (`Memo`, `resolve`), **`src/imports/mod.rs`** (`Request`, `resolve_now`, `sync`), **`src/jsonld/loader.rs`** (a constructor ~:336), `src/workspace/prefixes.rs` (~:85-151, ~:255-282), **`src/batch.rs`** (`Input::new` ~:566), `src/server.rs` (`sync_imports` ~:1267-1277) |
| 05 | [The XML catalog is read by the XML scanner](05-catalog-scanner.md) | `B2/T7/b2-T7-1`, `B1/S9/B1-S9-4` | done | — | `src/imports/catalog.rs` (~:71-203) |
| 06 | [Import jobs: retries add up, and an empty request stops the queue](06-worker-jobs.md) | `B2/T7/b2-T7-2`, `B2/T7/b2-T7-6` | done | — | **`src/imports/mod.rs`** (`Job`, `Imports`, `sync`, `fetch`), **`src/imports/worker.rs`** (`worker` ~:58-101, `resolve` ~:106-108), **`test/imports.test.mjs`** |
| 07 | [Import statuses: found by index, named by their own spelling, a failure below shown above](07-resolve-tail.md) | `A1/A5/A5-13`, `B1/S9/B1-S9-9`, `B2/T7/b2-T7-13` | done | 06, 02 (lock) | **`src/imports/worker.rs`** (`resolve` ~:111-164), **`test/cli.test.mjs`** |
| 08 | [`"x"@base` is a language tag; a TriG block after a failed directive is read whole](08-lexer-context.md) | `B1/S1/b1-S1-1`, `B2/T4/b2-T4-3` | done | — | `src/syntax/lexer.rs` (~:126-161, ~:317-332), `src/syntax/splice.rs` (~:301-318, ~:831-889), `test/incremental.test.mjs`, `test/trig.test.mjs` |
| 09 | [`~ []` is a reifier](09-anonymous-reifier.md) | `A1/S1/S1-4` | done | — | `src/syntax/parser.rs` (~:1730-1739), `src/features/format.rs` (~:458-466), `src/syntax/parser/tests.rs`, **`tests/format.rs`** |
| 10 | [Many short property paths with `FILTER` or `BIND` between them are not "too large"](10-sparql-path-runs.md) | `B1/S2/S2b-3` | done | — | `src/sparql/lexer.rs` (~:984-990), `src/sparql/tests.rs` |
| 11 | [A reasoning finding: once per contradiction, drawn on the term](11-reasoning-findings.md) | `B1/S10/S10b-4`, `B1/S10/S10b-6` | done | — | `src/reasoning/diagnostics.rs` (~:77-81, ~:218-230), `test/reasoning.test.mjs` |
| 12 | [A label or comment is shown as text, not run as Markdown](12-hover-markdown.md) | `A1/S8/S8-8` | done | — | `src/features/hover.rs` (~:333-340), `test/display.test.mjs` |
| 13 | [VS Code: numbers sort exactly; an escaped IRI is one IRI](13-vscode-sort-and-grammar.md) | `B2/T8/b2-T8-2`, `B2/T8/b2-T8-17` | done | — | `editors/vscode/src/query-results-view.js` (~:297-303), `editors/vscode/syntaxes/turtle.tmLanguage.json`, `editors/vscode/syntaxes/sparql.tmLanguage.json`, `editors/vscode/test/query-results.test.mjs`, `editors/vscode/test/grammar.test.mjs` |
| 14 | [An empty JSON-LD file is formatted](14-empty-jsonld-format.md) | `A1/S3/S3-10` | done | — | `src/jsonld/format.rs` (~:21-26), **`test/cli.test.mjs`**, **`tests/format.rs`** |
| 15 | [OWL/XML: an absolute IRI whose dot segments are removed gets a warning](15-owx-dot-segments.md) | `B1/S6/S6-N3` | done | — | `src/owx/reader.rs` (`joins` ~:962-990), `src/owx/tests.rs`, `src/owx/timing.rs` |
| 16 | [A file named on the command line and skipped makes the run incomplete](16-skipped-named-file.md) | `A1/S10/S10-5` | done | — | `src/cli/files.rs` (~:344-371), **`src/cli/mod.rs`** (help, other branch only), **`test/cli.test.mjs`**, `test/cli-help-examples.test.mjs` |
| 17 | [The chaos tests ask every request; the oracle edits a second file](17-chaos-and-oracle-coverage.md) | — (CI gap 12, issue #97) | done | 01-16, 18 | `tests/chaos.rs`, `src/oracle.rs` (~:61-131, ~:243-285) |
| 18 | [Clean-ups in files no other PR of this wave edits](18-hygiene-early.md) | — (plan 3C) | done | 02 (lock) | **`src/features/quickfix.rs`** (~:670-695), `src/ide/edit.rs` (~:78-87), `src/cli/codes.rs`, `src/cli/args.rs`, `src/cli/query.rs` (~:39), `src/vocab.rs`, `src/features/completion/owx.rs`, `src/workspace/kinds.rs` |
| 19 | [Clean-ups that wait for PRs 10 and 11](19-hygiene-after-merge.md) | — (plan 3C) | done | the merge of PR 10 and PR 11; 18 | `src/lib.rs`, `src/sparql/mod.rs`, `src/jsonld/mod.rs`, `src/features/refactor.rs`, **`src/cli/mod.rs`**, `src/features/shacl_validate.rs`, `src/shacl/sparql.rs`, `src/features/shacl_lint/sparql.rs`, **`src/batch.rs`**, `src/cli/check.rs`, `src/cli/output.rs`, `src/cli/format.rs`, `src/cli/query.rs`, `src/cli/codes.rs`, `src/main.rs`, `web/engine/src/api.rs`, `src/ofn/mod.rs`, `src/owx/mod.rs`, **`test/cli.test.mjs`** |
| 20 | [Placeholder: a reasoning run stops inside a round](20-in-round-cancel.md) | — (PR 04's ticket 22, if it moves; needs turbowl#22) | todo (placeholder) | the release of turbowl#22; PR 04's close-out | `Cargo.toml`, `Cargo.lock`, `web/engine/Cargo.lock`, `src/reasoning/worker.rs` (tests), `test/query-lsp.test.mjs` |
| 21 | [Close-out, PR 12](21-close-out.md) | — | todo | 01-20 | `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, `AGENTS.md`, the spec, this README |
| 04/19 | [One "newest job wins" worker](../audit-fix-04-protocol/19-worker-latest.md) (carried from PR 04) | — (plan items O2, O7) | todo | the merge of PR 10 | `src/worker.rs`, `src/features/shacl_validate.rs`, `src/server/shacl.rs`, `src/reasoning/worker.rs`, `src/reasoning/diagnostics.rs`, `src/server/reasoning.rs`, `src/server/workspace_diagnostics.rs` |

**Carried from PR 04.** PR 04's close-out moved two of its tickets here.
Its ticket 19 (`worker::Latest`, row `04/19` above) closes no finding and
was not started (decision 04-D). Its file stays in PR 04's folder,
unchanged, and keeps its number; it is built after PR 10 is merged, beside
ticket 19 here, because it edits `src/features/shacl_validate.rs`,
`src/server/shacl.rs` and `src/reasoning/worker.rs`, which PR 10 edits. The
import worker of ticket 06 can then move onto it (a follow-up of PR 04).
Its ticket 22 (in-round cancel) waits for the release of turbowl#22: ticket
20 here holds it.

Sizes (changed source lines, tests not counted): S: 01, 02, 05 (net
deletion of about 35 lines), 06, 08, 09, 10, 11, 12, 13, 14 (one line),
15, 16 (two lines), 18, 20. M: 03 (about 120), 04 (about 150), 07 (about
80), 19 (about 120, more deleted than added). No ticket is L. 17 is test
code and the oracle (about 300 lines), plus the fixes it leads to; 21 is
documents only.

## How the lock files stay apart

Two groups that share no source file: imports (01 to 07) and the
singletons (08 to 16). The hygiene tickets 18 and 19 touch one import
file each (`quickfix.rs`, `batch.rs`), after its import ticket.

- **`src/jsonld/loader.rs`**: 01 (`alternate_jsonld` ~:693-711), then 02
  (`NoNetwork::load`, `bundled`, `is_web` ~:75-188), then 03
  (`Inner::cached`, `Inner::save` ~:481-511), then 04 (a constructor
  beside ~:336). Separate functions, taken in this order because 02 to 04
  are a chain in `load.rs`.
- **`src/imports/load.rs`**: 02 (`load` ~:189, ~:210-221), then 03
  (`load` ~:252-264, `cached`, `store`, `belongs_to`, `load_file`), then
  04 (`parse`, the loader and prefix parameters through `load` and
  `load_file`, the memo check).
- **`src/imports/mod.rs`**: 06 (`Job`, `Imports`, `sync` ~:448-504,
  `fetch`) and 02 (`Done`, `diagnostics_with`, `fetch_actions`) edit
  separate items and run in different ticket waves; 04 (`Request`,
  `resolve_now`, `sync` ~:394-447) is last.
- **`src/imports/worker.rs`**: 06 (`worker` ~:58-101 and `resolve`
  ~:106-108) and 02 (one set in `resolve`'s answer, and tests), then 07
  (the queue and the end of `resolve` ~:111-164), then 04 (`Memo`, the
  loader built at the top of `resolve`). 03 adds tests only.
- **`src/fetch.rs`**: 01 (`get_from`), then 03 (the sidecar functions
  ~:571-598).
- **`src/features/quickfix.rs`**: 02 (one variant of `FixData`
  ~:38-75), then 18 (`code_actions` ~:670-695).
- **`src/batch.rs`**: 04 (one argument at ~:566); 19 (`Problem` ~:196),
  after the merge of PR 10.
- **`src/cli/mod.rs`**: 16 only in its other branch (two help
  sentences); 19 (~:10, ~:263, ~:358).
- **`test/cli.test.mjs`**: 01, 03, 07, 14, 16 and 19 each add one test
  beside the test their file names. **`test/imports.test.mjs`**: 03, 06.
  **`tests/format.rs`**: 09, 14, new tests.

### Files shared with PR 10 and PR 11 (same PR wave)

Edited at the same time, at separate functions:

- `src/owx/reader.rs`: ticket 15 here (`joins` ~:962-990); PR 11 tickets
  16 (`finish` ~:596-603) and 17 (`literal_body` ~:1538-1552).
- `src/owx/tests.rs`: ticket 15 here (a new test, one expected list at
  ~:636); PR 11 ticket 14 (one count at ~:1279).
- `src/owx/timing.rs`: ticket 15 here (one test at ~:454); PR 11 tickets
  01 (the visibility of `work`) and 16 (one new test).
- `src/jsonld/format.rs`: ticket 14 here (`format` ~:21-26 and one
  test); PR 11 ticket 19, if it is built (`write` ~:63, `same` ~:112).
  Separate functions.
- `src/sparql/tests.rs`: ticket 10 here; PR 11 tickets 08 to 11. New
  tests at separate places.
- `src/batch.rs`: ticket 04 here (`Input::new` ~:566, one argument); PR 10
  tickets 11 and 12 (`analyse_in`, `try_diagnostics`, a new method).
- `src/server.rs`: ticket 04 here (`sync_imports` ~:1267-1277); PR 10
  ticket 12 (`reason` ~:1962-1990).
- `test/cli.test.mjs`: tickets 01, 03, 07, 14, 16 here; PR 10 tickets 08,
  11, 12. New tests at separate places.
- `tests/format.rs`: tickets 09 and 14 here (new tests); PR 11 ticket 19
  (one line at ~:555, if built).
- `tests/chaos.rs`, `src/oracle.rs`: ticket 17 here; PR 11 ticket 20
  only if it is built, and then after 17.
- `src/syntax/splice.rs`: ticket 08 here (`Splice::new` ~:301-318, `relex`
  ~:831-889); PR 11 ticket 20 only if it is built (~:201-204).
- `src/reasoning/worker.rs`: ticket 20 here (tests only, if PR 04 moves
  its ticket 22); PR 10 ticket 12 (one helper).
- `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`: the three close-outs.

Edited here only after PRs 10 and 11 are merged (ticket 19): `src/lib.rs`,
`src/sparql/mod.rs`, `src/jsonld/mod.rs`, `src/ofn/mod.rs`,
`src/owx/mod.rs`, `src/features/shacl_validate.rs`, `src/shacl/sparql.rs`,
`src/features/shacl_lint/sparql.rs`, `src/cli/check.rs`,
`src/cli/output.rs`, and `Problem` in `src/batch.rs`.

Not shared, against the plan's file lists: `src/rdfxml/xml.rs` (ticket 05
only calls the scanner), `src/analysis.rs` and `src/jsonld/context.rs`
(the import tickets only call them), `src/query/mod.rs`.

## Ticket waves

At most 8 slices at a time.

1. **A:** 01, 05, 06, 08, 09, 10, 11, 12.
2. **B:** 02 (after 01), 13, 14, 15, 16.
3. **C:** 03 (after 02), 07 (after 06 and 02), 18 (after 02).
4. **D:** 04 (after 03 and 07).
5. **E:** 17 (after 01 to 16 and 18).
6. **F:** 19, after PR 10 and PR 11 are merged and this branch is rebased
   on them.
7. **G:** 21, after the full validation.

Ticket 20 has no place in the waves: it is done when turbowl#22 is
released and PR 04 has moved it, or it is closed.

## Seams this PR builds on

- PR 06 (wave C): the one XML scanner. `rdfxml::xml::Scanner` is
  `pub(crate)` already and PR 06 leaves its events as they are; PR 06's
  spec counts the catalog's own tag reader as this PR's (ticket 05).
- PR 08 (wave C): ticket 08 there gives `imports::fetch_actions` one
  range map; ticket 02 here adds the mapped-import mark to it. Tickets
  05 and 06 there edit `features::quickfix` and the code-action routing;
  ticket 18 here moves the `only` filter after them.
- PR 03 (wave B): `workspace::Effects` for deleted folders (a deleted
  catalog folder reaches the import pass through it), the prefix file's
  state (`workspace/prefixes.rs`; ticket 04 here), the file-kind table
  (`workspace/kinds.rs`; ticket 18's comment), line ends in `syntax`
  (ticket 08).
- PR 01 (wave A): the document key (`workspace::uri::normalize_uri`; no
  `DocKey` type lands) and the single active layer (`workspace.rs`;
  ticket 03 here adds a base to an opened cached copy); the byte order
  mark readers (ticket 18 leaves `run_query.rs` to it).
- PR 04 (wave B): the request match and the wire (ticket 17 sweeps
  them); `worker::Latest` is not used by the import worker (ticket 06);
  ticket 22 there is ticket 20 here if it moves.
- PR 07 (wave C): `Knowledge::term_kind` and the shown name in
  `features/hover.rs` (ticket 12 edits another function); ticket 14
  there edits `syntax/parser.rs` (ticket 09).
- PR 05 (wave B): ticket 03 there edits
  `editors/vscode/src/query-results-view.js` (the panel acts on the run
  it shows); ticket 13 here edits only `compareText`.
- PR 09 (wave C): its rename oracle (`tests/rename_oracle.rs`) is one
  more guard for ticket 08's lexer change.
- PR 10 and PR 11 (this wave): ticket 19 only, after their merge.

## Open choices local to this PR

- **12-A (ticket 03):** a cache written by the released version: a
  context is still found under its old name; an old JSON-LD import copy
  is fetched again. The other option keeps old import copies, with their
  possible wrong content.
- **12-B (ticket 04):** a context written relative to a catalog-mapped
  file is found beside the file. The other option reports the import as
  truncated.
- **12-C (ticket 07):** a failed import of an import is a warning on the
  importing line; the other option is the information level.
- **12-D (ticket 02):** the worker's answer names the imports whose
  target is a web URL; the other option is a field on the public
  `Status`.
- **12-E (ticket 01):** an empty HTTP 204 is a document.

## Departures

(none yet)

## What ticket 17 found

- **CI chaos, seed 1592590355** (`mutated_rdfxml_never_panics_1`
  iteration 1369, `_4` iteration 29968; on `main` too): completing
  `rdf:parseType` on a property element with text or a node element in it
  added "text where RDF/XML has only elements". The server offers the
  attribute there on purpose (audit A1/A2/A2-07,
  `test/rdfxml-completion.test.mjs`); the chaos check wrote `Resource`,
  which holds neither. It writes `Literal`, which holds any content.
  Reduced input:
  `a_parse_type_on_a_property_element_with_content_is_checked_with_literal`
  in `tests/chaos.rs`. No product change (ecb00524).
- **CI-size chaos, default seed** (`mutated_turtle_never_panics`,
  iterations 2271, 9259 and 23111 at `CHAOS_ITERS=30000`): removing an
  unused prefix line turned the `@prefix` after it into a language tag,
  as the string before it was one the line end cut (`'s TriG` on a
  comment's broken line). A regression of ticket 08: a string that is
  not closed takes no tag (`syntax::lexer::tag_follows`). Reduced input in
  `a_directive_word_after_a_string_is_a_language_tag`.
- **CI-size chaos, seed 1592590355** (`mutated_turtle_never_panics`,
  iterations 17727, 10576 and 29945 at `CHAOS_ITERS=30000`): the chaos
  check of an edit's tokens lexed a window from two tokens before the
  edit, on the rule that the Turtle lexer looks only ahead. Since ticket
  08 it reads `@base`, `@prefix` and `@version` by the two tokens before
  them (`VERSION "1.2"@prefix` is a directive; `"x" # c` then `@prefix` a
  tag). The window now starts at a `.` before the edit, after which a word
  is read as the whole text reads it. Reduced inputs in
  `the_window_holds_what_a_directive_word_reads_by`. No product change.
- The request sweep (`every_request_is_answered_on_mutated_documents_*`)
  and the companion edits of the oracle found nothing in a run of
  `CHAOS_ITERS=200000` with the new seed 777017 (20,000 sessions of every
  request; 200,000 edit sessions).

## Follow-ups

- `Catalog::scan` walks the roots on every pass and on every save, also
  when every import is local; a lazy scan in `resolve` would avoid the
  walk (plan P6; the plan's "cache by mtime" would not).
- `Imports::sync` rebuilds its request on every keystroke; a counter in
  `knowledge` that moves only when an ontology header or import changes
  would gate it (plan P6; low value, and `knowledge/update.rs` is PR 03's
  and PR 04's area).
- The plan's "validate fetched contexts with `json::valid`" is not done:
  it is slower than the streaming check there is today.
- `workspace/contexts.rs` ~:121 compares `file:` with the scheme's
  written case (the class of `b2-T7-8`, outside its row).
- A request already on the wire is not cut when the imports go away
  (ticket 06 stops the queue).
- The import worker on PR 04's `worker::Latest`.
- Replacing the formatter's own Turtle grammar
  (`features::format::Cst`): decision D8(b), deferred; ticket 09's class
  test keeps the two grammars from drifting on RDF 1.2 forms.
- One registry that builds `CODES` from the constants the features
  define; a test that every emitted code is in `CODES`.
- The server's `dirty` and `spelling` fields in a state group of their
  own.
- OWL Functional keeps dot segments and OWL/XML removes them (ticket 15
  warns in OWL/XML only).
- A window that crosses a `{` in the TriG splice, in place of the full
  parse ticket 08 falls back to.

## Coverage

29 distinct bugs (0 critical, 0 high, 21 medium, 8 low) and 1 merged
duplicate row (`A1/A5/A5-5` beside `A1/S9/S9-4`), each in exactly one
ticket. They are the 17 bugs of old PR 25 (0 critical, 0 high, 15
medium, 2 low) and the 12 singletons of old PR 27 (6 medium, 6 low).
Tickets 17 to 20 close no row. Checked by a script over `all-bugs.tsv`
(`python3 -I SP/waveD/coverage.py <tree> 12`; SP is the planning
scratchpad, and the script goes with the PR description): it reads the
Findings column above, compares it with the F11 ids and the singleton
table of ROOT-CAUSE-PLAN.md, asserts the severity split from the TSV,
that no id is in two tickets or in another PR's README, that the
duplicate sits beside its primary, that each id is named in its ticket
file, and that each ticket with findings has a "Red first" line that says
it fails on the base.

The whole plan (all 12 PRs, each open bug in exactly one ticket) is checked by
`python3 -I docs/audits/2026-12-15/coverage.py`; its last output, the PR waves
and the files shared between PRs are in [the map](../audit-fix/README.md).
