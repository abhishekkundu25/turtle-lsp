# 21: Close-out, PR 11

**What to build:** the full validation of this PR, then the documents.
Only this ticket edits them.

- `CHANGELOG.md` under `## Unreleased`: one line per user-visible fix.
  Behaviour changes are named as such: RDF/XML reports attributes on
  `rdf:RDF` and `rdf:Description` as an attribute, keeps comments in XML
  literals, gives inherited `its:dir` to text (decision D7(a)), reads
  lists nested past 256 elements, and gives no IRI for an unexpanded
  entity reference; JSON-LD reports an ill-formed default language,
  conflicting indexes and an IRI budget; SPARQL accepts
  `GROUP BY (?v AS ?a)` and a blank node label around `FILTER EXISTS`,
  refuses an empty query with its own message, and reports a bad prefix
  setting in `check`; OWL keeps the axioms after a typing mistake.
- `docs/specs/jsonld.md` (~:150-154): the keystroke budget as tickets 18
  to 20 leave it (decision D8(a)).
- `ARCHITECTURE.md`: `sparql::spargebra_input` owns the parser set-up;
  `syntax` owns the IRI budget constants; the reader limits table (the
  RDF/XML depth, the entity floor).
- `vendor/spargebra/PATCH.md` is edited by tickets 09 and 10, not here.
- The spec's status, this README's statuses, Departures, Follow-ups, the
  #217 table.

**Blocked by:** 01-19 (19 built or closed by its gate), and the gate of 20
recorded: closed, or handed on as its own PR after PR 12.
**Status:** todo. **Size:** docs only.

Files: `CHANGELOG.md`, `README.md`, `ARCHITECTURE.md`, `docs/specs/jsonld.md`, `docs/specs/audit-fix-11-parsers.md`, this README.

- [ ] Every suite of AGENTS.md green, each run under 120 s, nothing else running: fmt, clippy, `tools/check-vendor.sh`, lib unit tests, `timing_` tests one at a time, each integration test file (`w3c_jsonld`, `w3c_sparql`, `w3c_sparql_eval`, `ofn_oracle`, `owx_oracle`, `jsonld_oracle`, `jsonld_budget`, `chaos`, `corpus_edits`, `memory_growth` among them), doc tests, the Node tests, `npm run test:latency`, the browser engine tests, the VS Code tests.
- [ ] `node bench/perf.mjs` on a quiet machine, 5 alternating runs against the base: the scenarios `editing`, `jsonld`, `jsonld-contexts`, `big-rdfxml`, `big-owlxml`, `big-functional` and `typed-completion` do not move outside the spread; `--only big-file-peak` under 64 bytes per input byte. The numbers, run count and spread go in this README.
- [ ] The coverage script passes (31 bugs, each in one ticket); the test counts are recorded here; the tests whose pinned values changed (tickets 13, 14, 17) are named in Departures.
- [ ] Issue #217 gets a comment with the table of ticket 18 and what was decided; it is closed only if the x86 budget is met or the budget text was changed with the maintainer's word.
