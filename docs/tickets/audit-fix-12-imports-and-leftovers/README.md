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
| 20 | [Placeholder: a reasoning run stops inside a round](20-in-round-cancel.md) | — (PR 04's ticket 22, if it moves; needs turbowl#22) | moved to a later PR (turbowl#22 is not released) | the release of turbowl#22; PR 04's close-out | `Cargo.toml`, `Cargo.lock`, `web/engine/Cargo.lock`, `src/reasoning/worker.rs` (tests), `test/query-lsp.test.mjs` |
| 21 | [Close-out, PR 12](21-close-out.md) | — | done | 01-19 | `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, `AGENTS.md`, the spec, this README |
| 04/19 | [One "newest job wins" worker](../audit-fix-04-protocol/19-worker-latest.md) (carried from PR 04) | — (plan items O2, O7) | not built; moved to a later PR | the merge of PR 10 | `src/worker.rs`, `src/features/shacl_validate.rs`, `src/server/shacl.rs`, `src/reasoning/worker.rs`, `src/reasoning/diagnostics.rs`, `src/server/reasoning.rs`, `src/server/workspace_diagnostics.rs` |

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

## Ticket 20 and the carried ticket 04/19

- **Ticket 20 is not in this PR.** turbowl#22 (a cancel inside a
  reasoning round) is still open and not released; the pin stays
  `turbowl` v0.2.3. The ticket moves, unchanged, to the PR after the
  release: its red test, `timing_a_run_of_one_long_round_stops_at_its_time_limit`
  in `src/reasoning/worker.rs`, the pin in `Cargo.toml`, `Cargo.lock` and
  `web/engine/Cargo.lock`, and one test in `test/query-lsp.test.mjs`. It
  closes no finding.
- **Ticket 04/19 (`worker::Latest`) is not built either.** It closes no
  finding (decision 04-D). `src/worker.rs` has no `Latest`; the three
  "newest job wins" loops and the import worker stay as they are. It
  moves to a later PR with ticket 20.

## Departures

- Ticket 02 is built on a cherry-pick of PR 08's ticket 08 (`96c4eadc`,
  the same change as `c8608033` on `main`), as PR 08 was not merged when
  ticket 02 started. The later merge of `origin/main` kept one copy of
  the code. Ticket 02 changed 113 source lines, not about 50: the set of
  fetchable imports goes through `DiagnosticInputs::import_fetchable`,
  the server and the workspace-diagnostics job, and
  `imports::diagnostics_with` has a fourth argument (`tests/chaos.rs`
  passes it).
- Ticket 03: `test/lsp-client.mjs` lets a test leave `.context.jsonld`
  and `.context.url` files in its private cache, as it does `.jsonld` and
  `.url` files.
- Ticket 04 changed 258 source lines and removed 53, not about 150: an
  `Inputs` struct carries the loader, the prefixes and the network flag
  through `load` and `load_file`, and the context loader beside a
  catalog-mapped file (choice 12-B) is not built for the browser
  (`be59637f`). A follow-up (`7b58f897`) keeps no parse whose context
  failed, so the next pass tries the context again.
- Ticket 05: a follow-up (`a23f923a`) adds a catalog with a byte order
  mark and one with Protégé's DOCTYPE line to the class test.
- Ticket 07: its timing test measures one pass, the best of 5, with 5 ms
  of slack. One pass at 20,000 ontologies takes about 1.4 ms, under the
  20 ms the ticket's rule asks a timed case to take; repeated passes on
  one thread showed an allocator effect, not growth.
- Ticket 08 changed 54 source lines, not about 35. The W3C test
  `turtle12-version-08` needs the exception after a `VERSION` string. The
  chaos run of ticket 17 found a regression of this ticket, fixed in
  `efc335dd` (see below).
- Ticket 09: oxttl 0.2 does not read `~ []`, so the grammar table's
  count against oxttl writes it as `~ _:anon`.
- Ticket 12 changed 50 source lines, not about 12: `ide::plain`, outside
  the ticket's files, reads the escapes back for a client that takes
  plain text. A follow-up (`e7e88048`) escapes only a document's label
  and comment; the built-in vocabularies' texts are Markdown.
- Ticket 14: the chaos test's JSON-LD format check pinned "an empty
  document is not formatted"; `68d50af0` changes that check.
- Ticket 18: `cli/query.rs` is not changed. It already reads through
  `workspace::without_bom` (PR 01), and `workspace::read_text` would drop
  the I/O error from the message. The sentence of
  `workspace/kinds.rs` is true since PR 03 and stays.
- Ticket 19: `jsonld::Dropped` stays public. `tests/chaos.rs` reads
  `Analysis::dropped` and each item's span, so the type has a consumer.
- Ticket 21: `ARCHITECTURE.md` names more than one thread started
  outside `src/worker.rs`. Besides `sparql::format`'s check, `query`
  runs a scoped watcher thread beside a reasoning run, and the main loop,
  the wire and the client-process watcher have threads of their own. The
  close-out names all of them. The plan's "import rows" of
  `bench/perf.mjs` do not exist; `jsonld-contexts` is the nearest row.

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

- From the re-review of the review fixes (not regressions; left as they
  are): hover text can still show web addresses, `www.` names and email
  addresses as links in a GFM viewer (the characters shown are the same);
  a catalog under an opaque `xml:base` (`urn:`) still resolves a relative
  entry against the catalog's folder; and an import whose sibling context
  was served from the cache keeps its memo when a file of that name is
  created beside it later.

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
- The doc comment of `jsonld::loader::DesktopLoader` still names the
  cached context `<sha256>.jsonld`; since ticket 03 it is
  `<sha256>.context.jsonld`.
- `bench/perf.mjs` has no row for imports: resolving a few hundred local
  and cached imports, and a JSON-LD import with remote contexts.
- Ticket 20 and the carried ticket 04/19 (above).

## Open points for the maintainer

1. Issue #228: a comment with the state of the twelve PRs (the "State"
   section of [the map](../audit-fix/README.md)).
2. Issue #97: ticket 17's request sweep closes it; close it when this PR
   is merged.
3. Ticket 20 and the carried ticket 04/19 move to a later PR (above).
4. **`check-cli` is 0.7% slower in wall-clock time** (0.3 to 0.4 ms of
   51 ms; see the benchmark), with the same instructions, cycles and
   start-up time as `main`. Accept it as noise of the binaries' layout,
   or ask for a profile of the 202-file `check`.
5. The engine is 15 KB under its 4,000,000-byte budget on macOS
   (3,984,734 bytes; this PR adds 6 KB). The Linux CI job is the gate.

## Validation (17 December 2026)

The checks ran on `da5c70d0` (this branch with `origin/main` d932beb7,
PRs 01 to 11, merged in; the close-out changes documents only), one at a
time, each test run under `timeout 120`. The test builds were release
builds without LTO, as in CI's test jobs. Load average 2 to 7 on 12
cores.

| Check | Result |
|---|---|
| `cargo fmt --check`, Clippy on all targets with warnings denied | Passed |
| `tools/check-vendor.sh` | Passed: spargebra 0.4.7 with its 7 patches, spareval 0.2.7 with its 2 |
| Library unit tests (`--skip timing_`) | 2,116 passed |
| `timing_` tests, one thread | 86 passed in 17 s; none failed, so none was run again |
| Public interface (`--doc`) | 1 passed |
| The 27 files of `tests/` but `chaos`, one at a time | 154 passed, 1 failed: `vocabulary` `three_corpus_files_get_only_the_listed_unknown_terms`, which fails on `main` d932beb7 too (below). The longest run took 14 s (`corpus_edits`) |
| `tests/chaos.rs` without `mutated_` (default iterations) | 51 passed |
| CI's chaos run, `CHAOS_ITERS=30000`, default seed, each test of `-- mutated_` alone | 28 passed: the 4 request sweeps (`every_request_is_answered_on_mutated_documents_*`) and turtle, jsonld, sparql, rdfxml, functional and owlxml, 4 shards each. The longest (rdfxml) took 22 s |
| `test/*.test.mjs` but `latency`, one file at a time, with the pending reporter (70 files, the Neovim tests and `resources` among them) | 1,095 tests: 1,091 passed, 1 pending (`invalid-literal:xml-literal`, still failing), 3 skipped (a Windows-only test, the private fixtures, and the release tag check without `RELEASE_TAG`) |
| `npm run test:latency` | 13 passed |
| `node web/build.mjs`, then the 26 runs of `web/test/` (`editor.test.mjs` in three parts) | 371 passed. Built again with the shipped profile (LTO), the engine is 3,984,734 bytes gzipped on macOS, against 3,978,551 for `main` d932beb7 (6,183 bytes more) and the budget of 4,000,000; `engine.test.mjs` 47 passed on it. The no-LTO build of the test run is 3,833,095 bytes |
| VS Code: `npm run build`, the Node test files and `npm run test:web` | 198 passed; 17 of 17 web checks passed |
| Coverage: `python3 -I docs/audits/2026-12-15/coverage.py`, and the wave D script (`coverage.py <tree> 12`) | Both passed: 29 bugs (21 medium, 8 low) and 1 duplicate, each in one ticket; all 355 open bugs of the plan in one ticket each. Each of the 30 IDs is under Unreleased in `CHANGELOG.md` once |

After the runs no server, browser or test process of this worktree was
left, and `test/resources.test.mjs` (19 passed) found no listener, server
or cache folder left by the import tests. No test reached the internet:
the fetch tests serve their documents from a local listener.

`three_corpus_files_get_only_the_listed_unknown_terms` fails as PR 07's
and PR 11's close-outs recorded it: the local copy of `brick.ttl` is newer
than the test's list (`rdf:Class`, `unit:CentiM_H20_4DEG_C`,
`unit:Kilo-FT3`). It fails the same way on `main` d932beb7, built
apart. This branch changes only a comment of `src/vocab.rs` among the
files the test reads.

### Benchmark against `main`

`origin/main` (d932beb7) and this branch were built with the shipped
profile (`cargo build --release --locked`, fat LTO), each in its own
target folder under `target/hand/`; a copy of the `main` binary was the
A/A control. `node bench/perf.mjs --only
editing,check-cli,big-trig,trig-shacl,trig-shacl-widen,jsonld-contexts,big-file,big-file-peak`
ran 15 rounds, with the order of `main`, branch and control rotated each
round. The bench has no import scenario; `jsonld-contexts` is the
nearest row. Each cell is the minimum and the median over the 15 runs of
the row's p50 (ms), or of its memory figure. Load average 1.8 to 3.5.

| Row | main min / median | branch min / median | control min / median | Verdict |
|---|---|---|---|---|
| editing: initial index merged | 22.4 / 23.2 | 22.5 / 23.2 | 22.8 / 23.0 | same |
| editing: didOpen -> diagnostics (30,005 lines) | 6.2 / 6.3 | 6.2 / 6.3 | 6.1 / 6.3 | same |
| editing: keystroke -> diagnostics | 1.5 / 1.5 | 1.5 / 1.5 | 1.5 / 1.5 | same |
| editing: completion of an object | 0.4 / 0.5 | 0.4 / 0.5 | 0.4 / 0.5 | same |
| editing: documentSymbol | 5.7 / 5.8 | 5.7 / 5.8 | 5.8 / 5.9 | same |
| editing: format (30,005 lines) | 4.4 / 4.6 | 4.5 / 4.6 | 4.5 / 4.5 | same |
| editing: run query | 16.5 / 16.6 | 16.5 / 16.6 | 16.5 / 16.7 | same |
| editing: server RSS at the end (MB) | 185 / 193 | 186 / 198 | 179 / 195 | same (below) |
| jsonld-contexts: Turtle keystroke beside 200 JSON-LD context users | 0.1 / 0.1 | 0.1 / 0.1 | 0.1 / 0.1 | same |
| big file: didOpen -> diagnostics (2.4 MB) | 19.0 / 19.1 | 18.9 / 19.1 | 18.9 / 19.0 | same |
| big file: keystroke -> diagnostics (2.4 MB) | 4.9 / 5.0 | 5.0 / 5.0 | 4.9 / 5.0 | same |
| big-file-peak: format --check, committed bytes per input byte | 54.4 / 54.4 | 54.4 / 54.4 | 54.4 / 54.4 | same |
| big-file-peak: check --no-shacl, committed bytes per input byte | 41.7 / 41.7 | 41.6 / 41.7 | 41.7 / 41.7 | same |
| big-trig: TriG didOpen -> diagnostics (2.7 MB, one block) | 18.6 / 18.9 | 18.6 / 18.6 | 18.5 / 18.8 | same |
| big-trig: TriG keystroke past statement 64 | 4.8 / 4.9 | 4.8 / 4.9 | 4.8 / 4.9 | same |
| trig-shacl: didSave -> SHACL diagnostics (200 datasets) | 5.0 / 5.1 | 5.1 / 5.1 | 5.0 / 5.1 | same |
| trig-shacl: keystroke while validating | 0.2 / 0.2 | 0.2 / 0.2 | 0.2 / 0.2 | same |
| trig-shacl-widen: didSave -> SHACL diagnostics | 4.8 / 4.8 | 4.8 / 4.9 | 4.8 / 4.8 | same (alone, below) |
| check-cli: 202 files, 180,000 triples, 1 shape | 50.8 / 51.1 | 50.8 / 51.4 | 50.6 / 51.1 | same (below) |

29 of the 31 rows the scenarios print moved no more than the control.
Two timed rows moved more, and were run again alone in 15 rotated
rounds. The resident memory at the end of `editing` is not one of them:
its median in this set is 5 MB above `main`, but with the 6 rounds of a
first run of the same rows the medians are 195 MB (`main`), 197 MB
(branch) and 193 MB (control), each over 181 to 204 MB. Resident memory
is not a checked figure; the committed memory of `big-file-peak` is the
same on all three.

The two rows run again alone:

| Row | main min / median | branch min / median | control min / median |
|---|---|---|---|
| trig-shacl-widen: didSave -> SHACL diagnostics | 4.8 / 4.9 | 4.8 / 4.9 | 4.8 / 4.9 |
| check-cli: 202 files, 180,000 triples, 1 shape | 50.7 / 51.1 | 50.8 / 51.5 | 50.7 / 51.2 |

`trig-shacl-widen` is the same. `check-cli` stays slower: its median is
0.3 to 0.4 ms (0.7%) above `main` in both sets, and in 26 of the 36
rounds of the three runs the branch is above `main` (the control in 16).
Its minimum is the same. The cause is not found:

- The same `check` over the same workspace, under `/usr/bin/time -l` in
  15 rotated rounds, retires the same instructions: median 1.750e9 on
  the branch, 1.748e9 on `main` and 1.752e9 on the control (branch
  1.0009 times `main`, control 1.0018). Its cycles (branch 1.009,
  control 1.023) and its peak memory (145 MB on all three) are the same.
- Start-up is the same: `--version` and `check` of an empty folder take
  a median of 1.36 ms and 1.64 ms on all three binaries (300 rotated
  runs each).
- This PR's changes on the path of `check` run no import pass for a
  workspace with no `owl:imports` (`imports::resolve_now` returns at
  once), and the report is still one write to stdout.

It is open point 4 below.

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
