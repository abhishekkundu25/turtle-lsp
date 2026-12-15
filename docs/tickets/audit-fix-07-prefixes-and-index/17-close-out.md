# 17: Close-out, PR 07

**What to build:** the full validation of PR 07, then the docs:
`CHANGELOG.md` under `## Unreleased` (the user-visible fixes: kinds from
meta-classes, datatypes in the SHACL lint, the bounded outline detail,
the folds, the shown names under a shadowed prefix, the hint position,
D7c and D7d as decided, and "faster" lines with the measured factors),
the README lines the changes touch (outline detail, `undeclared-prefix`
message, `.ofn` completion under D7c, semantic token types if their text
changes), the `ARCHITECTURE.md` rows of `syntax::names`,
`features::prefixes` (the query sweep, the run iterator) and `knowledge`
(the kind function, `terms_by_namespace`), this README's statuses and
departures, and the spec's status.

**Blocked by:** 01-16. **Status:** todo. **Size:** docs only.

Files: `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, `docs/specs/audit-fix-07-prefixes-and-index.md`, this README.

- [ ] Every suite in AGENTS.md green, each run under 120 s, nothing else running: fmt, clippy, lib unit tests, `timing_` tests alone, each integration test file, doc tests, the Node tests (with `term-kind`), `web/test/engine.test.mjs`, the VS Code tests, `tools/check-vocab.sh`.
- [ ] `node bench/perf.mjs` on a quiet machine, three runs each, against the base, for `typed-completion`, `near-miss`, `requests-100k`, `undeclared-prefix`, `editing`, `document-symbol-rss`, `big-file-peak`, `big-functional`: figures and spread recorded here; no row slower outside the spread; `big-file-peak` under 64 bytes per input byte.
- [ ] The coverage script of the README passes; the test counts are recorded here.
- [ ] The CHANGELOG lines of PRs 06, 08 and 09 are kept when this branch is rebased on `main`.
