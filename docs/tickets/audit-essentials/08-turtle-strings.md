# 08: One Turtle string encoder

**What to build:** spec pattern 3. New `src/syntax/strings.rs`: `Quote` (four
delimiters, `Quote::of(token)`), `value` (moved from `string_value`,
`src/syntax/parser.rs` ~:1956, caller ~:1446), `escape(s, Quote)`, `quoted(s)`,
and `StringMap` (moved from `Lit`'s `raw`/`step`/`offset`/`value_offset`,
`src/features/embedded.rs` ~:304-363, with a fast path when there are no
escapes: A2-5). `Lit` stays as a thin wrapper. A2-3: embedded-query completion
(`embedded.rs` ~:482-499) encodes the main edit, the prefix edits and the
insert-and-replace arm, and drops an item whose edited token does not decode
to the edited query. The quoting helpers in
`src/features/completion/ranking.rs` (~:785-798) and `src/query/render.rs`
(~:86-100) call `quoted` and are deleted.

**Blocked by:** none. **Status:** ready-for-agent

Files: `src/syntax/strings.rs` (new), `src/syntax/mod.rs` (one `mod` line), **`src/syntax/parser.rs`** (`string_value` and its caller only), **`src/syntax/parser/tests.rs`** (the moved tests only), `src/features/embedded.rs`, **`src/features/completion/ranking.rs`** (the quoting closure only), `src/query/render.rs`, **`src/features/completion.rs`** (new tests beside `a_prefix_line_added_to_a_short_string_escapes_its_line_breaks` only).

- [ ] `src/features/completion.rs` test: a shape with `sh:in ("red")` and a `sh:select` in each of the four delimiters, completion at the object: `value(edited token) == edited query`, and the file still parses.
- [ ] `src/syntax/strings.rs` tests: `escape` then `value` is the identity for all four quotes over strings with quotes, backslashes, CR and LF; `StringMap` round trips.
- [ ] fmt, clippy, lib unit tests, `cargo test --test chaos`.
