# 14: The Toolbox SHACL tab says "Incomplete", not "conforms", when a shape was not checked

**What to build:** spec decision 14. Finding: `B2/T10/b2-T10-1` (high).
The browser Toolbox counts only `shacl-violation` for its SHACL tab
(`web/app/app.js`, `shaclOf` ~:355, `counts` ~:358-366, `renderTabs`
~:379-391, `renderTool` ~:532-551). When validation skipped a broken path
or failed, the tab prints "The data conforms to the shapes." with a green
check. The engine already reports the four codes
(`shacl-invalid-path`, `shacl-failure`, `shacl-sparql-timeout`,
`shacl-skipped`; `src/features/shacl_validate.rs` ~:54-60); the page reads
them: with any of them and no violation the tab says "Incomplete: N
shape(s) could not be checked", lists them, and the badge is not the
check mark. The status rule is one exported function, so that the test
and the page use the same one. No Rust change.

**Blocked by:** none. Builds on PR 02 (its tickets 09 and 10 edit
`app.js`; line numbers move). **Status:** done. **Size:** S.

Files: `web/app/app.js` (~:355-391, ~:523-551), `web/test/browser.test.mjs`, `web/test/engine.test.mjs`.

- [ ] Red first: `web/test/browser.test.mjs`, "the SHACL tab says validation is incomplete when a shape could not be checked" beside "the SHACL tab follows the shapes in the input": `<urn:S> a sh:NodeShape; sh:targetNode <urn:s>; sh:property [ sh:path "bad"; sh:minCount 1 ] .`: no "The data conforms to the shapes.", an "Incomplete" line that names `shacl-invalid-path`, a badge that is not the check mark. Fails on the base (conforms, green check).
- [ ] Class test: the same test as a table over the codes a page test can reach (invalid path; `shacl-failure` from `sh:pattern "("`), and `web/test/engine.test.mjs` with `{"shacl":{"maxTriples":1}}` for `shacl-skipped`: for every code of the engine's list the status function answers "incomplete".
- [ ] A violation plus an incomplete shape shows both; conforming input still shows the conformance line.
- [ ] `node web/build.mjs && timeout 120 node --test --test-timeout=60000 web/test/browser.test.mjs web/test/engine.test.mjs`.
