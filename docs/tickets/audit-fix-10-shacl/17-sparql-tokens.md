# 17: `$PATH` and subqueries are found in the tokens, not in the text

**What to build:** spec decision 17. Findings: `A1/S7/S7-4` (with its
duplicate `A1/A4/A4-09`), `A1/S7/S7-6`.

- S7-4: `replace_path` (`src/shacl/sparql.rs` ~:355-375) searches the
  query text for `$PATH`. It misses `?PATH` (the same variable) and it
  replaces `$PATH` inside a string or a comment. `prepare` (~:91-130)
  tokenizes the original text first and splices the path over each
  variable token named `PATH`, with either sigil; it tokenizes again only
  when it spliced. The text scanner is deleted.
- S7-6: the lint `shacl-sparql-unsupported`
  (`src/features/shacl_lint/sparql.rs`, `unsupported` ~:162-212) finds the
  n-th subquery by counting the word `SELECT` in the text, while the count
  comes from the algebra, whose order is not the text's. It marks the
  wrong `SELECT`, a comment, or nothing. It reads the subquery `SELECT`
  keyword tokens that `lint` already has (~:76) and checks each one's
  projection. `selects_all`, `is_word` and the text searches of
  `find_word` and `find_assignment` (~:215-263) are deleted.

**Blocked by:** none. **Status:** todo. **Size:** M (about 120 changed
lines; four text scanners go).

Files: `src/shacl/sparql.rs` (`prepare` ~:91-130, `replace_path` ~:355-375, test `paths_and_templates` ~:1553), **`src/features/shacl_lint/sparql.rs`** (`lint` ~:76, `unsupported` and helpers ~:162-263), **`src/shacl/validate/tests.rs`**, `test/shacl-sparql-lint.test.mjs`.

- [ ] Red first: `path_variable_has_either_sigil_and_strings_keep_their_text` in `src/shacl/validate/tests.rs` beside `sparql_constraint_with_message_template`: `$this ?PATH ?value . FILTER(?value > 1)` under `sh:path ex:p` with `ex:a ex:p 1, 2 ; ex:other 3` gives the message `q 2` only (base: `q 2` and `q 3`); `$this $PATH ?value . FILTER (?value = "$PATH")` with `ex:x ex:p "$PATH"` gives 1 result (base 0). Both fail on the base.
- [ ] Red first: `test/shacl-sparql-lint.test.mjs`, "the subquery that drops $this is marked, whatever is written before it": with a first subquery `{ SELECT ?a WHERE {...} }` and `FILTER EXISTS { SELECT $this ... }`, the range starts at the first inner `SELECT` (base: the `EXISTS` one); with `SELECT *` in the `EXISTS`, one finding (base 0); with `# SELECT` in a comment before it, the subquery is marked (base: the comment). Fails on the base.
- [ ] Class test: `text_in_comments_and_strings_changes_nothing` (a table of `$PATH`, `?PATH`, `SELECT`, `MINUS`, `VALUES`, `AS ?x` placed in a comment and in a string of each fixture query): the validation results and the lint findings are those of the query without the insertion.
- [ ] A `?PATH` outside the predicate position is a `Failure` with the parser's message (the doc comment of `prepare` says so).
- [ ] fmt, clippy, lib unit tests, `test/shacl-sparql.test.mjs`, `test/shacl-sparql-lint.test.mjs`, `cargo test --test w3c_shacl`.
