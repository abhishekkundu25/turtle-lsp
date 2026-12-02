# 07: Line-based syntaxes keep IRIs as written; bad escapes are reported

**What to build:** spec pattern 5. A1-1: in `resolve_iri`
(`src/syntax/parser.rs` ~:1867-1882), for a line-based syntax an absolute IRI
takes the `has_scheme` arm without the dot-segment condition, so it is
validated and kept as written; relative IRIs keep resolving. A1-5: on an
expansion cache miss whose local name holds `\` (~:1826-1832), run
`oxiri::Iri::parse`; a failure gives the warning the `<…>` path gives and is
not cached.

**Blocked by:** none. **Status:** ready-for-agent

Files: **`src/syntax/parser.rs`** (`resolve_iri` and the pname expansion only; not `string_value`, which ticket 08 moves), **`src/syntax/parser/tests.rs`** (new tests only), **`src/analysis.rs`** (a test beside `every_line_based_and_trig_syntax_reads_the_uri_as_base` only).

- [ ] `src/analysis.rs` test: `file:///w/a.nt` with `<http://e/a/../b> <urn:p> "x" .` keeps `http://e/a/../b`; also `/./`.
- [ ] `src/syntax/parser/tests.rs`: `ex:a\%` gives a warning, twice in a file gives two.
- [ ] fmt, clippy, lib unit tests, `cargo test --test chaos` (default seed).
