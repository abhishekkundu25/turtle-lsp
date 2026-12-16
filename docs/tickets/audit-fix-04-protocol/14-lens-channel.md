# 14: A changed query refreshes the reference lenses it changes

**What to build:** `B2/T6/b2-T6-2`. A reference lens counts the uses of a
term in SPARQL documents too (`resolve_code_lens`, `src/ide/display.rs`
~:156-162), but SPARQL documents never enter the knowledge index
(`Workspace::sync`, `src/workspace.rs` ~:630-640), so an edit, open or close
of a query, or a query file changed on disk, asks for no lens refresh. The
count and the jump targets in another document stay stale. On `didOpen`,
`didChange` and `didClose` of a SPARQL document (`src/server.rs`
~:1021-1091; the kind is already known there) and for SPARQL paths in
`watched_files_changed` (~:1184-1210), `Refresh` is told "lenses stale";
it is debounced with the timer of ticket 12 and sends only
`workspace/codeLens/refresh`.

**Blocked by:** 13 (the split of `Refresh`), 17 (lock only: the
`DidChange` arm of `src/server.rs`). `watched_files_changed` is
also edited by `audit-fix-03` (a deleted folder retries imports; another
line of the same function). **Status:** done (361142dd). **Size:** S (about 30 lines).

Files: `src/server/refresh.rs`, `src/server.rs` (~:1021-1091 three call sites, ~:1184-1210 one), `test/lens.test.mjs`.

- [ ] Red first: `test/lens.test.mjs`, "a query that starts to use a term refreshes that term's lens", beside "SPARQL documents get no reference lenses, only Run query" (~:130), with `codeLens.refreshSupport`: the client gets `workspace/codeLens/refresh`, and the lens resolved again says "1 reference". Fails on `main` before the fix (`refreshes 0`). Repro: `$SP/audit3/repro/b2-T6/references.mjs`.
- [ ] The same for a query closed, and for a `.rq` file changed on disk (a watcher event).
- [ ] An edit of a query sends no `workspace/inlayHint/refresh`, no `workspace/semanticTokens/refresh` and no diagnostics for other documents; ten edits inside the debounce send one lens refresh.
- [ ] The class test is the refresh oracle of ticket 18. The keystroke rows of `bench/perf.mjs` (the SPARQL rows too) do not move.
- [ ] fmt, clippy, lib unit tests, `timeout 120 node --test --test-timeout=30000 test/lens.test.mjs`.
