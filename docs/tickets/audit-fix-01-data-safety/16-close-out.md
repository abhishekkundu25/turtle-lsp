# 16: Close-out

**What to build:** the full validation of this PR, then the documents.
Only this ticket edits them.

- `CHANGELOG.md` under `## Unreleased`: one line per fix a user sees, by
  part (write-back; byte order marks; `--stdin-filename` through a link;
  revisions as their own documents, with D1's answer; one source per file;
  the server survives a bad message and ends with its client; JSON-LD
  completion and the label fix), and the changed behaviours: a `?query`
  buffer adds nothing to the workspace (D1), `format` no longer syncs each
  file (D2), a lone surrogate arrives as U+FFFD.
- `ARCHITECTURE.md`: the row of `server::wire` (it reads frames now), the
  new `src/server/client_process.rs`, `jsonld::json::path_to` as the one
  cursor of JSON-LD features, and the rule "one active source per file" in
  the `knowledge` row.
- `README.md`: only if it states the old behaviour of one of the above.
- `AGENTS.md`: the `cli-format-write` scenario in the benchmark paragraph.
- This README: statuses with commits, departures, follow-ups, the
  validation table. The spec: status.

**Blocked by:** 01-15. **Status:** todo. **Size:** documents only.

Files: `CHANGELOG.md`, `ARCHITECTURE.md`, `README.md`, `AGENTS.md`, `docs/specs/audit-fix-01-data-safety.md`, this README.

- [ ] Every suite of AGENTS.md green, each run under 120 s, nothing else
  running: fmt, clippy `-D warnings`, lib unit tests, `timing_` tests one
  at a time, each integration test file (`chaos` with a new seed too), the
  doc test, the Node tests (`npm run test:node` names no passing `todo`),
  `test:latency`, the browser engine tests (the engine builds: the wire
  and watcher code is `cfg(not(target_arch = "wasm32"))`), the VS Code
  tests.
- [ ] `node bench/perf.mjs` against `main` on a quiet machine: no gated
  keystroke row over the gate; `jsonld-completion` and `cli-format-write`
  within their budget lines of the spec. Numbers, run counts and spreads
  recorded here.
- [ ] No server process and no temporary file left after the suites
  (`test/resources.test.mjs`; the folders the write-back tests used).
- [ ] The Coverage script of this README passes, and every ID of its
  table is in the CHANGELOG entry or in the follow-ups with its reason.
- [ ] The test counts recorded here.
