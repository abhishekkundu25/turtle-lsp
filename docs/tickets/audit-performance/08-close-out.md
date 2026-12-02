# 08: Close-out, phase 2: the numbers

**What to build:** the full validation of phase 2 and the benchmark against
the baseline build of `e45b2821` on a quiet machine (load under 1, or the load
stated): alternate `TURTLE_LSP_BIN=<baseline>` and the fix build, 5 runs
each, `--compare`; `bench/web-track.mjs` against the baseline `lsp-host.js`;
A6-5 by its `timing_` test and a targeted run on both builds; `--only
big-file-peak`. Record each row's p50, spread, run count, load and limiter in
this README; `CHANGELOG.md` under `## Unreleased`; the spec's status.

**Blocked by:** 01-07. **Status:** ready-for-agent

Files: `CHANGELOG.md`, `docs/specs/audit-performance.md`, this README.

- [ ] Every suite in AGENTS.md green, each under 120 s, nothing else running.
- [ ] Each P2 row improves by more than its spread, or the limiter is named.
