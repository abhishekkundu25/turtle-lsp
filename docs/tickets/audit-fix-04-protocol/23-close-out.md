# 23: Close-out, PR 04

**What to build:** the full validation of the PR, then the documents. Only
this ticket edits them.

- `CHANGELOG.md` under `## Unreleased`: one line per user-visible fix, by
  part (query runs; settings; client capabilities; cross-file refresh). The
  behaviour changes get their own lines: `maxTriples: 0` is no limit (D4);
  thirteen VS Code settings are per window (D5); Run query in VS Code for the
  Web; a client without code-action literals gets no code actions (04-C);
  the browser reads `turtle-lsp.json` with the server's reader (04-B).
- `README.md` and `editors/vscode/README.md`: the note that Run query is
  off in the browser (~:110 of the extension's README, and the web note of
  the root README) goes; the `maxTriples` text (~:1357-1359) follows D4;
  the multi-root note follows D5.
- `ARCHITECTURE.md` and `AGENTS.md`: the server state groups gain
  `server/caps.rs`; `worker::Latest` (if 19 was built) in the `worker`
  paragraph; `knowledge::Mirror` (if 21 was built); the two change counters
  of the knowledge index and what each refreshes. The plan's
  `src/server/published.rs` does not exist and is not added.
- `editors/vscode/schemas/turtle-lsp.schema.json` descriptions if D4
  changed their wording.
- If turbowl#22 is not released: ticket 22 moves to PR 12 (its ticket 20
  is the placeholder), and this README and the spec say so.
- If 19 (`worker::Latest`) or 21 (`knowledge::Mirror`) is not built here,
  it moves to PR 12 as its own file, unchanged. A moved 19 edits files that
  PR 10 edits in wave D (`src/features/shacl_validate.rs`,
  `src/reasoning/worker.rs`), so it is built there after PR 10 is merged.
- This README: statuses with commit ids, Departures (with the recorded
  controls of ticket 18), Follow-ups, the validation table. The spec:
  status, the decisions as decided.

**Blocked by:** 01 to 18 and 20; 19, 21 and 22 each done here or moved to
PR 12 (this README says which). **Status:** done (the close-out commit). **Size:**
documents only.

Files: `CHANGELOG.md`, `README.md`, `editors/vscode/README.md`, `ARCHITECTURE.md`, `AGENTS.md`, `editors/vscode/schemas/turtle-lsp.schema.json`, `docs/specs/audit-fix-04-protocol.md`, this README.

- [ ] Every suite in AGENTS.md green, each run under 120 s, nothing else running: fmt, clippy, lib unit tests, `timing_` tests one at a time, each integration test file (with the new `refresh_oracle`), the doc test (the public-interface list holds `Embedded::set_settings_file` if 06 was built), the Node tests, `npm run test:latency`, the browser engine and editor tests, the VS Code tests (Node and web).
- [ ] `node bench/perf.mjs` on a quiet machine, against the PR's base: no gated keystroke row is over the gate; the numbers go in this README with the load average.
- [ ] The coverage script in this README's Coverage section rerun: 24 of 24.
- [ ] The test counts recorded here.
