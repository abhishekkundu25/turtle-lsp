The parser records source spans alongside RDF terms, so the editor and checker can use the same parse. The most serious errors affect valid documents. Two rename paths can change the wrong resource, and the N-Triples reader can merge distinct IRIs. Statement splicing limits the grammar work for an edit, but copying the old parse and rebuilding the document indexes still cost time in proportion to document size.

Static review of `e45b2821`. Examples below follow the code paths by inspection. The timing figures in A1-8 come from an existing repository measurement. This checkout has a single diagnostics composer at `src/diagnose.rs`.

### A1-1. An absolute IRI changes identity in N-Triples and N-Quads

Bug | high severity | high confidence | effort S

Location — `src/analysis.rs:235`, `src/syntax/parser.rs:1856`, `src/syntax/parser.rs:1876`, `src/syntax/parser/tests.rs:794`

The analysis supplies a document base for all four Turtle-family formats. An absolute IRI with a dot segment takes the base-resolution path. For example, read these two lines in a file named `data.nt`.

~~~nt
<http://example.org/a/../b> <urn:p> "first" .
<http://example.org/b> <urn:p> "second" .
~~~

The first subject resolves to the second subject. The Turtle test at the cited location confirms this behavior of the shared resolver. N-Triples spells out absolute RDF IRIs, whose identity depends on their string value. A graph built from this file should have two distinct subjects. The public parse entry point without a base also keeps both spellings, so the graph depends on how the reader was called.

Suggested fix — Validate and unescape absolute IRIs in the line-based formats while preserving their spelling. Check both formats through document analysis with a file URI.

### A1-2. Rename selects the preceding IRI at a shared token boundary

Bug | high severity | high confidence | effort S

Location — `src/analysis.rs:468`, `src/syntax/mod.rs:236`, `src/features/navigation.rs:47`, `src/features/navigation.rs:594`

In the valid Turtle statement `<urn:s><urn:p><urn:o>.`, place the cursor on the opening angle bracket of `<urn:p>`. That byte is the exclusive end of the subject and the start of the predicate. The partition skips only references ending *before* the offset. The inclusive containment check then selects the subject first. A rename at that position targets occurrences of `urn:s` across the workspace. The expected target is `urn:p`.

Suggested fix — Prefer a reference containing the byte in its half-open range. Use an end-of-token cursor fallback only when no reference covers the byte. Test the target and the returned workspace edits.

### A1-3. Rename reads a prefix declaration that follows the cursor

Bug | high severity | high confidence | effort S

Location — `src/analysis.rs:460`, `src/features/navigation/jsonld.rs:113`, `src/features/navigation.rs:690`, `src/features/navigation.rs:715`, `src/features/navigation.rs:743`

~~~turtle
@prefix ex: <http://example.org/first/> .
<urn:old> <urn:p> <urn:o> .
@prefix ex: <http://example.org/second/> .
~~~

Rename the subject on line two to `ex:new`. The rename planner receives the map from the end of the document and expands the name to `http://example.org/second/new`. The declaration in scope at the cursor gives `http://example.org/first/new`. The planner subsequently renders each use with its local scope, but the destination IRI is already wrong.

Suggested fix — Add a position-aware prefix lookup to analysis. Start with external prefixes and apply declarations ending at or before the requested offset. Use it when interpreting the new name, as the edit writer already does when spelling each replacement.

### A1-4. A literal with an undeclared datatype prefix enters the graph

Bug | medium severity | high confidence | effort M

Location — `src/syntax/parser.rs:1393`, `src/syntax/parser.rs:1498`, `src/syntax/parser.rs:1787`, `src/syntax/mod.rs:388`, `src/rdf/graph.rs:306`

With no prefix declarations, compare `<urn:s> <urn:p> "x"^^missing:T .` with `<urn:s> <urn:p> "x"^^<missing:T> .`. The first datatype is an undeclared prefixed name. The second is an explicit absolute IRI. The first produces an unresolved prefix use, but the datatype parser discards the resolution flag and the literal path returns a resolved object. Both triples therefore pass the graph's filter with the same datatype. Only the second should pass.

Suggested fix — Return the datatype's resolution flag with the literal and propagate it through ordinary objects and nested triple terms. Check the graph as well as the diagnostic.

### A1-5. Prefixed names can introduce invalid IRIs without an IRI diagnostic

Bug | medium severity | high confidence | effort S

Location — `src/syntax/lexer.rs:124`, `src/syntax/lexer.rs:482`, `src/syntax/parser.rs:1826`, `src/syntax/parser.rs:1870`

After `@prefix ex: <http://example.org/> .`, the object in `ex:s ex:p ex:a\% .` has a permitted local-name escape. Removing the backslash produces `http://example.org/a%`, whose percent sign lacks two hex digits. The parser interns and caches this as a resolved IRI without validating the expansion. Writing the same IRI between angle brackets reaches the IRI validator and produces a warning.

Suggested fix — Check the expanded IRI when concatenation or local-name unescaping can produce an invalid one. Cache the validation outcome with the expansion so repeated occurrences get consistent diagnostics.

### A1-6. A carriage return gives the wrong N-Triples and N-Quads line diagnostics

Bug | medium severity | high confidence | effort S

Location — `src/syntax/parser.rs:559`, `src/syntax/parser.rs:1089`, `src/syntax/lexer.rs:175`, `src/analysis.rs:731`

The line restriction looks only for LF. Two complete N-Triples statements separated by one CR produce a false “one triple per line” error on the second statement. Conversely, putting a CR between a subject and its predicate splits a statement across two lines and the restriction accepts it. N-Quads uses the same check. Both the lexer and the editor line index already recognize CR.

Suggested fix — Recognize either CR or LF when testing whether a span contains a line break. Cover both directions of the error in both formats.

### A1-7. A query-only relative IRI can send a Turtle document to the XML reader

Bug | medium severity | high confidence | effort S

Location — `src/syntax/sniff.rs:37`, `src/syntax/sniff.rs:104`, `src/syntax/sniff.rs:228`, `src/syntax/mod.rs:153`

A file named `example.rdf` containing `<?rev=1> <urn:p> <urn:o> .` is valid Turtle. Its subject is a query reference relative to the document URI. The detector treats every initial `<?` as XML before looking for a Turtle statement. The text has no processing-instruction terminator and no XML document element, but the detector returns RDF/XML and the editor sends the text to the wrong parser.

Suggested fix — Distinguish a processing instruction from a complete IRI reference followed by a predicate and object. Test against an XML declaration and a processing instruction before an XML root.

### A1-8. Each successful statement splice still copies and indexes the whole document

Performance | medium severity | high confidence | effort L

Location — `src/analysis.rs:271`, `src/analysis.rs:289`, `src/analysis.rs:341`, `src/analysis.rs:352`, `src/workspace/tests.rs:2291`

On an analyzed document with retained tokens, one local edit deep-clones the parse and copies the token vector before splicing. The new analysis then visits every reference and triple to rebuild its maps. Unchanged boxed literals also incur allocations during the clone. The repository records about 1.4 ms rebuilding maps and 0.6 ms copying the old parse on its 17,200-item typing fixture, compared with 0.13 ms in the splice itself. These are historical measurements for that fixture.

Suggested fix — Start with the measured larger cost. Use the splice window to update the affected index entries, with explicit handling for shifted spans and triple indices. Share unchanged parse storage between snapshots where the copy still dominates.

### A1-9. Editing late in an ordinary TriG block forces a full parse

Performance | medium severity | high confidence | effort S

Location — `src/syntax/splice.rs:49`, `src/syntax/splice.rs:937`, `src/syntax/splice.rs:942`, `src/workspace/document.rs:244`

The splice needs the indentation of the first statement that starts on its own line. If more than 64 statements precede the window within the block, it returns a fallback before inspecting any of them. In a 1,000-statement graph with one indented statement per line, editing a literal near the end triggers a full parse even though the first statement determines the indentation immediately.

Suggested fix — Inspect up to 64 preceding statements starting at the block's first statement. Fall back only if that search exhausts its budget without finding the indentation and more statements remain. A parse-path assertion can verify the fix without a timing test.

### A1-10. UTF-16 edit positions scan the entire remainder of ASCII lines

Performance | medium severity | high confidence | effort S

Location — `src/analysis.rs:871`, `src/analysis.rs:884`, `src/workspace.rs:491`

The edit converter skips an ASCII character before checking whether its byte offset has reached the requested column. On an all-ASCII line it walks to the end even when the requested column is zero. A one-character insertion near the start of a one-million-byte line therefore causes about two million character-loop iterations for its two endpoints, before text replacement or parsing.

Suggested fix — Check the target offset before the ASCII fast path. Verify the visited byte count for a short edit near the start of a long line and retain the existing surrogate-pair boundary checks.

### A1-11. Closing documents cannot release their unique IRI strings

Performance | medium severity | high confidence | effort L

Location — `src/syntax/iri.rs:41`, `src/syntax/iri.rs:82`, `src/syntax/iri.rs:99`, `src/syntax/parser.rs:1803`

The process-wide interner keeps a permanent slot and hash entry for every distinct string. Its string storage uses leaked allocations. Opening successive generated exports with distinct resource identifiers grows retained memory even after all the documents close. One million distinct 80-byte names account for at least 80 MB of string payload across the session, plus slots, hash entries and chunk slack. This is a storage calculation, independent of allocator behavior.

Suggested fix — Give dynamically interned terms an owner whose lifetime covers the analyses and workers using them. A workspace-owned interner can reclaim terms at workspace teardown. Reclaiming terms after individual document closes also requires live-handle tracking or generations.

### A1-12. Turtle formatting moves a standalone comment after the preceding statement

Bug | low severity | high confidence | effort S

Location — `src/layout/doc.rs:49`, `src/layout/doc.rs:129`, `src/layout/doc.rs:204`, `src/layout/doc.rs:392`

In a CR-only Turtle file, put a comment on its own line between two complete statements. The lexer ends the comment at CR, but the layout code tests only for LF when attaching it. The formatter writes the comment after the preceding dot on the same line. The test at line 392 explicitly expects this attachment. The same layout helper also misses blank lines separated by two lone CR characters.

Suggested fix — Count CR, LF and CRLF as logical line endings when attaching comments and detecting blank lines. Check the formatted output for all three spellings.
