# Triage: A1 Syntax & Analysis (`e45b2821`)

| ID | verdict | verified | corrected severity | one-line reason | effort |
|---|---|---|---|---|---|
| A1-1 | MUST | yes | medium | N-Triples/N-Quads absolute IRIs with dot segments are normalized via document base, merging distinct IRIs and diverging from `syntax::parse`. | S |
| A1-2 | SHOULD | yes | low | Real boundary bug in `Analysis::ref_at` (inclusive `Span::contains` picks ending ref over starting ref), rare in practice, 3-line fix. | S |
| A1-3 | SHOULD | yes | low | Real (duplicate of A3-1), rare because it requires a prefix redeclared later in the file; cheap fix using existing `Scope::at(a, offset)`. | S |
| A1-4 | SHOULD | yes | low | Real omission in `rdf_literal` dropping the unresolved flag; secondary impact (document already has an undeclared-prefix error), cheap S fix (not M). | S |
| A1-5 | SHOULD | yes | low | Real IRI-validation gap when local-name unescaping creates invalid IRIs (e.g. `ex:a\%`); rare, cheap S fix when gated on escapes/cache misses. | S |
| A1-6 | SHOULD | yes | low | Real N-Triples/N-Quads line-check bug (`statement_restriction` checks only `\n`), rare (lone CR only; LF/CRLF work), 1-line fix. | S |
| A1-7 | SKIP | yes | low | Contrived edge case (Turtle file named `.rdf`/`.owl` with no prologue starting with `<?...>`), and `sniff.rs` intentionally treats initial `<?` as XML. | S |
| A1-8 | SKIP | yes | low | Known, already-measured trade-off (`src/workspace/tests.rs:2289-2303`: 4.3 ms/keystroke on 2.4 MB file); too small a gain for a large, risky rewrite. | L |
| A1-9 | MUST | yes | medium | `MAX_INDENT_SCAN` bailout runs before the loop, disabling incremental splice for every edit after statement 64 of any TriG graph block. | S |
| A1-10 | SHOULD | yes | low | Real loop-order bug in `LineStarts::offset` scanning full ASCII lines per UTF-16 edit; mainly affects very long/minified lines, trivial 2-line fix. | S |
| A1-11 | SKIP | yes | low | By design (`src/syntax/iri.rs:4-7` uses a global append-only interner for lock-free `Copy` handles); reclaiming strings needs a pervasive rewrite. | L |
| A1-12 | SKIP | yes | low | Lone-CR (classic Mac OS 9) files only (LF/CRLF work), keeps the comment, and is explicitly tested/preserved behavior (`src/layout/doc.rs:392`). | S |

## MUST FIX

### A1-1: N-Triples and N-Quads normalize dot segments in absolute IRIs
- **Problem**: `Analysis::with_lines` passes the document URI as a base to `parse_with_base` for all Turtle-family syntaxes, so N-Triples and N-Quads IRIs containing `/.` or `:.` run through RFC 3986 resolution and lose dot segments. That silently merges distinct RDF IRIs and makes document analysis disagree with `syntax::parse(..., None)`.
- **Evidence**: `src/analysis.rs:235-239`, `src/syntax/parser.rs:192`, `src/syntax/parser.rs:1856-1882`.
- **Fix**: In `P::resolve_iri` (`src/syntax/parser.rs:1867`), bypass base resolution when `self.out.syntax.is_line_based()` (taking the validate-only `None` path) so both full parses and splices preserve exact unescaped IRI spellings while still warning on invalid IRIs.

### A1-9: TriG graph blocks with over 64 statements always fall back to a full parse
- **Problem**: `state_at` rejects a splice whenever more than `MAX_INDENT_SCAN` (64) statements precede the edit inside a TriG graph block, before checking whether the block's first statements already determine `graph_indent`. Any edit past statement 64 in a normal multi-line TriG block therefore pays a full parse on every keystroke.
- **Evidence**: `src/syntax/splice.rs:49`, `src/syntax/splice.rs:937-950`.
- **Fix**: Scan up to `before.len().min(MAX_INDENT_SCAN)` statements from `g.statements.start` first, breaking on the first `Some(indent)`, and return `Err(Fallback::Unsure)` only if `indent.is_none() && before.len() > MAX_INDENT_SCAN`.
