# 21: Close-out, phase 1

**What to build:** the full validation of phase 1 (spec-to-slices step 8),
then the docs: `CHANGELOG.md` under `## Unreleased` (one line per user-visible
fix, by pattern; the behaviour change for `<owl:Class rdf:resource=…>`
imports; the new exit-2 case), the ARCHITECTURE.md rows for
`syntax::strings` and `shacl::validate::meter` (and `features::prefixes`'
new role), the CLI exit-code text in the README if it lists the cases, this
README's statuses and departures, and the spec's status.

**Blocked by:** 01-20. **Status:** ready-for-agent

Files: `CHANGELOG.md`, `ARCHITECTURE.md`, `README.md` (exit codes only), `docs/specs/audit-essentials.md`, this README.

- [ ] Every suite in AGENTS.md green, each under 120 s, nothing else running: fmt, clippy, lib unit tests, `timing_` tests alone, each integration test file, doc tests, the Node tests, the browser engine and editor tests, the VS Code tests (Node and web).
- [ ] The test counts recorded here.
