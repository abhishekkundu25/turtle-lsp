# 10: A clean `check` does not scan every file once per file

**What to build:** `B2/T5/b2-T5-9`. In a CLI run every file is an open
document. `Workspace::knowledge()` (`src/workspace.rs` ~:648-688) scans the
whole `open` map for stale analyses on each call, and the batch calls it per
file (`try_diagnostics`, `src/batch.rs` ~:633-643; `fixes`, ~:694-738), and
twice per file for JSON and SARIF. A clean check of N files is then
quadratic (32,000 tiny files: 1.9 s concise, 3.0 s JSON). The workspace
keeps the set of open documents whose analysis is out of date
(`stale_open`); every place that outdates an open analysis goes through one
helper that adds to it, and `knowledge()` reads the set, so a call with
nothing stale is O(1). `fixes` returns at once for an empty diagnostic list.

**Blocked by:** 04, 08, 09 (lock only: the helper replaces lines inside
the hunks those tickets edit in `src/workspace.rs`,
`src/workspace/prefixes.rs` and `src/workspace/contexts.rs`). **Status:** todo. **Size:** S to M (about 60 lines; the helper
replaces the direct `analyzed.outdate()` and `Analyzed::No` writes in
`src/workspace.rs`, `src/workspace/prefixes.rs` ~:171-183 and
`src/workspace/contexts.rs`).

Files: `src/workspace.rs` (~:648-688 and the helper), `src/workspace/prefixes.rs` (`reset_open_below` ~:171-183: the two lines that outdate), `src/workspace/contexts.rs` (the lines that outdate), `src/batch.rs` (~:694-700), `src/workspace/tests.rs`.

- [ ] Red first: `src/batch.rs` tests, `timing_a_clean_check_is_linear_in_the_number_of_files`, beside `timing_many_undeclared_uses_are_not_quadratic` (~:1540): 8,000 and 16,000 one-comment Turtle files, JSON output with fixes asked; double the files, at most 2.2 times the time. Fails on `main` before the fix (about 2.9 times). Repro: `$SP/audit3/repro/b2-T5/files.mjs`.
- [ ] `src/workspace/tests.rs`, `knowledge_analyses_each_stale_open_document_once_whatever_outdated_it`: an edit, a prefix-file edit, a context change and a new context loader each make the next `knowledge()` analyse exactly the documents they touch (asserted on the diagnostics each document then gives, not on the set).
- [ ] `fixes_are_found_only_when_asked` (~:1437) stays green; JSON and SARIF output of a clean run is byte-equal to `main`'s.
- [ ] fmt, clippy, lib unit tests, `timeout 120 node --test --test-timeout=30000 test/cli-json.test.mjs test/cli.test.mjs`. The keystroke rows of `bench/perf.mjs` do not move.
