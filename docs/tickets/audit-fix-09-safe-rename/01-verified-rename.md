# 01: A rename is returned only when the workspace reads back as the renamed graph

**What to build:** spec decision 1, the seam both tracks build on.
Findings: `B2/T1/b2-T1-8`, `B2/T1/b2-T1-9`, `B2/T1/b2-T1-2`,
`B1/S3/S3-N1` (the four renames the audit says must be validated or
refused). The ticket lands in two parts, each green alone.

**Part a, the oracle harness (tests only; owner: track X).**
`tests/support/rename.rs` (included with `#[path]`, as
`tests/support/oracle.rs` is): a workspace in a temp folder opened in
`server::Embedded` (`start`, `handle`, `tick`, as
`tests/server_lifecycle.rs` drives it); `prepareRename` and `rename` sent
as LSP messages; the answer applied to the texts; a fresh server on the
result; the triples of every document, read with the public
`analysis::Analysis`, compared with the N-Triples lines the case gives.
`tests/rename_oracle.rs` starts with one passing Turtle case;
`tests/rename_oracle_jsonld.rs` with the four red cases below. Tickets 03,
04, 05 and 10 need only this part.

**Part b, the check (owner: track J).** The check exists today, twice,
for one document: the RDF/XML planner (`src/rdfxml/rename.rs` ~:330-372)
and the OWL planner (`src/features/navigation/owl.rs` ~:91-131) each
apply their edits, parse the result, refuse on a new error, and compare
the triples with `rdfxml::rename::renamed(t, old, new)` (~:445) on both
sides. Turtle and JSON-LD renames have no such check, and no check looks
at a document that is not edited.

- The comparison becomes one `pub(crate)` function beside `renamed` in
  `src/rdfxml/rename.rs` (the module both planners already share):
  before-parse, after-parse and after-text in, the effect in
  (`Maps(old, new)`, or `Same`, which is `renamed` with `old == new`),
  `Result<(), Refusal>` out, with the line of the first triple that
  differs. Both planners call it; their two copies are deleted.
- `features::navigation` gets the feature half, `verified`: given the
  planned edits, the stored analysis of each document to check, and for
  each its text after the edits, its outside prefixes after the edits and
  a context loader, it analyses the new text
  (`Analysis::with_loader`, `src/analysis.rs` ~:210) and calls the
  comparison. A SPARQL document is compared by its resolved term
  references and variable occurrences (`sparql::features::rename` has the
  token check `kept`, ~:97).
- `ide::Session::rename` (`src/ide/navigation.rs` ~:147-168), which only
  routes, collects the inputs and calls `verified` before `annotated`:
  the documents of the edit; for an edited `prefixes.ttl`, the documents
  it serves (`prefix_file_for`, ~:314) that use the old or the new prefix
  name (`prefixes::uses_of`, no parse), with the prefix map built from
  the edited text as `workspace::prefixes::prefix_file_map`
  (`src/workspace/prefixes.rs` ~:85-101) builds it; for an edited context
  file, the documents the workspace records as its users
  (`src/workspace/contexts.rs`, `record_uses` ~:178), with a loader that
  serves the edited text for that URL and passes every other URL to the
  workspace's loader (`Workspace::contexts`, ~:158, made `pub(crate)`).
- The planners state the effect: `rdf_rename` (~:250-300) has `old` and
  the new IRI for a term rename; a prefix rename, a JSON-LD term rename
  and a variable rename are `Same`.
- A difference or a new syntax error returns `Err` with the file, the
  line and the reason, in the wording the two planners use today; no edit
  is returned. The four findings are refusals from this check; S3-N1's
  better outcome (rename both identical copies) is ticket 12's.

**Blocked by:** none in this PR. Builds on the cross-file barrier of PR 03
(its ticket 09: the new `Server::settle_cross_file`, called beside
`ensure_indexed` at the top of the rename and prepare-rename arms of
`Server::request`, waits for prefix reparses and calls
`Workspace::settle_contexts`), so the stored parses are current when the
check reads them. **Status:** done. **Size:** part a tests only (about
200 lines); part b M (about 180 source lines, of which about 60 move from
the two planners).

Files: **`src/ide/navigation.rs`** (~:147-168 and a new private function after `annotated` ~:183-249), **`src/features/navigation.rs`** (one new function `verified`, placed after `rename` ~:706; track X edits other functions), **`src/rdfxml/rename.rs`** (~:330-372 and one function beside `renamed` ~:445; ticket 02 edits ~:100-107, ~:187-228 and the head of `plan`), `src/features/navigation/owl.rs` (~:91-131), `src/workspace/contexts.rs` (~:158, one visibility), `tests/support/rename.rs` (new), **`tests/rename_oracle.rs`** (new), **`tests/rename_oracle_jsonld.rs`** (new), **`test/jsonld.test.mjs`**.

- [ ] Part a: `tests/rename_oracle.rs` has one Turtle case that passes on the base (a term rename across two files); the harness fails the case when the expected lines are changed by hand (shown once, in the PR description).
- [ ] Red first (part b): `tests/rename_oracle_jsonld.rs` cases from `SP/audit3/batch2/T1.md`: `an_iri_rename_that_captures_another_objects_key_is_refused` (b2-T1-8), `an_iri_rename_that_makes_a_term_a_prefix_is_refused` (b2-T1-9), `a_type_term_rename_that_reorders_scoped_contexts_is_refused` (b2-T1-2), and from `SP/audit3/batch1/S3.md` `a_protected_term_rename_never_breaks_the_document` (S3-N1). Each fails on the base: an edit comes back and the graph after it differs.
- [ ] Each refusal returns no edit and an error message with a file and a line.
- [ ] The RDF/XML and OWL planners refuse exactly what they refused: `a_rename_that_changes_the_graph_is_refused` (`navigation/owl.rs` ~:550), `a_parse_that_is_not_the_texts_is_refused` (`rdfxml/rename.rs` ~:1775) and `renames_keep_the_graph` (`tests/chaos.rs`) pass unchanged; `grep -c "renamed(t, old, old)" src` is 1.
- [ ] A rename that is right passes untouched: the existing rename tests of `test/resolve-rename.test.mjs`, `test/prefix-rename.test.mjs`, `test/sparql-rename.test.mjs`, `test/jsonld.test.mjs`, `test/owl-editor.test.mjs` pass unchanged. A test that today pins an edit the check refuses is a finding: it is listed in the README's Departures with the graph difference.
- [ ] `test/jsonld.test.mjs`: the b2-T1-8 case over `textDocument/rename` (the response is an error, the files are as before).
- [ ] `src/ide/navigation.rs` test `timing_a_term_rename_checks_only_the_files_it_edits` (N edited files beside M unrelated ones; doubling N gives `t <= 2.2x`, doubling M stays within 1.2x).
- [ ] The `boundaries` test of `src/lib.rs` passes: `rdfxml` names only `syntax`, and nothing names `crate::oracle`.
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone, the two oracle files, the five Node files, `cargo test --test chaos`, `test/latency.test.mjs`.
