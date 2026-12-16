# 03: Every reader of a disk file drops the byte order mark

**What to build:** spec part 1 (A1/S2/S2-7, A1/S9/S9-2, A1/S5/S5-5). The
index (`workspace::disk::read_text`, `src/workspace/disk.rs` ~:33) and the
CLI (`cli::files::decode` ~:514, `src/cli/query.rs` ~:39, both since #227)
drop one leading U+FEFF. Three readers do not:

- S2-7: `turtle.runQuery` on a query file that is not open reads it with
  `std::fs::read_to_string` (`src/extensions/run_query.rs` ~:342). Map the
  result through `crate::workspace::without_bom`, as `src/cli/query.rs`
  ~:39-40 does. One line.
- S9-2: `read_settings_file` gives the bytes to `serde_json` with the mark
  (`src/settings.rs` ~:48-50). Strip it with `str::strip_prefix` before
  `from_str`. One line; `settings` names no other module for it.
- S5-5: `ofn::expected::word` (`src/ofn/expected.rs` ~:79-91) counts the
  mark as part of the first word. The word starts after a leading mark
  (`start.max(3)` when the text starts with it), as the lexer does
  (`src/ofn/lexer.rs` ~:90).

No new helper: `without_bom` and `strip_prefix` exist. The plan's
`syntax::strip_bom` is not needed for these three.

**Blocked by:** none. **Status:** todo. **Size:** S (under 10 source lines).

Files: `src/extensions/run_query.rs` (~:342 only), `src/settings.rs`, `src/ofn/expected.rs`, `test/bom.test.mjs` (new), `test/settings-file.test.mjs`.

- [ ] Red, S2-7: `test/bom.test.mjs`, "Run query on a closed query file
  that starts with a byte order mark answers its rows", started through
  `test/lsp-client.mjs`:
  `turtle.runQuery` on a closed `bom.rq` answers the rows that the same
  file without the mark answers (prior art: `test/query-lsp.test.mjs`
  ~:304, the client with `turtle/queryResults`). Fails on `main` with
  `syntax error at 1:1`.
- [ ] Red, S9-2: `test/settings-file.test.mjs`, "a turtle-lsp.json that
  starts with a byte order mark is read", beside `a setting in
  turtle-lsp.json changes diagnostics` (~:52): the same file with a mark
  gives the same diagnostics and no warning; and `check --root .` in
  `test/bom.test.mjs` prints no `using the default settings`. Fails on `main` before the fix
  (the settings are not applied).
- [ ] Red, S5-5: `src/ofn/expected.rs` test
  `a_byte_order_mark_is_before_the_first_keyword` (or the same name in
  `features::completion::ofn`, if the edit range is made there): `\u{feff}Ont|` offers `Ontology`, and the edit range starts after
  the mark; an empty document that holds only the mark offers the first
  keywords. Fails on `main` before the fix.
- [ ] Class test, `test/bom.test.mjs`, one table: for each way a file
  reaches the server or the CLI from disk (closed Turtle in the index,
  closed query for `runQuery`, `turtle-lsp.json` for the server and for
  `check`, a `file:` import, a JSON-LD context file, an `.ofn` file opened
  with the mark in its text), the answer with the mark equals the answer
  without it. A new reader gets a row.
- [ ] fmt, clippy, lib unit tests, `test/bom.test.mjs`, `test/settings-file.test.mjs`, `test/query-lsp.test.mjs`.
