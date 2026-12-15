# 15: The VS Code and JetBrains manifests follow the table

**What to build:** `B2/T8/b2-T8-18`. Both graph menu entries of the VS Code
extension list the formats by hand (`editors/vscode/package.json` ~:433 and
~:440) and leave out OWL Functional syntax: an `.ofn` document has no
"Show graph" entry in the editor title or in the Explorer. Add `ofn` to both
`when` clauses. Then hold the manifests to the fixture of ticket 12 so the
next format cannot be left out:

- `editors/vscode/test/manifest.test.mjs`: for every RDF, ontology and
  SPARQL row of `data/file-kinds.json`, the extension is in `RDF_GLOB`
  (`editors/vscode/src/client.ts` ~:18), has a contributed language or a
  selector pattern, and is in both graph menus.
- `test/file-kinds.test.mjs` (new, plain Node): the same rows are in the
  `fileNamePatternMapping` patterns of
  `editors/jetbrains/src/main/resources/META-INF/plugin.xml` (~:59-66), with
  the fixture's `languageId`.

**Blocked by:** 12 (the fixture). **Status:** todo. **Size:** S (two
manifest lines; the tests are about 60 lines).

Files: `editors/vscode/package.json` (~:433, ~:440 only), `editors/vscode/test/manifest.test.mjs` (new tests at the end), `test/file-kinds.test.mjs` (new).

- [ ] Red first: `editors/vscode/test/manifest.test.mjs`, "every format the server reads has both graph menu entries", beside ".ofn files are OWL Functional syntax: a language of the extension, read and watched, served…" (~:149). Fails on `main` before the fix (`ofn` is in neither). Repro: `$SP/audit3/repro/b2-T8/grammar.mjs`.
- [ ] Class test: "the manifest, the glob and the selectors cover every row of the file-kind table" in the same file, and "the JetBrains plugin maps every row of the file-kind table" in `test/file-kinds.test.mjs`. A row added to the fixture alone makes both fail (the implementer shows it once with a made-up row).
- [ ] `(cd editors/vscode && timeout 120 node --test test/*.test.mjs)`, `timeout 120 node --test test/file-kinds.test.mjs`.
