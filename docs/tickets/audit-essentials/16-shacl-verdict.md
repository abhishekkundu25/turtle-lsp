# 16: SHACL has three verdicts

**What to build:** spec pattern 7 (A7-5, A7-8), in `src/shacl/validate.rs`
after ticket 04. `check` returns `Verdict { Conforms, Violates, Unknown }`;
each `fail_with` and each depth cut count as one unknown (`cuts` renamed
`unknowns`); a compiled `Shape` gets `incomplete` for a dropped constraint
(failed `prepare` ~:681-700, bad regex ~:621-625: A7-8 reports a failure) or
an ill-formed path; `skip` stays only for deactivated shapes (~:568);
`conforms()` returns `Option<bool>` and caches only `Some`; `Not`, `Node`,
`And`, `Or`, `Xone` and `Qualified` use three-valued logic and emit nothing on
unknown. `fail_with` dedupes (~:1434-1443), so count unknowns, not failures.
`Fail::TooMany` is not a failure.

**Blocked by:** 04. **Status:** ready-for-agent

Files: **`src/shacl/validate.rs`**, `src/shacl/validate/tests.rs`, `src/shacl/sparql.rs` (if the failure mapping needs it).

- [ ] `src/shacl/validate/tests.rs` beside `malformed_and_forbidden_queries_are_failures`: `ex:S sh:targetNode ex:x ; sh:not ex:I . ex:I sh:sparql [ sh:select "SELECT $this ?failure WHERE { BIND(true AS ?failure) }" ]` gives 0 results and 1 failure; the same with a query error, a bad path and a bad `sh:pattern`; a second shape reusing `ex:I` is not answered from a cached "conforms".
- [ ] The W3C SHACL suite stays green.
- [ ] fmt, clippy, lib unit tests, the SHACL integration tests, `test/shacl-validate.test.mjs`.
