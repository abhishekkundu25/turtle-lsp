# 10: Close-out, PR 08

**What to build:** the full validation of PR 08, then the docs:
`CHANGELOG.md` under `## Unreleased` (one line per user-visible change:
`check --fix` honours `--select`, `--ignore` and `--min-severity`; applies
co-located fixes in one run; stops and says so when fixes remain; D3(b) as
decided; quick fixes need their live finding; Turtle in `.rdf`/`.owl`
keeps its kind), the README row of `--fix` and the exit-code text if they
name the safe fixes, the contract comment on `Fix::safe`
(`src/batch.rs` ~:206-209) under either answer to D3(b), the
`ARCHITECTURE.md` rows of `batch` (the transaction) and
`sparql::features::actions` (the fixer), this README's statuses and
departures, and the spec's status.

**Blocked by:** 01-09. **Status:** done (the close-out commit). **Size:** docs only.

Files: `CHANGELOG.md`, `README.md` (the `--fix` rows only), `ARCHITECTURE.md`, `docs/specs/audit-fix-08-safe-fixes.md`, this README.

- [ ] Every suite in AGENTS.md green, each run under 120 s, nothing else running: fmt, clippy, lib unit tests, `timing_` tests alone, each integration test file (with `fix_oracle`), doc tests, the Node tests, `web/test/engine.test.mjs`, the VS Code tests.
- [ ] `node bench/perf.mjs --only check-cli` and `--only undeclared-prefix` on a quiet machine, three runs each, against the base: the figures and their spread recorded here; no row outside the spread.
- [ ] The coverage script of the README passes; the test counts are recorded here.
- [ ] The CHANGELOG lines of PRs 06, 07 and 09 are kept when this branch is rebased on `main` (each PR adds its own lines under `## Unreleased`).
