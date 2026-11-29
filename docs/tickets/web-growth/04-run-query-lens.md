# 04: Editor: "▶ Run query" lens

**What to build:** spec "Run query lens" and stories 78–81. The Editor keeps the server's Run query lens and maps its command to the query pane's run with the pane's Inferred choice, the same action as the Run button and Ctrl/Cmd+Enter. Updates get no lens. The filter that dropped the lens goes.

**Blocked by:** none. **Status:** ready

- [ ] `web/test/editor-query.test.mjs`: a `.rq` shows "▶ Run query"; clicking it opens the results with the same rows the Run button gives; a `.ru` shows no Run query lens; the "N references" lenses still show.
- [ ] `node web/build.mjs`, `web/test/editor-query.test.mjs`, `web/test/editor.test.mjs`.
