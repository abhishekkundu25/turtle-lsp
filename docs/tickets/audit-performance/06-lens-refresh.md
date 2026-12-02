# 06: Lens resolves read a fresh-enough SPARQL file list

**What to build:** A8-14. `sparql_documents`
(`src/workspace/sparql_files.rs` ~:72-96) gets a freshness mode; lenses
(`src/ide/display.rs` ~:158 → `src/ide/navigation.rs` ~:100) use the cached
mode: with watchers no stat sweep; without watchers at most one rescan per
interval. References and rename keep the disk check.

**Blocked by:** phase 1 ticket 19 (`src/ide/navigation.rs`). **Status:** ready-for-agent

Files: `src/workspace/sparql_files.rs`, **`src/ide/navigation.rs`** (~:100 only), `src/ide/display.rs`.

- [ ] Test beside `display.rs` ~:695 with a `cfg(test)` refresh counter: 100 resolves make 1 refresh, with and without watchers; a new `.rq` file still shows after the interval or its watcher event.
- [ ] fmt, clippy, lib unit tests, `test/lens*.test.mjs` or the protocol file for reference lenses.
