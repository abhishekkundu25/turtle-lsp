# 12: The file-kind table, as a fixture every client can read

**What to build:** `kinds::ROWS` (`src/workspace/kinds.rs` ~:71-90) is the
one table in Rust, and tests already hold `Syntax::from_extension` to it.
Six other lists are written by hand and cannot read it: the watcher glob,
the VS Code manifest and `RDF_GLOB`, the JetBrains `plugin.xml`, the Neovim
plugin, and two lists in the browser. This ticket adds the lever for the
client tickets (15, 17, 18) and fixes the one list that lives in Rust.

- `data/file-kinds.json` (new): one object per row: `pattern`, `match`
  (`extension` or `name`), `kind`, `case` (`any` or `exact`) and the LSP
  `languageId` a client sends for it. It is test data: no product code reads
  it at run time. A test in `kinds.rs` holds `ROWS` equal to it, row for row.
- `B1/S9/B1-S9-8`: `server::WATCHED_FILES` (`src/server.rs` ~:102) is a
  lower-case glob, but the RDF, ontology and JSON rows are `Case::Any`:
  `Data.TTL` is indexed and never watched. Delete the constant; a new
  `kinds::watched_glob()` builds the glob from `ROWS`, with a character
  class per letter for the `Case::Any` rows (`*.[tT][tT][lL]`, which the LSP
  glob grammar allows). `register_watchers` (~:1588) calls it. The test
  `watched_files_is_the_glob_of_the_table` (~:234), which compares two
  hand-written strings, goes with the constant.

**Open choice 03-B (not one of D1 to D8):** the SPARQL rows are
`Case::Exact` (`q.RQ` is not a query for the CLI or the scan), which the
table kept from the predicates before it. VS Code gives `q.RQ` the `sparql`
language, and the browser Editor does too (ticket 18). Recommended: make the
three SPARQL rows `Case::Any`, so "every extension is read in any letter
case" is the whole rule and only the catalog's name is exact. Three tests in `kinds.rs` pin the exact case today and change with the
rows: `every_row_keeps_its_kind_and_case_rule` (~:263),
`doc_kind_reads_the_table` (~:276) and
`paths_keep_the_kind_the_old_predicates_gave` (~:297, which gains `.RQ`
beside its `.owl` and `.rdf` exceptions). If the maintainer keeps
`Case::Exact`, nothing changes here and ticket 18 makes the browser follow
the table.

**Blocked by:** none. **Status:** done. **Size:** S (about 40 source lines,
with the fixture).

Files: `data/file-kinds.json` (new), `src/workspace/kinds.rs` (`watched_glob`, the module doc ~:1-11, tests ~:206-240), `src/server.rs` (~:98-102, ~:1588 only), `test/protocol.test.mjs`.

- [ ] Red first, `B1/S9/B1-S9-8`: `test/protocol.test.mjs`, "the watcher the server registers matches every file kind in any letter case the table reads", beside "didChangeConfiguration without settings asks for the turtle section" (~:80, the other test of a server request): the test takes the glob from the `client/registerCapability` request and matches `Data.TTL`, `Onto.OWL`, `ctx.JSON`, `a.ttl`, `catalog-v001.xml` (and `q.RQ` by choice 03-B) with a small matcher for `{,}`, `[]` and `*`. Fails on `main` before the fix.
- [ ] `src/workspace/kinds.rs`, `the_table_is_the_fixture`, beside `every_row_keeps_its_kind_and_case_rule` (~:263): `ROWS` and `data/file-kinds.json` agree row for row, in order.
- [ ] Class test: `src/workspace/kinds.rs`, `a_name_is_watched_exactly_when_the_table_gives_it_a_kind`: for each row, its pattern in lower, UPPER and Mixed case, plus names of no kind: the matcher over `watched_glob()` agrees with `FileKind::of(name).is_some()`.
- [ ] `the_rdf_rows_are_what_from_extension_reads` (~:242) stays green; the three tests named under choice 03-B are changed only for the SPARQL rows.
- [ ] fmt, clippy, lib unit tests, `timeout 120 node --test --test-timeout=30000 test/protocol.test.mjs`.
