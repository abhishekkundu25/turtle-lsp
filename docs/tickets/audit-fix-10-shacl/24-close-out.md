# 24: Close-out, PR 10

**What to build:** the full validation of this PR, then the documents.
Only this ticket edits them.

- `CHANGELOG.md` under `## Unreleased`: one line per user-visible fix, by
  decision of the spec. Behaviour changes are named as such: a malformed
  parameter or path is now a failure (`shacl-failure`,
  `shacl-invalid-path`) where it was a violation or nothing; an untyped
  class with an explicit target has no implicit class target; `check` reports reasoning findings, and a skipped reasoning run as a
  warning (decision D3(a)); the step budget is per focus node (the entry that said
  "each shape check counts as one step (40 million)" gets its follow-up
  line); the syntax cap note can be a warning.
- `README.md`: the `check` text on reasoning (~:538-543), the SHACL
  section on failures and on the message order (decision 10-A).
- `ARCHITECTURE.md`: `batch` in the "called by" of `reasoning`;
  `syntax::strings` owns the literal writer; `shacl::validate`'s compile
  step.
- The spec's status, this README's statuses, Departures and Follow-ups;
  the size of the largest source diff per ticket.

**Blocked by:** 01-23. **Status:** done. **Size:** docs only.

Files: `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, `docs/specs/audit-fix-10-shacl.md`, this README.

- [ ] Every suite of AGENTS.md green, each run under 120 s, nothing else running: fmt, clippy, lib unit tests, `timing_` tests one at a time, each integration test file (`w3c_shacl`, `diagnostics_agree`, `chaos`, `memory_growth` among them), doc tests, the Node tests, `npm run test:latency`, the browser engine and page tests, the VS Code tests.
- [ ] `node bench/perf.mjs` on a quiet machine, 5 alternating runs against the base: the scenarios `editing`, `check-cli`, `shacl`, `trig-shacl`, `typed-completion` and `requests-100k` do not move outside the spread; `--only big-file-peak` stays under 64 bytes per input byte. The numbers, the run count and the spread go in this README.
- [ ] The coverage script passes (43 bugs, each in one ticket) and the test counts are recorded here.
- [ ] No test is `#[ignore]`d and no check is exempted; the three rewritten tests of ticket 05 are named in Departures.
