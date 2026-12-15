# 12: A label or comment is shown as text, not run as Markdown

**What to build:** spec decision 12. Finding: `A1/S8/S8-8`. Hover and the
documentation of a completion item write `rdfs:label` and `rdfs:comment`
values straight into Markdown (`describe_iri`,
`src/features/hover.rs` ~:333-340). A comment with `*`, `_`, `#`, a link
or an HTML tag is rendered as markup: emphasis, a heading, a clickable
`[x](command:…)` link. One private function escapes the characters that
start a Markdown construct (`` \ ` * _ [ ] < > # | ~ ! `` and a list
marker at the start of a line); it is applied to the label line and the
comment. The term's own spelling in the first line (`**ex:A**`) is not
escaped (it is not free text, and tests pin it). SPARQL hover and
completion documentation call the same function, so they are fixed too.

**Blocked by:** none. Builds on PR 07 (ticket 05 edits ~:258-269) and
PR 04 (ticket 10, plain-text documentation, and ticket 20 edit the file).
**Status:** todo. **Size:** S (about 12 lines).

Files: `src/features/hover.rs` (~:333-340 and a helper), `test/display.test.mjs`.

- [ ] Red first: `test/display.test.mjs`, "a label and a comment are shown as written": a class with `rdfs:label "A](http://evil) <img src=x>"` and `rdfs:comment "a_b_c *x*\n\n# h\n[l](command:x)"`: the hover's Markdown, rendered by a CommonMark renderer (`markdown-it`, a development dependency of the VS Code extension; if it cannot be loaded from the test, the test asserts the escaped characters instead), gives back the two texts as plain text, with no link, no image and no heading. Fails on the base.
- [ ] Class test: `labels_and_comments_are_text_not_markdown` in `src/features/hover.rs` tests beside `hover_says_an_own_deprecated_term_is_deprecated`: a table with one row per CommonMark special character and per line-start marker: the character is escaped, and plain sentences ("Assets fill positions.") are unchanged.
- [ ] The comment assertions of `test/project.test.mjs`, `test/nquads.test.mjs`, `test/ofn-completion.test.mjs` and `test/owx-completion.test.mjs` pass unchanged.
- [ ] fmt, clippy, lib unit tests, `test/display.test.mjs`, `test/project.test.mjs`.
