# 21: Close-out, PR 12

**What to build:** the full validation of this PR, then the documents.
Only this ticket edits them. PR 12 merges last of its wave (ticket 19
waits for PRs 10 and 11).

- `CHANGELOG.md` under `## Unreleased`: one line per user-visible fix.
  Behaviour changes are named as such: an HTTP answer outside 2xx is not
  a document; a JSON-LD import is read against its final URL, with its
  contexts, and a context's cache file has its own name (and what happens
  to a cache written by the last release, choice 12-A); a workspace
  ontology is imported with its project prefixes; a failed import of an
  import is shown; a named file that is skipped exits 2 (decision
  D3(c)); `"x"@base` is a language tag; `~ []` is a reifier; reasoning
  findings are one per contradiction; an OWL/XML IRI with dot segments
  warns (decision D7(b)); hover escapes Markdown.
- `README.md`: the exit-code table (~:1501), the "Contexts" sentence on
  the import cache, the imports section (catalog namespaces and
  `xml:base`, mapped URLs and the Fetch fix).
- `ARCHITECTURE.md` and `AGENTS.md`: the server state groups (add
  `workspace_diagnostics`; the Threads paragraph); the one thread started
  outside `src/worker.rs` (`sparql::format`'s sized stack) named as the
  exception; the four SPARQL files of the layer table and which of them
  are libraries; `imports::catalog` reads through `rdfxml::xml`.
- The spec's status, this README's statuses, Departures, Follow-ups, the
  finds of ticket 17, the state of ticket 20.

**Blocked by:** 01-20. **Status:** todo. **Size:** docs only.

Files: `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, `AGENTS.md`, `docs/specs/audit-fix-12-imports-and-leftovers.md`, this README.

- [ ] Every suite of AGENTS.md green, each run under 120 s, nothing else running: fmt, clippy, `tools/check-vendor.sh`, lib unit tests, `timing_` tests one at a time, each integration test file, doc tests, the Node tests, `npm run test:latency`, the browser engine and page tests, the VS Code tests (Node and web), the Neovim tests.
- [ ] Resource hygiene after the import tests: no listener, server process or cache directory is left (`test/resources.test.mjs`); nothing reached the internet.
- [ ] `node bench/perf.mjs` on a quiet machine, 5 alternating runs against the base: the scenarios `editing`, `check-cli` and `big-trig` do not move outside the spread. The numbers, run count and spread go in this README.
- [ ] The coverage script passes (29 bugs, each in one ticket); a second run of it over all twelve READMEs shows every one of the 355 open bugs in exactly one ticket (this is the last PR of the plan). The test counts are recorded here.
- [ ] Issue #228 gets a comment with the state of the twelve PRs; issue #97 is closed by ticket 17.
