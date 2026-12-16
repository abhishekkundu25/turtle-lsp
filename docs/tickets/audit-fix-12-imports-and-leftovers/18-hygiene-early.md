# 18: Clean-ups in files no other PR of this wave edits

**What to build:** spec decision 18. No audit row; the plan's hygiene
list (section 3C), the items that are true in the code and touch no file
of PRs 10 and 11.

- **Code actions filter `only` in one place.** `ide::Session` filters
  the quick fixes by `context.only` (`src/ide/edit.rs` ~:78-87), while
  the three other sources of code actions filter themselves.
  `quickfix::code_actions` (`src/features/quickfix.rs` ~:670-695) filters
  its own list; the eight lines in `ide/edit.rs` are deleted.
- **`codes` reads its flags with the CLI's flag reader.**
  `cli::codes::parse` (`src/cli/codes.rs` ~:33-64) is a second
  hand-written cursor; it uses `cli::args::Args`
  (`src/cli/args.rs` ~:117-186, made visible to the `cli` module).
  About 15 lines go. `asks_json` in `cli/mod.rs` stays (it must read a
  command line that already failed).
- **`query` reads its query file through the one file reader.**
  `src/cli/query.rs` ~:39 reads with `std::fs::read_to_string` and strips
  the byte order mark itself; it calls `workspace::read_text`.
  (`src/extensions/run_query.rs` ~:342 is PR 01's.)
- **Module comments that say what is no longer so:** `src/vocab.rs`
  ~:1-3 (name `tools/check-vocab.sh --write`, the command the maintainer
  runs); `src/features/completion/owx.rs` ~:1-2 (completion is not the
  only edit: rename writes OWL/XML); `src/workspace/kinds.rs` ~:7-9
  ("every row is a file the server watches"), if PR 03 left the
  sentence.

Not taken, with the reason (recorded in the spec): moving the `same_*`
functions into `src/oracle.rs` (product code calls `same_analysis`, and
product code may not name `oracle`); narrowing `Analysis::with_loader`
(a test in `tests/` uses it); a lint against `std::fs::read_to_string`
(no such rule is written, and three reads are right as they are);
replacing the three progress methods; moving `imports::fetch_actions`; a
"every `pub` item has a consumer" lint.

**Blocked by:** 02 (lock: `quickfix.rs`). Builds on PR 08 (tickets 05 and
06 edit `quickfix.rs` and the code-action routing first). **Status:**
todo. **Size:** S (about 30 lines changed, about 25 deleted).

Files: **`src/features/quickfix.rs`** (~:670-695), `src/ide/edit.rs` (~:78-87), `src/cli/codes.rs` (~:33-64), `src/cli/args.rs` (visibility), `src/cli/query.rs` (~:39), `src/vocab.rs`, `src/features/completion/owx.rs`, `src/workspace/kinds.rs` (comments).

- [ ] Red first: `only_filters_inside_the_quick_fix_source` in `src/features/quickfix.rs` tests: `quickfix::code_actions` with `only: ["refactor"]` on a document that has a quick fix returns nothing. Fails on the base (it returns the quick fix; only the caller filtered). `only_filters_the_quick_fixes_and_no_only_offers_all_three_sources` (`src/ide/edit.rs` ~:260) passes unchanged.
- [ ] No behaviour changes for the other items: `test/cli-codes.test.mjs` (every flag form of `codes` and `explain`), `test/query-cli.test.mjs` and PR 01's `test/bom.test.mjs` pass unchanged; `cargo test --test chaos` passes (it calls `quickfix::code_actions`).
- [ ] fmt, clippy, lib unit tests, `test/cli-codes.test.mjs`, `test/query-cli.test.mjs`, `test/sparql-actions.test.mjs`, `test/refactor.test.mjs`.
