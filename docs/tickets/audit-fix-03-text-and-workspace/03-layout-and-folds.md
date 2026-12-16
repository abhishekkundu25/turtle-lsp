# 03: The formatter and the folds use the same line breaks

**What to build:** five findings in the layout and folding code, all on
"which line is this token on". After 02, they read line breaks from
`syntax::lines`.

- `A1/A1/A1-10`: the Turtle token adapter breaks lines at `\n` only
  (`RdfToken::LINE_BREAKS`, `src/layout/doc.rs` ~:49; the SPARQL adapter at
  ~:73 has both) and `has_blank` (~:129-131) counts `\n` only. In CR-only
  text an own-line comment becomes a trailing comment of the statement
  before. Both adapters use one break set, and a CRLF is one break.
- `A1/S1/S1-3` (dup `B1/S2/S2b-7`): `Printer::space` (`src/layout/printer.rs`
  ~:180-187) writes a space, then `leading` (~:190-200) ends the line, and
  `line` (~:156-167) keeps the space. `line` drops the blanks the printer
  wrote after the last token (never bytes inside a token).
- `A1/S2/S2-4`: the SPARQL comment-run fold (`src/sparql/features/outline.rs`
  ~:158-173) takes every `Comment` token. It takes only a comment that is
  the first token of its line, as the Turtle fold does.
- `B2/T4/b2-T4-4`: `on_own_line` (`src/features/symbols.rs` ~:330-334)
  searches back for `\n`; in CR-only text it reaches the file start for each
  comment (no fold, and quadratic time). It uses `lines::line_start`.
- `B2/T4/b2-T4-7`: the nested fold (`src/features/symbols.rs` ~:355-394)
  compares a closer's line with the previous token's start line
  (`prev_line = here`, ~:386). It keeps the previous token's end line, as
  `outline.rs` (~:150) does.

**Blocked by:** 02 (`syntax::lines`). **Status:** done. **Size:** S (under
60 changed source lines).

Files: `src/layout/doc.rs` (~:49, ~:129-131), `src/layout/printer.rs` (~:156-167, ~:180-200), `src/features/symbols.rs` (~:330-334, ~:355-394), `src/sparql/features/outline.rs` (~:158-173), `tests/format.rs`, `tests/line_ends.rs`.

- [ ] Red first, `A1/A1/A1-10`: `tests/format.rs`, `an_own_line_comment_stays_above_its_statement_in_cr_only_text`, beside `comments_keep_their_place` (~:299). Fails on `main` before the fix (`<urn:x> <urn:p> 1 . # next`).
- [ ] Red first, `A1/S1/S1-3`: `tests/format.rs`, `an_own_line_comment_before_a_term_leaves_no_blank_at_the_line_end` (a comment between predicate and object, before `~`, inside `<< >>`). Fails on `main` before the fix (`ex:s ex:p ` with one blank).
- [ ] Red first, `A1/S2/S2-4`: `src/sparql/features/outline.rs` tests, `trailing_comments_on_two_lines_do_not_fold`, beside `folds` (~:230). Fails on `main` before the fix (a `comment` fold over lines 1 to 2).
- [ ] Red first, `B2/T4/b2-T4-4` and `B2/T4/b2-T4-7`: `src/features/symbols.rs` tests, `cr_only_comment_lines_fold` and `a_closer_on_the_last_line_of_a_string_folds_to_that_line`, beside `trailing_comments_do_not_fold` (~:455). Both fail on `main` before the fix.
- [ ] `timing_folding_cr_only_comments_is_linear` in `src/features/symbols.rs`: 16,000 and 32,000 CR-only comment lines, at most 2.2 times the time. Fails on `main` before the fix (about 4 times).
- [ ] Class test: `tests/line_ends.rs` gains `format_folds_and_outline_do_not_depend_on_the_line_end`: for every fixture of the nine syntaxes, the LF, CRLF and CR-only copies give the same formatted text (apart from the line end), the same folding ranges and the same document symbols, through `turtle_lsp::server::Embedded`.
- [ ] Class test: `tests/format.rs`, `every_fixture_formats_to_a_fixed_point_with_the_same_graph_and_comments` (~:226) and `comments_between_every_token_survive` (~:351) also assert that no output line ends in a blank.
- [ ] fmt, clippy, lib unit tests, `timeout 120 cargo test --release --locked --test format`, `--test line_ends`, `timeout 120 node --test --test-timeout=30000 test/format.test.mjs test/sparql-format.test.mjs`.
