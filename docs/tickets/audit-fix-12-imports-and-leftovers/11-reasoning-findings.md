# 11: A reasoning finding: once per contradiction, drawn on the term

**What to build:** spec decision 11. Findings: `B1/S10/S10b-4`,
`B1/S10/S10b-6`; and CI gap 11 of the plan (the reasoning tests assert
lines only). Both in `src/reasoning/diagnostics.rs`.

- S10b-4: TurbOWL reports a symmetric rule once per order of its terms
  and the equality rules once per replacement, so one contradiction is
  four or five findings, some of which read "ex:s1 and ex:s1 are the
  same, but declared different". `of` (~:55-137) keeps the first finding
  per (code, the sorted set of all the finding's terms) and drops an
  `eq-diff` finding whose two terms are one term. The key is all terms,
  not the term at fault: two different clashes of one individual (Cat
  and Dog, Cat and Bird) stay two findings.
- S10b-6: in OWL Functional and OWL/XML a finding is drawn from the
  predicate to the object of the triple (`ClassAssertion(:Dog`, or a
  piece of an XML tag) in every axiom after the first:
  `Mentions::places` (~:200-247) knows a subject only for a Turtle
  subject block. For a triple with an IRI subject it takes the span of
  that IRI's reference inside the statement (`Analysis::refs_of`).

**Blocked by:** none. Builds on PR 04 (ticket 19 there, if it
was built, touches this file for `worker::Latest`; ticket 17 keeps results
on their text). **Status:**
todo. **Size:** S (about 25 lines).

Files: `src/reasoning/diagnostics.rs` (`of` ~:77-81, `places` ~:218-230), `test/reasoning.test.mjs`.

- [ ] Red first, `test/reasoning.test.mjs`, each fails on the base: "one contradiction is one finding per term" (`ex:q a owl:AsymmetricProperty . ex:m ex:q ex:n . ex:n ex:q ex:m .`: 2 findings, one on `ex:m`, one on `ex:n`; base 4; `ex:s1 owl:sameAs ex:s2 ; owl:differentFrom ex:s2 .`: 2 findings and no message that names one term twice; base 5; and `ex:x a ex:Cat, ex:Dog, ex:Bird` with both disjointness axioms: still 2 `cax-dw` findings); "an .ofn file's finding is drawn on the individual in every axiom about it" beside "an .ofn file's axioms and members are reasoned over; a finding in it shows at its axiom's line" (the text of every `turbowl/cax-dw` range is `:tom`; base: `ClassAssertion(:Dog`); the `.owx` twin (the range is the value of the `IRI` attribute).
- [ ] Class test: a helper in `test/reasoning.test.mjs` returns the text under a finding's range, and every existing reasoning test asserts that text is the term (today the tests assert `range.start.line` only: 10 places); and over the reasoning fixtures no two findings share code and range.
- [ ] fmt, clippy, lib unit tests, `test/reasoning.test.mjs`, `test/reasoning-hover.test.mjs`.
