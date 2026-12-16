# 13: VS Code: numbers sort exactly; an escaped IRI is one IRI

**What to build:** spec decision 13. Findings: `B2/T8/b2-T8-2`,
`B2/T8/b2-T8-17`.

- b2-T8-2: the query results panel sorts numeric cells with
  `Number(a) - Number(b)` (`compareText`,
  `editors/vscode/src/query-results-view.js` ~:297-303). Two integers
  past 2^53 that differ become the same double, so an ascending sort can
  leave the larger first, in the panel and in the CSV export. Integers
  and decimals with no exponent are compared exactly: sign, then the
  digits with the fractions padded to one length, as `BigInt`. A form
  with an exponent keeps `Number`. The JetBrains panel loads the same
  file.
- b2-T8-17: the TextMate grammars refuse every backslash inside `<…>`
  (`editors/vscode/syntaxes/turtle.tmLanguage.json` ~:40-43,
  `sparql.tmLanguage.json` ~:56-59), so in
  `<http://example.org/\u0061#b>` the `#` starts a comment and the rest
  of the line is grey. The IRI rule also takes `\uXXXX` and `\UXXXXXXXX`.
  TriG, N-Triples and N-Quads include the Turtle rule.

**Blocked by:** none. Builds on PR 05 (its ticket 03 edits other
functions of `query-results-view.js`). **Status:** todo. **Size:** S (about 15 lines and
two patterns).

Files: `editors/vscode/src/query-results-view.js` (~:297-303), `editors/vscode/syntaxes/turtle.tmLanguage.json`, `editors/vscode/syntaxes/sparql.tmLanguage.json`, `editors/vscode/test/query-results.test.mjs`, `editors/vscode/test/grammar.test.mjs`.

- [ ] Red first, each fails on the base: `editors/vscode/test/query-results.test.mjs`, "sorting compares integers and decimals exactly past 2^53" beside "sorting by a column: numbers by value, unbound last, then descending; ties keep their order" (rows `9007199254740993`, `9007199254740992` sort to the second, then the first; `0.10000000000000001` after `0.1`; the negative pair; base: input order); `editors/vscode/test/grammar.test.mjs`, "an IRI with a Unicode escape is one IRI, not a comment" beside "RDF 1.2 tokens" (`<http://example.org/\u0061#b> <urn:p> "A" .` in Turtle, N-Triples and inside a SPARQL `ASK`: one IRI scope, no comment scope).
- [ ] Class tests: random pairs of decimal strings (a seeded generator, 1,000 pairs, signs, leading zeros, long fractions) compare as an exact reference written with `BigInt` compares them; every `IRIREF` of the W3C Turtle and SPARQL positive syntax tests gets exactly one IRI scope from the grammar.
- [ ] `(cd editors/vscode && timeout 120 node --test test/*.test.mjs)`.
