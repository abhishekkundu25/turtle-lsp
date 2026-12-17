# Audit fix 08: fixes that are safe to apply

Status: done. Tickets, validation and the points left to the maintainer:
[../tickets/audit-fix-08-safe-fixes/](../tickets/audit-fix-08-safe-fixes/README.md).
PR 08 of 12 for the audit of 15 December 2026 (issue #228):
[ROOT-CAUSE-PLAN.md](../audits/2026-12-15/ROOT-CAUSE-PLAN.md) foundation F6,
part F6a (old PR 16); rows in
[all-bugs.tsv](../audits/2026-12-15/all-bugs.tsv). Built in PR wave C beside
06 (`completion`), 07 (`prefixes-and-index`) and 09 (`safe-rename`), on top
of waves A and B. The sites were checked in the planning tree (`main`
8d0766c5, with #216, #219, #220, #221 and #227 merged). 32 source files
differ from the audit's baseline `60018c14`; of this PR's files those are
`src/sparql/features/actions.rs`, `src/features/refactor.rs` and
`src/cli/check.rs`, and the findings in them (A1-13, b2-T3-10, b2-T3-6,
b2-T3-7, S10b-2) were read again: all are open, and their lines here are
the tree's. The other files are byte for byte the baseline's, so the
audit's sites hold; the functions named were located in the tree.

## Problem Statement

A user who runs `check --fix`, or accepts a quick fix in the editor, trusts
that the fix removes the problem it names and changes nothing else. The
audit found 15 ways that trust is broken (5 high, 10 medium). They come from
three faults.

1. **The batch fixer applies edits one clash at a time and never checks that
   a round did anything.** `check --fix` writes the same prefix into a
   JSON-LD `@context` 20 times in one run, and 20 more on the next, when a
   remote context did not load (S10b-1). It applies the fixes of codes that
   `--ignore`, `--select` and `--min-severity` leave out of the report
   (S10b-2). Two inserts at one offset count as a clash, so a file with more
   than 20 undeclared prefixes keeps fixable problems after the run, with no
   message (S10-2). Each accepted edit is compared with every other and each
   splice moves the rest of the file, so many independent fixes take
   quadratic time (b2-T3-12). A plain `check --fix`, documented as changing
   no meaning, rebinds compact IRIs in valid JSON-LD (S10b-8).
2. **A quick fix is checked against bytes, not against the finding it was
   made for.** A stale `label-whitespace` fix rewrites a literal that is no
   longer a label (A4-13). A stale SPARQL spelling fix changes a term of
   another namespace (A1-13). A JSON-LD spelling fix writes a key that the
   object already has, which hides a value (b2-T3-1); or writes a word that
   another context term takes over (b2-T3-2); or repeats the start of the
   term when the prefix already holds it (b2-T3-3). Removing the last
   unused prefix of a Turtle text in a `.rdf` or `.owl` file makes the
   server read the file as RDF/XML (b2-T3-6). Extract prefix, resolved
   after its last IRI went away, inserts an unused declaration (b2-T3-7).
3. **Fix producers repeat whole-document work per diagnostic.** SPARQL fixes
   rebuild the set of current findings and the file-wide "Add all missing
   prefixes" for each diagnostic (b2-T3-10). The import quick fix searches
   the triples from the start for each diagnostic (b2-T7-14). A JSON-LD
   rename scans all earlier edits for each new edit (A2-15).

## Solution

1. **One fix round is one transaction.** The batch fixer collects the
   round's edits in an `EditTransaction`: per file, edits kept in offset
   order; a fix goes in whole or not at all; two inserts at one offset both
   go in, in diagnostic order; a replacement that overlaps or touches
   another is refused for this round. The transaction then builds each
   changed text once. A fix whose diagnostic is still there after its round
   is not applied again, and the run says on stderr when it stops with
   fixable problems left. `check --fix` gives the fixer the same code and
   severity filter that the report uses.
2. **A fix needs its live finding.** The fixers already drop a prefix fix
   when the declaration is not flagged now (`Fixer::flagged`, the SPARQL
   `flagged_now`). The same rule now covers every diagnostic-backed fix:
   the document as it is now must still produce a finding with that code,
   that span and that replacement. The producers follow the repository's
   write rule (audit-essentials, pattern 2): a written name must read back
   as the target IRI, in the scope or context at the use, and must not
   repeat a key of its object. No fix leaves a file that is read as another
   syntax.
3. **Per-request work is done once per request.** One fixer per SPARQL
   query, one range index of import objects per code-action request, one
   range set per file of a rename.

## User Stories

1. As a CLI user, I want `check --fix` on a JSON-LD file whose remote context did not load to leave the file as it is, so that no run adds the same prefix again and again.
2. As a CLI user, I want a second `check --fix` to change nothing, so that I can run it in a pre-commit hook.
3. As a CLI user in CI, I want `check --fix --ignore unused-prefix` to keep my unused prefixes, so that the fixer changes only what the report shows.
4. As a CLI user, I want `--select` to limit the fixes to the selected codes.
5. As a CLI user, I want `--min-severity warning` to leave hint-level findings unfixed.
6. As a CLI user, I want `--unsafe-fixes --ignore unknown-term` never to rename a term.
7. As a CLI user with a file that uses 30 undeclared well-known prefixes, I want one `check --fix` to declare all 30.
8. As a CLI user, I want a message on stderr when `check --fix` stops with fixable problems left, so that I know to run it again or report it.
9. As a CLI user with 20,000 spaced labels, I want `check --fix --unsafe-fixes` to take time in proportion to the file, so that the run ends.
10. As a JSON-LD author, I want a plain `check --fix` never to change which IRI a compact name means, so that "safe" keeps its meaning. (Decision D3b.)
11. As a browser Toolbox user, I want "Fix all" to follow the same rounds, so that the browser and the CLI give the same text.
12. As an editor user, I want a label-whitespace fix from an older text to do nothing when the literal is no longer a label, so that it never rewrites data.
13. As an editor user, I want an unknown-term fix from an older text to do nothing when the term now resolves to another namespace.
14. As a SPARQL user, I want the same for a spelling fix in a query after I changed its `PREFIX` line.
15. As a JSON-LD author, I want a spelling fix on a key never to write a key the object already has, so that no value is hidden.
16. As a JSON-LD author, I want two spelling fixes in one object that would write the same key both withheld, so that "fix all" cannot merge two members.
17. As a JSON-LD author, I want a spelling fix to write a name that expands to the suggested IRI in the context at the use, or the full IRI when no short name does.
18. As a user whose prefix namespace holds the start of the term (`ex: <http://schema.org/Per>`), I want the fix to write `ex:son`, not `ex:Person`.
19. As a user, I want a fix that would write the text that is already there not offered and not counted.
20. As a user who keeps Turtle in a `.owl` or `.rdf` file, I want "Remove unused prefix", `check --fix` and Organise prefixes never to turn the file into one the server reads as RDF/XML.
21. As an editor user, I want Extract prefix, resolved after its last IRI went away, to return no edit, so that it adds no unused declaration.
22. As a CLI user of `--format json` on a query with 5,000 undeclared-prefix findings, I want the fixes computed in linear time.
23. As an editor user who selects a whole ontology file with 2,000 unresolved imports, I want the code-action request answered in linear time.
24. As a JSON-LD user renaming a property with 20,000 uses in one file, I want the edit computed in linear time.
25. As a user, I want two different replacements for one range refused with a message, not the first silently kept.
26. As a maintainer, I want one test that replays the diagnostics of a text on its mutations and fails when any fix is offered without a live finding, so that the next fix kind cannot bring the class back.
27. As a maintainer, I want one test that runs `fix_all` twice on every fixture and fails when the second run applies a fix.

## Implementation Decisions

### 1. The fix round (`src/batch.rs`)

- **`EditTransaction`, private to `batch`.** The root-cause plan puts it in
  a new `src/features/edits.rs`, shared with the JSON-LD rename. The code
  says otherwise: `fix_all_in` (~:447-512) is the only product code that
  splices fix edits into text, and it works in byte offsets per input file;
  `navigation::jsonld::Changes` (~:112-128) only collects LSP ranges per
  URI. Sharing a type would need a conversion in both. So the transaction
  is a private type in `src/batch.rs`, and `Changes` gets a range set
  (decision 3). No new file.
- **Rules.** `add(fix edits) -> bool` takes all edits of one fix or none.
  Per file the edits are kept sorted by start. Conflict: two edits with
  non-empty ranges that overlap or touch (today's rule, pinned by
  `fixes_whose_edits_touch_are_applied_in_separate_rounds`, ~:1573); an
  insert inside a replaced range. Not a conflict: two inserts at one offset
  (kept in the order the diagnostics gave them, which is text order, so the
  result is deterministic). An edit equal in file, range and text to one
  already taken is the same edit: N uses of one undeclared prefix give N
  equal declarations, and one is written. Lookup is a binary search, not a
  scan of every taken edit. An edit whose new text equals the old text is dropped and its
  fix is not counted.
- **Commit.** Each changed file is built once: unchanged slices and new
  texts appended in order to one `String` of the known final length.
- **Progress.** After a round, a fix is remembered by (file, code, message,
  replaced text). When the next round's diagnostics offer the same fix
  again, it is skipped. A round that takes no new fix ends the run.
  `MAX_FIX_ROUNDS` (~:42) stays as the guard for fixes that produce new
  fixes; `FixOutcome` gets `pub(crate) left: usize` (fixes still offered
  when the run stopped), and `cli::check` prints one line when it is not 0.
  `web/engine` reads only `files` and `applied`.
- **Filter.** `fix_all_on_disk` and `fix_all_in` take the predicate
  `&dyn Fn(&Diagnostic) -> bool`. `cli::check::run` builds one predicate
  from `--select`, `--ignore` and `--min-severity` and uses it for the
  fixer and for the report (today `keep` exists only at the report,
  ~:114-116 and ~:133). The public `batch::fix_all` keeps its three
  arguments and passes "keep all".
- **Safe codes (decision D3b).** `jsonld-undefined-prefix` joins the codes
  whose fixes need `--unsafe-fixes` (`as_fixes`, ~:749-754), because adding
  a prefix to a JSON-LD context changes the triples of a valid document.

### 2. A fix needs its live finding

- **RDF documents (`src/features/quickfix.rs`).** `Fixer` gets one more
  lazy cell beside `flagged` (~:243-247): the findings that carry a
  `Replace` fix now, as `(code, span, replacement)`, computed once per
  fixer by the producers that made them (`diagnostics::vocabulary_terms`,
  `lint`, `curation::whitespace`). The `unknown-term`, lint and
  `label-whitespace` arms (~:505-533) ask it in place of `Fixer::written`
  (~:276-279), which is deleted: a live finding implies the text check.
- **SPARQL documents (`src/sparql/features/actions.rs`).** The quick-fix
  half of `code_actions` (~:29-160) becomes a `Fixer` like the RDF one:
  made once per query, `for_diagnostic(d)`, `add_all_missing()`. Its live
  set holds the query's own checks (today's `flagged_now`) and the
  knowledge-based findings with their replacements. `code_actions` is one
  caller; `batch::Input::fixes` (~:694-731) makes one fixer per query and
  no longer builds, then drops, the file-wide action per diagnostic.
- **Producers write names that read back (`src/features/diagnostics.rs`).**
  In `vocabulary_terms` (~:116-131) the replacement for a prefixed use is
  the prefix and the target IRI minus the namespace the prefix is bound to
  at the use (not the vocabulary's local name). For a JSON-LD use
  (`jsonld_term_uses`, ~:806-836; `bare_replacement`, ~:181-187) the
  proposed spelling is expanded in the context at the use; when it does
  not give the target IRI the full IRI is written. A replacement in a key
  is compared with the decoded sibling keys of its object and with the
  other replacements proposed in that object: on a collision no fix is
  attached to either. Sibling keys come from `jsonld::json::path_to`
  (PR 01).
- **Kind stays.** `refactor::keeps_kind(a, enc, edits)`. `Syntax::of`
  decides a document's syntax from the language id, then the extension,
  then, for a name `Syntax::by_content` accepts, the content. The content
  decided exactly when `by_content(uri)` holds and
  `of_content(text) == a.parsed.syntax`; only then the text after the
  edits is sniffed again, and the answer is `false` when it differs. In
  every other case the answer is `true` without applying anything.
  Callers: `Fixer::quick` (quickfix.rs ~:395), `refactor::organise`
  (~:431) and `refactor::resolve` (~:138). The sniffer's rule (a relative
  IRI that is an XML name starts XML, `src/syntax/sniff.rs` ~:104-141) is
  a documented choice and stays.
- **Extract with nothing to extract.** `extract_edits` (~:311-325) returns
  no edits when no IRI is eligible; `resolve` then leaves the action
  without an edit.
- **A context that did not load.** `jsonld::lint::undefined_prefixes`
  (`src/jsonld/lint.rs` ~:128) reports nothing for a document whose
  expansion recorded `LoadingRemoteContextFailed`
  (`src/jsonld/context.rs` ~:138; the `SourceIndex` carries the fact in
  one new field): the prefix may be defined in the context that is
  missing. The fixer reads the same function
  (`Fixer::undefined_at`), so no fix is offered either.

### 3. Once per request

- **Imports (`src/imports/mod.rs`).** `fetch_actions` (~:613-640) builds
  the map from range to `owl:imports` object once, on the first matching
  diagnostic.
- **Rename (`src/features/navigation/jsonld.rs`).** `Changes` (~:112-128)
  keeps a set of ranges per URI beside its list; a second edit for a range
  with another text is an error; `push_spans` (~:133-170) resolves the URI
  once, not per edit.

## Seams under test

The maintainer confirms these when approving the plan.

1. **The CLI**: `turtle-lsp check --fix` with its flags, exit code, stderr
   and the files on disk (`test/cli.test.mjs`).
2. **`batch::fix_all`** (crate-public, also the browser engine's entry) and
   `batch::analyse` with `fixes: true`.
3. **LSP `textDocument/codeAction` and `codeAction/resolve`** through
   `test/lsp-client.mjs`; in Rust the same seam is `quickfix::code_actions`,
   `refactor::{code_actions, resolve}`, `sparql::features::code_actions`
   and `imports::fetch_actions`.
4. **LSP `textDocument/rename`** on a JSON-LD document (for `Changes`).

No test reads `EditTransaction`, the live set or a fixer's cells.

## Testing Decisions

- Each ticket starts with a test made from the audit repro that fails on
  the base commit; the implementer shows it red before the fix. A ticket
  whose test is green on the base reports "not reproduced" and changes no
  code. Repro scripts: `SP/audit3/repro/b2-T3/{fixes,edits}.mjs`,
  `SP/audit2/repro/` for the A and S reports.
- Prior tests the new ones sit beside:
  - `test/cli.test.mjs`: "check: --fix applies the safe fixes,
    --unsafe-fixes the renames too" (~:194), "check: --select, --ignore and
    --no-shacl" (~:233), "format and check --fix: CRLF files stay CRLF"
    (~:574).
  - `src/batch.rs` tests: `fix_all_applies_unsafe_fixes_only_when_asked`
    (~:1122), `fixes_whose_edits_touch_are_applied_in_separate_rounds`
    (~:1573), `timing_many_undeclared_uses_are_not_quadratic` (~:1540).
  - `src/features/quickfix.rs` tests: `a_diagnostic_of_an_older_text_gets_no_fix`
    (~:1249), `a_stale_undefined_prefix_diagnostic_gets_no_fix` (~:1409).
  - `src/sparql/features/actions.rs` tests:
    `a_diagnostic_of_an_older_query_gets_no_fix` (~:730),
    `timing_the_fixes_of_many_undeclared_uses_take_linear_time` (~:720).
  - `src/features/refactor.rs` tests:
    `an_extract_offered_before_the_syntax_changed_resolves_to_nothing`
    (~:790), `organise_refuses_unsafe_or_useless_edits` (~:976).
  - `src/imports/mod.rs` tests:
    `fetch_actions_are_offered_on_unresolved_web_imports` (~:911).
  - `src/features/navigation/jsonld.rs` tests:
    `a_context_file_prefix_is_renamed_in_each_document_s_own_context_too`
    (~:412).
  - Protocol: `test/sparql-actions.test.mjs`, `test/unknown-term.test.mjs`,
    `test/label-lints.test.mjs`, `test/refactor.test.mjs`,
    `test/jsonld.test.mjs`.
- **Class-level tests** (ticket 09), in a new `tests/fix_oracle.rs`:
  convergence (a second `fix_all` applies nothing, safe and unsafe, every
  fixture of `test/fixtures` that `fix_all` can write); stale replay (the
  diagnostics of a text replayed on each one-token mutation of it: every
  action offered names a finding the mutated text still has); every applied
  fix keeps the syntax the file is read as and adds no syntax error. The
  filter half of the oracle is a table in `test/cli.test.mjs`: for each
  fixable code, `--fix --ignore <code>` leaves that code's findings and
  their text. The chaos test gets one assertion in its own hunk
  (`fix_all_keeps_the_tokens`, `tests/chaos.rs` ~:1318-1333): a second run
  applies 0 fixes.
- Expected values are literals from the repros, not values computed the way
  the code computes them.

## Budgets (pass or fail)

- Scaling tests are named `timing_…`, run one at a time, and assert
  `t(2N) <= 2.2 * t(N)` (best of three runs each, N large enough that
  `t(N)` is at least 20 ms): `fix_all` with independent label fixes
  (b2-T3-12), SPARQL fixes per diagnostic count (b2-T3-10), `fetch_actions`
  per import count (b2-T7-14), JSON-LD rename per use count (A2-15).
- `fix_all` with K undeclared prefixes in one file analyses the workspace at
  most twice (one round of fixes, one round that finds none), not K + 1
  times: asserted through the outcome (all K declared after one call) and
  the `timing_` test, not through a counter.
- `node bench/perf.mjs --only check-cli` and `--only undeclared-prefix` do
  not move (within the run-to-run spread recorded in the close-out).
- The `editing` scenario's code-action row does not move: the live set is
  computed once per request and only when a diagnostic with a `Replace`
  fix is in the request.

## Decisions this spec depends on

- **D3(b)** (ROOT-CAUSE-PLAN.md section 6, row 3): recommended, the
  `jsonld-undefined-prefix` fix needs `--unsafe-fixes`. If the maintainer
  chooses to keep it safe, ticket 03 changes no code for S10b-8; the
  close-out changes the contract text (`src/batch.rs` ~:206-209) and the
  README `--fix` row to say that it rebinds compact IRIs in JSON-LD, and
  S10b-8 closes as documented behaviour. D3(a) and D3(c) belong to PRs 10
  and 12.
- No other open decision touches this PR.

## Out of Scope

- JSON-LD key completion, `context_edit`, the label trim that hits `@index`
  (b2-T3-4) and the per-site missing-prefix actions (b2-T3-8): PR 01.
- Rename correctness in every syntax: PR 09. This PR touches the rename
  only for the range set of `Changes` (A2-15).
- `quickfix::Fixer::flagged` still copies the unused-prefix rule
  (follow-up of audit-essentials 11): it closes no audit row.
- Moving `EditTransaction` out of `batch` for other users: none exists.
- Versioned `documentChanges` for multi-file edits (audit-essentials
  follow-up).
- The sniffer's rule for a relative IRI at the start of a `.rdf` file.

## Further Notes

- Lock files and the ticket waves are in the ticket README, with the files
  this PR shares with PRs 06, 07 and 09.
- The CHANGELOG entry, the README `--fix` row and the contract text belong
  to the close-out ticket.
- Follow-ups found while grounding: `Fixer::written`'s `was` field stays in
  the diagnostic data for clients after its Rust reader is gone (remove in
  a later PR with the Node tests that compare `data`); a shared doubling
  helper for `timing_` tests once wave C has merged.

## Principles

- **fix-root-causes:** the 20-fold prefix is fixed where the fix is offered
  (a context that did not load) and where rounds are counted (progress);
  stale fixes are fixed by asking for the live finding, not by one more
  byte check; wrong replacements are fixed in the producer.
- **test-behavior-not-implementation:** tests run the CLI, `fix_all` and
  code-action requests and compare texts, exit codes and offered actions;
  none reads the transaction or a cell.
- **subtract-before-you-add:** `Fixer::written`, the pairwise `taken` scan,
  the per-edit `replace_range`, the per-diagnostic `flagged` set and
  "Add all missing" in batch, and the per-edit `edited_uri` go away.
- **model-the-domain, foundational-thinking:** a round's edits are one
  ordered, conflict-free set (`EditTransaction`), so "two inserts at one
  offset" and "overlap" are cases of one structure, not tests spread over
  the loop; it lands first and blocks the two tickets that build on it.
- **migrate-callers-then-delete-legacy-apis:** SPARQL `code_actions` and
  `batch::Input::fixes` both move to the per-query fixer in ticket 04 and
  the closure-based code is deleted there.
- **boundary-discipline:** the CLI turns `--select`, `--ignore` and
  `--min-severity` into one predicate at `cli::check::run`; the client's
  diagnostic is checked against the live document at the code-action
  boundary.
- **make-operations-idempotent:** `check --fix` converges: a second run
  applies nothing, wherever the first one stopped.
- **type-system-discipline:** the fixers return typed live findings
  (`(code, Span, replacement)`), not strings re-read from text.
- **explain-the-number:** each scaling test states its N, its three runs
  and the 2.2 bound; the close-out records the bench spread beside the
  figures.
- **encode-lessons-in-structure:** `tests/fix_oracle.rs` makes "a fix needs
  its live finding" and "fix twice equals fix once" checks that run on
  every fixture.
- **sequence-verifiable-units:** the transaction, then progress, then the
  filter, each green alone; producers and fixers in parallel on separate
  hunks; the oracle after them.
- **laziness-protocol:** no new file and no shared edit type; one helper
  (`keeps_kind`) at three call sites instead of a check in each producer.

## Audit bugs closed (15 distinct: 0 critical, 5 high, 10 medium, 0 low; 1 merged duplicate)

High: `B1/S10/S10b-1`, `B1/S10/S10b-2`, `A1/A2/A2-15` (with duplicate
`A1/S3/S3-08`), `A1/A4/A4-13`, `B2/T3/b2-T3-1`.
Medium: `A1/S10/S10-2`, `B1/S10/S10b-8`, `B2/T3/b2-T3-12`, `B2/T3/b2-T3-2`,
`B2/T3/b2-T3-3`, `B2/T3/b2-T3-6`, `B2/T3/b2-T3-7`, `A1/A1/A1-13`,
`B2/T3/b2-T3-10`, `B2/T7/b2-T7-14`.
