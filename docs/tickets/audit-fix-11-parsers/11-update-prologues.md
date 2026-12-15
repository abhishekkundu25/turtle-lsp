# 11: A bad `PREFIX` or `BASE` after an update separator is an error

**What to build:** spec decision 11. Finding: `A1/A1/A1-03`. In a SPARQL
Update, the prologue of each later operation is blanked before the parse
and its prefixes are bound by hand
(`src/sparql/diagnostics.rs`, `diagnostics` ~:85-128); a namespace that
does not resolve gets a placeholder (~:118-124) and no error. So
`INSERT DATA {…} ; PREFIX e: <http://example.org/%ZZ> INSERT DATA {…}`
passes `check`, while the same `PREFIX` in the first prologue is an
error. A later `BASE` that does not resolve is the same case (not in the
audit row): `prologue` (`src/sparql/structure.rs` ~:707-775) ignores it.
The blanked loop reports each prologue entry whose IRI did not resolve,
at the IRI, with the message the parser gives for the first prologue; the
placeholder stays, so that uses do not also report "prefix not found".
`BaseDecl` gets a validity flag that `prologue` sets.

**Blocked by:** 08 (lock: `diagnostics`). **Status:** todo. **Size:** S
(about 20 lines).

Files: **`src/sparql/diagnostics.rs`** (~:85-128), `src/sparql/structure.rs` (`prologue` ~:707-775, `BaseDecl`), **`src/sparql/tests.rs`**.

- [ ] Red first: `an_invalid_namespace_after_an_update_separator_is_an_error` in `src/sparql/tests.rs` beside `declarations_between_many_update_operations`: the input above gives one `syntax` diagnostic on `<http://example.org/%ZZ>`; the twin with `BASE <http://example.org/%ZZ>` gives one on the base IRI. Fails on the base (no diagnostic).
- [ ] Class test: `a_later_prologue_is_checked_as_a_first_one`: for a table of prologues Q (good and bad prefixes and bases), the diagnostics of `P ; Q …` on Q equal those of `Q …` alone, moved by the offset.
- [ ] `sparql::format` still refuses nothing new for a document with no errors (its own blanked loop, `src/sparql/format.rs` ~:173-197, runs only then).
- [ ] fmt, clippy, lib unit tests, `cargo test --test w3c_sparql`, `test/sparql.test.mjs`.
