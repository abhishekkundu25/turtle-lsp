# 08: `"x"@base` is a language tag; a TriG block that follows a failed directive is read whole

**What to build:** spec decision 8. Findings: `B1/S1/b1-S1-1`,
`B2/T4/b2-T4-3`. Both need the incremental reader
(`src/syntax/splice.rs`) to agree with a full parse.

- b1-S1-1: the lexer reads `@prefix`, `@base` and `@version` as
  directives wherever they stand (`Lexer::at`, `src/syntax/lexer.rs`
  ~:317-332). A literal with the language tag `base`, `prefix` or
  `version` is a syntax error in Turtle, TriG, N-Triples and N-Quads, and
  its triple loses the tag. No directive can follow a string, and the
  parser accepts white space and comments between a string and its tag,
  so the rule is: after a string token (comments apart) the word is a
  language tag. `Lexer` (~:126-161) keeps that one bit. `splice::relex`
  (~:831-889) lexes a piece of the text with a fresh lexer and trusts a
  token that starts at the same offset; it seeds the lexer with the kind
  of the token before the piece and resyncs only when the kind agrees
  too.
- b2-T4-3: in TriG, `{ @base\np:x a <urn:T> . }` leaves a first
  statement that does not start right after `{` (the failed directive
  ate up to it). The splice's shortcut for "the first statement of a
  block" (`Splice::new` ~:301-318) restarts at that statement and never
  runs the directive again: after an edit of `p:x` the editor shows an
  old error and a subject a full parse does not have. When the token
  before a block's first statement is not `{`, the splice answers the
  existing `Fallback::GraphBlock` (a full parse).

**Blocked by:** none. Builds on PR 03 (ticket 02, line ends in
`syntax`). **Status:** todo. **Size:** S (about 35 lines).

Files: `src/syntax/lexer.rs` (~:126-161, ~:317-332), `src/syntax/splice.rs` (~:301-318, ~:831-889), `test/incremental.test.mjs`, `test/trig.test.mjs`.

- [ ] Red first, each fails on the base: `a_directive_word_after_a_string_is_a_language_tag` in `src/syntax/lexer.rs` tests beside `trig_braces_and_graph_keyword` (`<…s> <…p> "x"@base .` lexes to IRI, IRI, string, language tag, dot; also `"x" @prefix` and a comment between; base: a `BASE` directive token); `test/trig.test.mjs`, "a literal tagged @base, @prefix or @version is read in all four syntaxes" (no diagnostic, and the triple has its tag); `a_tag_after_a_blank_splices_as_a_tag` in `src/syntax/splice.rs` tests beside `a_literal_edit` (editing `"x" @basic` to `"x" @base` gives what a full parse gives); `a_block_whose_first_statement_follows_a_failed_directive_starts_before_it` beside `trig_braces_fall_back_and_edits_inside_a_block_splice` (for `{ @prefix p:\n`, `{ @base\n`, `{ @prefix\n`, `{ @version\n` before `p:x a <urn:T> . }`, the edit `p:x` to `<urn:x>` gives the full parse's errors and subjects).
- [ ] Red first, through the protocol: `test/incremental.test.mjs`, "an edit after a failed directive in a TriG block gives a fresh parse's diagnostics". Fails on the base (a stale "Expected a base IRI" and a subject `<urn:x>`).
- [ ] Class test: `random_edits_on_the_fixtures_equal_a_full_parse` (`src/syntax/splice.rs` ~:1682) gets fixtures with `"x"@base`, `"y" @prefix`, `"z"@version` and a TriG block with a directive inside, whole and broken; and `oracle::check` over the same in `tests/chaos.rs`.
- [ ] Budget: `node bench/perf.mjs --only big-trig` (row `big-trig-keystroke`) and `--only editing` do not move outside the spread (the new fall back fires only after a failed directive in a block).
- [ ] fmt, clippy, lib unit tests, `cargo test --test chaos`, `cargo test --test w3c_conformance`, `cargo test --test oxttl_oracle`, `test/incremental.test.mjs`, `test/trig.test.mjs`.
