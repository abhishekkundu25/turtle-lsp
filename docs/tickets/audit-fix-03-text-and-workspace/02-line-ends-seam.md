# 02: One line-break rule for the readers (`syntax::lines`)

**What to build:** a line ends at `\n`, `\r\n` or a lone `\r` in the lexers
and in `LineStarts`, but ten other places test `\n` alone. Put the rule in
one module, `src/syntax/lines.rs` (`pub(crate) mod lines;` in
`src/syntax/mod.rs`; `syntax` names only `syntax`, so every module can use
it): `is_break`, `has_break`, `line_start(text, at)`, `line_end(text, at)`,
`count` (a CRLF is one break), `eol(text)` and `starts_line`. These exist
today as private copies; move them, do not add beside them:
`analysis::starts_line` (`src/analysis.rs` ~:782; the function is deleted
there and one `use` line is added, so its two call sites, ~:944 and ~:978,
which are inside ticket 04's hunk, do not change), the end-of-line and
line-count code of `src/syntax/names.rs` (~:328-342), `line_start` and
`line_end` of `src/features/refactor.rs` (~:617-624). Then route the
`\n`-only readers through it:

- `A1/S1/S1-2` (dup `A1/A1/A1-02`): `statement_restriction`'s `newline`
  (`src/syntax/parser.rs` ~:565-568). A CR-only N-Triples or N-Quads file
  reports "one triple per line" on every line after the first.
- `B2/T4/b2-T4-8`: `without_comments` (`src/syntax/sniff.rs` ~:207-215)
  ends a comment at `\n` only, so `# c\rOntology(…)` in an `.owl` document is
  sniffed as Turtle.
- `A1/A1/A1-09`: `syntax_error` (`src/query/mod.rs` ~:472-481) counts `\n`
  only; `query` reports line 1, column 27 where `check` reports 3:1.
- The same fault with no audit ID, found in grounding: the removed-line span
  of a quick fix (`src/features/quickfix.rs` ~:206-207) and the error line of
  a fetched N-Triples import (`src/imports/ntriples.rs` ~:138-140).

**Blocked by:** none. **Status:** done. **Size:** M (the module is about 60
lines, mostly moved; each call site changes 1 to 5 lines).

Files: `src/syntax/lines.rs` (new), `src/syntax/mod.rs` (one `mod` line), `src/syntax/parser.rs` (~:565-568), `src/syntax/sniff.rs` (~:207-215), `src/syntax/names.rs` (~:328-342), `src/query/mod.rs` (~:472-481), `src/analysis.rs` (`starts_line` ~:782 deleted, one `use` line; no other line), `src/features/refactor.rs` (~:617-624), `src/features/quickfix.rs` (~:206-207), `src/imports/ntriples.rs` (~:138-140), `src/syntax/parser/tests.rs`, `src/query/tests.rs`, `tests/line_ends.rs` (new).

- [ ] Red first, `A1/S1/S1-2`: `src/syntax/parser/tests.rs`, `cr_only_n_triples_is_one_triple_per_line`, beside `cr_only_file_keeps_its_triples_after_a_comment` (~:640): three triples with lone-CR line ends parse with no error, in N-Triples and N-Quads. Fails on `main` before the fix.
- [ ] Red first, `B2/T4/b2-T4-8`: `src/syntax/sniff.rs` tests, `a_comment_that_ends_at_a_lone_cr_is_skipped`, beside `each_format_is_told_apart_past_a_bom_comments_and_a_doctype` (~:447): `Syntax::of(Some("xml"), "a.owl", "# c\rOntology(Declaration(Class(<urn:C>)))")` is OWL Functional. Fails on `main` before the fix.
- [ ] Red first, `A1/A1/A1-09`: `src/query/tests.rs`, `a_syntax_error_in_a_cr_only_query_has_its_line`, beside `syntax_error_has_its_position` (~:256): `BAD` at the start of line 3 of a CR-only query is 3:1. Fails on `main` before the fix.
- [ ] Class test: `tests/line_ends.rs` (new, through `turtle_lsp::batch` as `tests/diagnostics_agree.rs` uses it), `diagnostics_do_not_depend_on_the_line_end`: for every fixture of `test/fixtures` in the Turtle family, N-Triples, N-Quads, SPARQL and OWL Functional syntax, the LF, CRLF and CR-only copies give the same list of (code, line, column). It fails on `main` before the fix for the N-Triples fixtures.
- [ ] No `\n`-only line test is left in the files this ticket names: `grep -n "'\\\\n'" ` over them shows only uses that are not line tests (string escapes, the printer's output).
- [ ] fmt, clippy, lib unit tests, `timeout 120 cargo test --release --locked --test line_ends`, the `boundaries` test in `src/lib.rs`.
