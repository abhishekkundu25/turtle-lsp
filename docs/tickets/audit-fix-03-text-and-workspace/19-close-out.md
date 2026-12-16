# 19: Close-out, PR 03

**What to build:** the full validation of the PR, then the documents. Only
this ticket edits them.

- `CHANGELOG.md` under `## Unreleased`: one line per user-visible fix, by
  part (line ends and positions; workspace dependencies; file kinds). The
  behaviour changes get their own lines: a `didChange` with an older version
  is refused (choice 03-A); `.RQ` is a query (choice 03-B) or the browser
  Editor follows the table; `Prefixes.ttl` supplies no prefixes (choice 03-C);
  VS Code for the Web reads the JSON contexts its documents name.
- `ARCHITECTURE.md`: a row for `syntax::lines`; the file-kind paragraph
  (~:317) names `kinds::watched_glob` and `data/file-kinds.json` in place of
  `server::WATCHED_FILES`; the workspace section says that every mutator
  returns `Effects`, the merge included, and names `settle_cross_file`,
  `settle_contexts` and the reparse count.
- `AGENTS.md`, "Where things live": the file-extension bullet names the
  fixture and the client parity tests in place of `server::WATCHED_FILES`.
- `src/workspace/kinds.rs` module doc if ticket 12 left it behind;
  `docs/specs/web-extension.md` where it says `.json` contexts are not read.
- This README: statuses with commit ids, Departures, Follow-ups, the
  validation table. The spec: status, and the choices as decided.

**Blocked by:** 01 to 18. **Status:** done. **Size:** documents only.

Files: `CHANGELOG.md`, `ARCHITECTURE.md`, `AGENTS.md`, `docs/specs/web-extension.md`, `docs/specs/audit-fix-03-text-and-workspace.md`, this README.

- [ ] Every suite in AGENTS.md green, each run under 120 s, nothing else running: fmt, clippy, lib unit tests, `timing_` tests one at a time, each integration test file (with the new `line_ends`), the doc test, the Node tests, `npm run test:latency`, the browser engine and editor tests, the VS Code tests (Node and web), the Neovim tests.
- [ ] `node bench/perf.mjs` on a quiet machine, against `main` at the PR's base: no gated keystroke row is over the gate; the numbers go in this README with the load average.
- [x] The coverage script in this README's Coverage section rerun: 37 of 37.
- [x] The test counts recorded here.
