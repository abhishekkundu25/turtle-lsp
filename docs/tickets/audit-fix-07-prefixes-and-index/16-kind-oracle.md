# 16: The kind table and the name round trip

**What to build:** the class-level tests of this PR that span tickets.
Findings: none of its own (it keeps the 33 closed).

1. **Cross-feature kind table**, a new `test/term-kind.test.mjs` through
   `test/lsp-client.mjs`. One workspace: `ex:BusinessClass` (a class),
   `ex:b1 a ex:BusinessClass`; `ex:RentalProperty` (a class),
   `ex:r1 a ex:RentalProperty`; `ex:Puppy rdfs:subClassOf ex:Dog` with no
   type; `ex:age a owl:DatatypeProperty, owl:FunctionalProperty`;
   `ex:knows a owl:ObjectProperty`; a SHACL shape; the datatype
   `geo:wktLiteral`; the class `foaf:Person`. For each term the test asks
   `documentSymbol`, `workspace/symbol`, completion (the item kind and the
   OWL Functional slots it is offered in), `typeHierarchy`, `turtle/graph`
   and, for the last two, `sh:datatype` linting. Every answer is compared
   with one table of literals in the test. Two features that disagree fail
   it.
2. **Name round trip**, in `src/features/hover.rs` tests: for 2,000 random
   scopes and IRIs from a fixed seed (vocabulary namespaces shadowed and
   not), `hover::short` gives different text for different IRIs, and a
   `prefix:local` it gives reads back as the IRI under the scope, or under
   the vocabulary's own prefix when the scope has none of that name.

**Blocked by:** 05, 07, 08, 11. **Status:** done. **Size:** tests only.

Files: `test/term-kind.test.mjs` (new), `src/features/hover.rs` (tests only).

- [ ] The table passes; it is shown to fail when ticket 07 is reverted locally (the two instance rows) and when 08 is reverted (the `foaf:Person` datatype row), and the PR description says so.
- [ ] The round trip passes; it is shown to fail when ticket 05 is reverted.
- [ ] `timeout 120 node --test --test-timeout=30000 test/term-kind.test.mjs` runs under 30 s and leaves no server process (`test/procs.mjs` check, as the other Node tests).
- [ ] The server is started through `test/lsp-client.mjs`.
