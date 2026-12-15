# 12: The W3C SPARQL 1.2 evaluation tests run

**What to build:** spec decision 12, test infrastructure with no finding
(CI gap 6 of the plan). `tests/w3c_sparql_eval.rs` runs only the SPARQL
1.1 evaluation suites: its directory list (~:46-56), status file (~:59)
and base URL (~:62) are fixed to `sparql11`. The vendored
`tests/w3c/sparql-tests/sparql12/` holds 65 query evaluation tests in six
folders (`codepoint-escapes` 5, `eval-triple-terms` 38, `expression` 5,
`grouping` 2, `lang-basedir` 12, `rdf11` 3) that nothing runs. (The plan
names a folder `eval12` with 60 tests; there is no such folder.) Each
directory entry gets its suite root and base URL, the six folders are
added, and their status rows are written with `SPARQL_W3C_WRITE=1`. A
test that fails is recorded with its reason in the status file, as the
1.1 file does, and listed in the README; it is not fixed here unless the
fix is one of this PR's tickets.

**Blocked by:** none (09 changes the parser: run after it for final
status rows). **Status:** todo. **Size:** tests only (about 50 lines and
the status rows).

Files: `tests/w3c_sparql_eval.rs` (~:46-110), `tests/w3c/sparql-tests/sparql12/eval-status.tsv` (new).

- [ ] The runner reports 65 SPARQL 1.2 evaluation tests found; the count of passed and of known-failing is in the README.
- [ ] A seeded check: one status row changed from "pass" to "fail" makes the run fail and name the test (shown once in the PR description).
- [ ] The 1.1 rows and count are unchanged; the run stays under 120 s.
- [ ] `timeout 120 cargo test --release --locked --test w3c_sparql_eval`.
