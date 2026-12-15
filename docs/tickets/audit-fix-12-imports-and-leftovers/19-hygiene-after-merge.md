# 19: Clean-ups that wait for PRs 10 and 11: `src/lib.rs` once, and the shared files

**What to build:** spec decision 19. No audit row. The plan put the
hygiene pass after every other PR "so that `src/lib.rs` is edited once";
with PRs 10, 11 and 12 built at the same time, this is the one ticket of
the wave that starts only when PRs 10 and 11 are merged and this branch
is rebased on them. Each item was checked in the code.

- **`src/lib.rs`, once.** Narrow what no consumer names:
  `sparql::validate` (`src/sparql/mod.rs` ~:75), `jsonld::Dropped`
  (`src/jsonld/mod.rs` ~:64-69), `features::refactor::apply`
  (`src/features/refactor.rs` ~:627, and its line ~:79 of the
  public-interface doctest), `cli::output` as a private module
  (`src/cli/mod.rs` ~:10). `features::shacl_validate::run` (~:256) names
  its return type in full instead of a crate-private alias. Four rows
  join the `boundaries` test's `LAYERS` (~:241-250) for
  `src/sparql/structure.rs`, `diagnostics.rs`, `validate.rs` and
  `format.rs`, with what each names after PR 11.
- **The SHACL call sites of the SPARQL parser set-up.**
  `src/shacl/sparql.rs` (~:101-106) and
  `src/features/shacl_lint/sparql.rs` (~:70-75) call
  `spargebra_input::parser_with` (PR 11 ticket 08). The validator still
  fails on a refused namespace and the lint still skips it; the two
  inline set-ups go.
- **One `Problem::code`.** `batch::Problem` (`src/batch.rs` ~:196) gets
  the method; the free functions in `src/cli/check.rs` (~:15-20) and
  `src/cli/output.rs` (~:212-218) are deleted, and the browser engine's
  inline match (`web/engine/src/api.rs` ~:147) calls it.
  `cli/check.rs`'s copy of the "SHACL skipped" code (~:13) is the
  constant of `features::shacl_validate`.
- **One stdout writer for the CLI.** The closed-pipe handling written
  four times (`src/cli/format.rs` ~:168-175, `query.rs` ~:97-102,
  `codes.rs` ~:232-237, `check.rs` ~:237-242) is one function in
  `cli/mod.rs`; the two `print!` calls that panic on a closed pipe
  (`src/cli/mod.rs` ~:358, `src/main.rs` ~:45) use it.
- **Module comments:** `src/jsonld/mod.rs` ~:29-30 (`graphs` is filled),
  `src/ofn/mod.rs` ~:8-18 (the stage `expected`), `src/owx/mod.rs` ~:4
  and ~:89-91 and the test name `owl_xml_is_read_and_never_written`
  (rename writes OWL/XML).

Not taken, with the reason: doctest lines for types no consumer names
(the doctest's own rule is "paths consumers use"; `imports::Target` and
`Format` cannot even be named); one registry that builds `CODES` (M, and
PR 10 ticket 12 decides how `turbowl/` codes are known); moving state
into new server groups (PR 04's area).

**Blocked by:** the merge of PR 10 and PR 11 into `main`; 18.
**Status:** todo. **Size:** M (about 120 changed lines, more deleted than
added).

Files: **`src/lib.rs`** (~:79, ~:241-250), `src/sparql/mod.rs` (~:75), `src/jsonld/mod.rs` (~:29-30, ~:64-69), `src/features/refactor.rs` (~:627), **`src/cli/mod.rs`** (~:10, ~:263, ~:358), `src/features/shacl_validate.rs` (~:256), `src/shacl/sparql.rs` (~:101-106), `src/features/shacl_lint/sparql.rs` (~:70-75), **`src/batch.rs`** (`Problem` ~:196), `src/cli/check.rs`, `src/cli/output.rs`, `src/cli/format.rs`, `src/cli/query.rs`, `src/cli/codes.rs`, `src/main.rs` (~:45), `web/engine/src/api.rs` (~:147), `src/ofn/mod.rs`, `src/owx/mod.rs` (comments), **`test/cli.test.mjs`**.

- [ ] Red first: `test/cli.test.mjs`, "help and usage do not fail when the reader has gone": `turtle-lsp --help` and `turtle-lsp` with no arguments, with stdout closed by the reader at once, exit 0 and print no panic. Fails on the base (a panic, exit 101), on the platforms where the write fails.
- [ ] Red first for the layer rows: a line `use crate::features::hover;` added to `src/sparql/validate.rs` makes `boundaries` fail (shown once and reverted; named in the PR description). Fails on the base (the file is in no row).
- [ ] `timeout 120 cargo test --release --locked --doc` passes with the doctest line removed; clippy `-D warnings` passes (a narrowed item that something public still names is a compile error, which is the check).
- [ ] No behaviour changes for the rest: `test/shacl-sparql.test.mjs`, `test/shacl-sparql-lint.test.mjs`, `test/cli.test.mjs`, `test/cli-json.test.mjs`, `test/cli-codes.test.mjs`, `web/test/engine.test.mjs` pass unchanged; `grep -rn "SparqlParser::new" src --include=*.rs` shows only `spargebra_input.rs` and test modules.
- [ ] fmt, clippy, lib unit tests, doc tests, `node web/build.mjs`, the Node tests named above.
