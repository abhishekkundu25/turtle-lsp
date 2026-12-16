# 13: The "more problems" note takes the severity of what it hides

**What to build:** spec decision 13. Finding: `B2/T5/b2-T5-6`. The editor
and the browser show at most 1,000 syntax findings; `syntax_errors`
(`src/features/diagnostics.rs` ~:574-624) counts errors and warnings
together and always adds an ERROR "More than 1000 syntax errors; the rest
are not shown". A document with 1,001 warnings gains an error. The note
takes the most severe severity among the hidden findings and says how many
are hidden.

**Blocked by:** none. **Status:** done. **Size:** S.

Files: **`src/features/diagnostics.rs`** (`syntax_errors` ~:574-624 and its tests ~:1061, ~:1105), `src/owx/mod.rs` (the pinned text in `the_editor_caps_the_errors_under_their_code`), `test/lsp.test.mjs` (~:97).

- [ ] Red first: `test/lsp.test.mjs`, "a document with only warnings past the cap gets a warning note": an OWL Functional document with `AnnotationAssertion(rdfs:label :A "x"^^rdf:PlainLiteral)` 1,001 times: 1,000 warnings and one note of severity warning that says 1 is not shown. Fails on the base (the note is an error).
- [ ] Class test in `src/features/diagnostics.rs` tests beside `the_editor_shows_the_first_syntax_errors_and_one_note`: a table over Turtle, OWL Functional and OWL/XML and four mixes (all errors, all warnings, errors then warnings, warnings then errors): the note's severity is the most severe hidden one, and shown plus hidden is the total.
- [ ] The three pinned texts are updated in this ticket; `check` (no cap) is unchanged.
- [ ] fmt, clippy, lib unit tests, `test/lsp.test.mjs`, `web/test/engine.test.mjs`.
