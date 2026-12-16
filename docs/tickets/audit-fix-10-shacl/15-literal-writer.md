# 15: One writer for a literal in Turtle form

**What to build:** spec decision 15, a seam. Findings: `A1/S7/S7-10`,
`B1/S7/B1-S7-4`. A SHACL result message writes its literals with
`term_name` (`src/features/shacl_validate.rs` ~:1052-1079): any well
formed `xsd:decimal`, `double` or `boolean` as a bare token (`"1"^^xsd:decimal`
as `1`, which Turtle reads as an integer), and strings with Rust's `{:?}`
(Thai text as `"กำล\u{e31}ง"`). The correct rule exists two times already:
`query::render::literal` (`src/query/render.rs` ~:49-84) and
`completion::ranking::turtle_literal`
(`src/features/completion/ranking.rs` ~:787-823). `features` does not name
`query`, so one writer `syntax::strings::literal(value, datatype, lang,
dir, name_datatype)` goes beside `quoted` (`src/syntax/strings.rs` ~:128):
bare only for a lexical form Turtle reads back with the same datatype,
else quoted through `quoted` and `turtle_lang`. The three callers use it;
the two copies, their `is_integer` and `is_decimal`, and `term_name`'s own
rule are deleted.

**Blocked by:** none. Builds on PR 07 (ticket 10 edits ~:425-450 of
`render.rs`, ticket 09 other hunks of `ranking.rs`). **Status:** todo.
**Size:** S (about 60 changed lines, fewer lines after than before).

Files: `src/syntax/strings.rs`, **`src/features/shacl_validate.rs`** (`term_name` ~:1052-1079), `src/query/render.rs` (~:49-84), **`src/features/completion/ranking.rs`** (~:787-823), `test/shacl-validate.test.mjs`.

- [ ] Red first: `result_messages_write_literals_as_turtle_reads_them` in `src/features/shacl_validate.rs` tests beside `severity_paths_and_skips`: `ex:x ex:d "1"^^xsd:decimal` against `sh:datatype xsd:integer` gives `"1"^^xsd:decimal (ex:d of ex:x) is not a valid xsd:integer literal` (base: `1 (ex:d of ex:x) …`); `ex:a ex:r "กำลัง"` against `sh:maxLength 2` gives the text as written (base: `"กำล\u{e31}ง"`). Both fail on the base.
- [ ] Class test (round trip) in `src/syntax/strings.rs` tests: for a table of literals (odd lexical forms of the four numeric and boolean datatypes, `+.5`, Thai, Devanagari, U+0301, control characters, `"`, `\`, a language with a direction), `syntax::parse` of the written form gives the same value, datatype and language.
- [ ] The tests of `query::render` and of `turtle_literal` pass on the one writer; `grep -n "fn is_integer\|fn is_decimal\|fn turtle_literal" src` finds nothing; any input on which the two old copies disagreed (`+.5`) is listed in Departures with the reading taken.
- [ ] fmt, clippy, lib unit tests, `test/shacl-validate.test.mjs`, `test/query-cli.test.mjs`, `test/completion-ranking.test.mjs`.
