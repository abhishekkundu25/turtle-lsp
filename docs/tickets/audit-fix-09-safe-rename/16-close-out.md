# 16: Close-out, PR 09

**What to build:** the full validation of PR 09, then the docs:
`CHANGELOG.md` under `## Unreleased` (first the behaviour change: a
rename that would change the graph is refused with the file and line;
then one line per user-visible fix, by syntax; then the two speed fixes
with their measured factors), the README's rename section (what is
refused and why, relative IRIs stay relative, queries inside shapes are
renamed, the new-name rules), the `ARCHITECTURE.md` row of
`ide::navigation` (the verification as the one exit of rename) and of
`rdfxml::rename` and `jsonld::source` where their roles changed, this
README's statuses and departures, and the spec's status.

**Blocked by:** 01-15. **Status:** done. **Size:** docs only.

Files: `CHANGELOG.md`, `README.md` (rename section only), `ARCHITECTURE.md`, `docs/specs/audit-fix-09-safe-rename.md`, this README.

- [x] Every suite in AGENTS.md green, each run under 120 s, nothing else running: fmt, clippy, lib unit tests, `timing_` tests alone, each integration test file (with `rename_oracle` and `rename_oracle_jsonld`), doc tests, the Node tests, `web/test/engine.test.mjs`, the VS Code tests (Node and web: the web client's rename path goes through the same server code).
- [x] `node bench/perf.mjs --only editing` on a quiet machine, three runs, against the base: the rename row and its spread recorded here beside the parse time of the edited files; the row grows by no more than that parse time.
- [x] The S4-1 input: the time before and after recorded here.
- [x] The coverage script of the README passes; the test counts are recorded here.
- [ ] The CHANGELOG lines of PRs 06, 07 and 08 are kept when this branch is rebased on `main`.

Done: the results are in the README's "Validation" section. The
`editing` scenario has no rename row, so the rename rows come from the
lanes' rename scripts, run beside it; the last box is open: `main` holds no
lines of PRs 06, 07 or 08 yet, so they are to check at the next merge of
`main`.
