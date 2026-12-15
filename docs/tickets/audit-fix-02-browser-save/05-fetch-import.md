# 05: A fetched import is valid in its syntax and keeps its base

**What to build:** spec part 2 (B2/T10/b2-T10-9, B2/T10/b2-T10-10). The
fetch quick fix writes the answer into `imports/<host>/<name>.<ext>` under
a two-line header (`web/app/editor.js` ~:881):

```
# Fetched from <iri> on 2026-12-16.
<iri> a <http://www.w3.org/2002/07/owl#Ontology> .
```

- b2-T10-9: the header is Turtle. For `application/n-triples` and
  `application/n-quads` (`FETCHED`, ~:849) the `a` is a syntax error in a
  file that was valid. Write the predicate as
  `<http://www.w3.org/1999/02/22-rdf-syntax-ns#type>`: one line that is
  valid in all four syntaxes.
- b2-T10-10: a relative IRI in a fetched Turtle or TriG document
  (`<#Thing>`) resolves against the file's place in the page
  (`file:///work/imports/…`), not against the address it came from. For
  `.ttl` and `.trig`, write `@base <url> .` before the header's triple,
  where `url` is the answer's final address (`r.url`, after redirects;
  the IRI asked for when the browser gives none), checked with the test
  that already guards the IRI (~:856, nothing that ends the brackets).
  N-Triples and N-Quads have no relative IRIs and get no base.

**Blocked by:** 03 (same file, lane order). **Status:** todo. **Size:** S
(about 10 source lines).

Files: **`web/app/editor.js`** (`fetchImport` only), `web/test/editor.test.mjs`.

- [ ] Red, b2-T10-9: `web/test/editor.test.mjs`, "a fetched import is
  valid in the syntax of its content type", beside `the fetch quick
  fix loads an unresolved import into the workspace` (~:1099), with its
  local answer: for each of the four content types, the fetched file has
  no syntax problem. Fails on `main` for N-Triples and N-Quads
  (`N-Triples does not allow 'a'`).
- [ ] Red, b2-T10-10: in the same file, "a fetched import keeps the base
  it was fetched from": the answer `<#Thing> <urn:p> <urn:o> .` as
  `text/turtle` from `…/vocab.ttl`; the query `SELECT ?s WHERE { ?s
  <urn:p> <urn:o> }` in the query pane, Inferred off, returns
  `<…/vocab.ttl#Thing>`. Fails on `main`
  (`<file:///work/imports/example.org/vocab.ttl#Thing>`). The same for
  TriG.
- [ ] The import is still found: the `unresolved import` diagnostic of
  the importing file goes away, as in the test at ~:1099.
- [ ] `a fetch that fails or returns another format says why and adds
  nothing` (~:1118) passes unchanged.
- [ ] `node web/build.mjs`, then `web/test/editor.test.mjs` alone under `timeout 120`. No test reaches the internet.
