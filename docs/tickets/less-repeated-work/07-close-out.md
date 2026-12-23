# 07: Close-out

**What to build:** the full validation of the merged branch, the benchmark
against `main` in alternating runs, and the docs.

**Blocked by:** 01-06. **Status:** ready-for-agent

Files: `CHANGELOG.md`, `ARCHITECTURE.md`, the spec, this ticket set.

- [ ] Every suite of `AGENTS.md` that the change can reach is green, each run under two minutes.
- [ ] The rows for each changed path are recorded with the runs, the spread and the limiter, and none is worse than `main` beyond the spread.
- [ ] `CHANGELOG.md` names the gains that were measured and the order of files in a rename.
- [ ] One independent review of the whole diff; its valid findings are fixed.
