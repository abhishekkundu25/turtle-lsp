# 19: Renaming a shared prefix renames every use it governs

**What to build:** spec pattern 2 (A3-2, A6-12), after 10. Renaming a
`prefixes.ttl` prefix finds the binding at the cursor (the cursor's file owns
it only when the binding there is its own declaration, `navigation.rs`
~:603-611); in each dependent Turtle file it renames the uses that binding
governs up to that file's first local redeclaration (not skipping the file,
~:623; uses inside recovered statements included, ~:628); in queries whose
`prefixes.ttl` is the source, it renames the refs with `PrefixSource::External`
(`src/ide/navigation.rs` ~:248-273, `src/sparql/features/rename.rs` and its
wrapper in `src/sparql/features/mod.rs` ~:240). Collisions are checked over all
affected scopes first. A6-12: a SPARQL rename filters on `Declared(_)`
(`rename.rs` ~:216). The refusal when the rename starts in the query stays.

**Blocked by:** 10. **Status:** ready-for-agent

Files: **`src/features/navigation.rs`**, **`src/ide/navigation.rs`** (the rename hunk only), `src/sparql/features/rename.rs`, `src/sparql/features/mod.rs`, `test/prefix-rename.test.mjs`.

- [ ] `test/prefix-rename.test.mjs` beside "after a shared rename no file has an undeclared prefix": add `q.rq` with `SELECT * WHERE { ?s ex:p ?o }` and `b.ttl` with `ex:s ex:p ex:o .\n@prefix ex: <urn:local:> .`: both renamed up to the redeclaration, the redeclared uses kept.
- [ ] `src/ide/navigation.rs` test (~:655) still pins the refusal from the query.
- [ ] fmt, clippy, lib unit tests, `test/prefix-rename.test.mjs`, `test/project.test.mjs`.
