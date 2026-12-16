# 12: Close-out, PR 06

**What to build:** the full validation of PR 06, then the docs:
`CHANGELOG.md` under `## Unreleased` (one line per user-visible fix, by
syntax: RDF/XML and OWL/XML attribute, value and element offers; OWL
Functional phases; Turtle comments, strings, directives and slots; SPARQL
multiword keywords, prologue, variables, paths), the `ARCHITECTURE.md` row
of `rdfxml::xml` (the one start-tag scan) and of `features::completion`
(the statement walk), the README's completion section if it lists where
items are offered, this README's statuses and departures, and the spec's
status.

**Blocked by:** 01-11. **Status:** done. **Size:** docs only.

Files: `CHANGELOG.md`, `README.md` (completion section only), `ARCHITECTURE.md`, `docs/specs/audit-fix-06-completion.md`, this README.

- [x] Every suite in AGENTS.md green, each run under 120 s, nothing else running: fmt, clippy, lib unit tests, `timing_` tests alone, each integration test file (with `completion_oracle`), doc tests, the Node tests, `web/test/engine.test.mjs`, the VS Code tests. (Green but for two `timing_` tests and the corpus test of `vocabulary`, which fail on `main` too: see the README's Validation.)
- [x] `node bench/perf.mjs --only typed-completion`, `--only xml-completion`, `--only requests-100k` and `--only editing` on a quiet machine, three runs each, against the base: the figures and their spread recorded here; no completion row outside the spread. (Run on a loaded machine with an A/A control, 12 and 24 rounds: see the README's Validation.)
- [x] The coverage script of the README passes; the test counts are recorded here.
- [ ] The CHANGELOG lines of PRs 07, 08 and 09 are kept when this branch is rebased on `main`.
