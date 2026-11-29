# 08: Editor: query results export

**What to build:** spec story 38. The Editor's query results pane gets Copy and a Download menu (CSV, TSV, SPARQL JSON for SELECT; JSON for ASK; Turtle for CONSTRUCT and DESCRIBE), using the engine's export formats from 01.

**Blocked by:** 01, 04. **Status:** ready

- [ ] `web/test/editor-query.test.mjs`: each download for a SELECT, an ASK and a CONSTRUCT has the CLI's bytes; Copy puts the selected format on the clipboard.
- [ ] `node web/build.mjs`, `web/test/editor-query.test.mjs`.
