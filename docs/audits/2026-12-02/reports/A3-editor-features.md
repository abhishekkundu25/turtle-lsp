The RDF editor features share document indexes and position conversion, and the Turtle formatter reparses its output to check the resulting quads. The largest correctness gaps are in edit planning. Several writers lose the binding, source spelling, or document state that identified the original target. Range highlighting and two rename planners also repeat work that grows with the file outside the requested range. This assessment is based on static inspection of main at e45b2821, version 0.21.3. The scenarios and operation counts below are derived from source.

## High severity

### A3-1. A term rename resolves the new name against the last prefix declaration

Bug · high severity · high confidence · effort S  
Location — src/features/navigation.rs:710, src/features/navigation/jsonld.rs:113, src/analysis.rs:460

**Problem and evidence.** Declare `p:` as `<http://one/>`, write `p:s p:link p:old .`, then redeclare `p:` as `<http://two/>`. Rename the local part of the earlier `p:old` to `p:new`. The planner expands the input to `http://two/new` and propagates that IRI across the workspace. At the cursor the requested name means `http://one/new`. The offset reaches `prefixes_at`, but Turtle takes its bindings from the end-of-document map.

**Suggested fix.** Resolve Turtle and TriG rename input through `Scope::at(a, offset)`. For JSON-LD, give the active context precedence over external bindings.

### A3-2. Renaming a shared prefix leaves dependent files with unresolved names

Bug · high severity · high confidence · effort M  
Location — src/features/navigation.rs:606, src/features/navigation.rs:623, src/features/navigation.rs:669, src/ide/navigation.rs:248, src/ide/navigation.rs:270

**Problem and evidence.** Give `prefixes.ttl` the declaration `@prefix ex: <urn:shared:> .`. Put `ex:s ex:p ex:o .` before `@prefix ex: <urn:local:> .` in a sibling Turtle file. Rename the shared declaration to `shared`. The planner skips the whole sibling because it declares `ex` somewhere. Its earlier triple loses all three bindings. A sibling query such as `SELECT * WHERE { ?s ex:p ?o }` also loses its binding. The session adds SPARQL edits only for term renames. The query’s dependency on this file is established in `test/sparql.test.mjs:204`. Starting the rename on an inherited use before a local declaration can instead change the later local declaration and leave the selected use untouched.

**Suggested fix.** Identify the declaration selected at the cursor. Collect RDF and SPARQL uses supplied by that declaration, up to each local redefinition, and check collisions over those scopes before returning any edits.

### A3-3. A stale removal diagnostic can delete a current triple

Bug · high severity · high confidence · effort M  
Location — src/features/quickfix.rs:307, src/features/quickfix.rs:370, src/features/quickfix.rs:551, src/analysis.rs:828

**Problem and evidence.** The editor receives an unused-prefix diagnostic for a line containing `@prefix p: <urn:p:> .`. Replace that line with `<urn:s> <urn:p> 1 .` before requesting actions with the previous diagnostic. The fixer accepts the old source, code and range. Position conversion clamps its end to the shorter current line. The removal edit now deletes an entire valid triple. The expected response is to withdraw the obsolete fix.

**Suggested fix.** Match the diagnostic against the current declaration and its current diagnostic before returning a removal. Apply the same freshness check to replacements that take text from diagnostic data.

### A3-4. JSON-LD editor features treat decoded prefix lengths as source byte lengths

Bug · high severity · high confidence · effort M  
Location — src/features/navigation/jsonld.rs:44, src/features/navigation/jsonld.rs:59, src/features/inlay.rs:49, src/jsonld/expand.rs:338, src/jsonld/expand.rs:634, src/jsonld/source.rs:383

**Problem and evidence.** Given context `{"ex":"http://example.org/"}`, the JSON property spelling `"\u0065x:p"` has decoded prefix `ex` and source prefix `\u0065x`. Prefix references and highlights take two source bytes and select only `\u`. An inlay hint takes its local name from the fourth source byte instead of after the colon. With a multibyte source character at the computed split, its unchecked string slice can panic, which loses the hint response.

**Suggested fix.** Map the decoded colon to source boundaries while reading the JSON string. Store source spans for the prefix and local name and use them for navigation and hints. Validate the slice when consuming a span.

### A3-5. Resolving an old Extract prefix action can insert Turtle into JSON-LD

Bug · high severity · high confidence · effort S  
Location — src/features/refactor.rs:31, src/features/refactor.rs:137, src/features/refactor.rs:314, src/features/mod.rs:32, src/ide/edit.rs:96

**Problem and evidence.** Request a lazy Extract prefix action on an absolute IRI in a Turtle-formatted `.owl` file. Replace the document with the JSON-LD object `{}` and resolve the outstanding action. Its URI still names an RDF document. The resolver accepts JSON-LD through `writes`, sees the old prefix name and namespace are free, and `extract_edits` emits an `@prefix` declaration even with zero matching references. Applying the edit makes the JSON invalid.

**Suggested fix.** Use `Syntax::has_prefixes()` for both offering and resolving these actions. On resolution, require at least one eligible reference before building a declaration edit.

### A3-6. Trim label can edit JSON-LD index metadata instead of the label

Bug · high severity · high confidence · effort M  
Location — src/features/curation.rs:648, src/features/curation.rs:703, src/features/quickfix.rs:394, src/jsonld/expand.rs:1219, src/jsonld/to_rdf.rs:366

**Problem and evidence.** Give `rdfs:label` the value object `{"@index":" Pump ","@value":" Pump "}`. The object span covers both strings. The fixer selects the first top-level string following a colon with the decoded label value. It therefore trims `@index` to `"Pump"` and leaves the label and warning intact. The intended edit changes only the `@value` string.

**Suggested fix.** Carry the literal’s value-token span out of expansion, or identify the member whose key expands to `@value` in the active context.

## Medium severity

### A3-7. Organise prefixes drops bindings used in a statement under repair

Bug · medium severity · high confidence · effort S  
Location — src/features/refactor.rs:449, src/features/refactor.rs:464, src/features/diagnostics.rs:670, src/features/diagnostics.rs:983

**Problem and evidence.** The existing diagnostics fixture declares `dct:` on its own line, then contains `.ex:a) dct:title "x" .`. The parser skips the damaged statement. The unused-prefix diagnostic deliberately checks its tokens and preserves `dct:`. Organise prefixes checks for errors only in the declaration block and takes uses only from parsed references. It removes the declaration while the user is repairing the next line.

**Suggested fix.** Share the recovery-aware used-prefix calculation with the diagnostic, or retain all declarations during organisation when recovery makes use information incomplete.

### A3-8. Turtle rename can write a different IRI from the requested absolute IRI

Bug · medium severity · high confidence · effort S  
Location — src/features/navigation.rs:738, src/features/navigation.rs:901, src/features/refactor.rs:268, src/syntax/parser.rs:1865

**Problem and evidence.** In a Turtle document with `@base <http://example.org/> .`, rename a written `<urn:old>` to `<http://example.org/a/../new>`. The target passes absolute IRI validation. Rename emits the bracketed spelling, which the Turtle parser resolves to `http://example.org/new`. These are different RDF term strings. The Expand IRI refactoring already checks for this loss of identity.

**Suggested fix.** Verify that the chosen spelling resolves to the requested term in the occurrence’s scope. Refuse the rename if any occurrence has no preserving spelling.

### A3-9. Go to definition selects an overridden shared prefix declaration

Bug · medium severity · high confidence · effort S  
Location — src/features/navigation.rs:194, src/workspace/prefixes.rs:97

**Problem and evidence.** A shared `prefixes.ttl` declares `ex:` first as `<urn:one:>` and then as `<urn:two:>`. Workspace map construction overwrites the first value. A dependent `ex:a` means `urn:two:a`, but Go to Definition on `ex` selects the first declaration.

**Suggested fix.** Look up the last effective shared declaration, using the same lookup rule for map construction and navigation.

### A3-10. Hover gives a nonexistent project namespace for a JSON-LD prefix

Bug · medium severity · high confidence · effort S  
Location — src/features/hover.rs:72, src/features/hover.rs:79, src/jsonld/mod.rs:29, src/ide/display.rs:45

**Problem and evidence.** Hover over `ex` in the property `"ex:label"` with an inline `@context` binding `ex` to `http://example.org/`. The JSON-LD parser records a compact IRI and leaves the Turtle prefix-use and declaration lists empty. Hover searches these lists, defaults the name to the empty string and, with default settings, displays an empty namespace attributed to project prefixes.

**Suggested fix.** Read compact prefix hover data from the source index and show the context definition and namespace that govern this occurrence.

### A3-11. House-style diagnostics change when the same triples are split across files

Bug · medium severity · high confidence · effort S  
Location — src/features/curation.rs:77, src/features/curation.rs:303, src/features/curation.rs:344, src/analysis.rs:432, src/analysis.rs:445

**Problem and evidence.** With `missing-definition` enabled, declare `ex:C a owl:Class` and give it only `dcterms:description "Details"`. In one file it gets the warning because the check looks for `skos:definition` or `rdfs:comment`. Move the description triple to a second workspace file and the warning disappears because `comment_en` also indexes `dcterms:description`. The same asymmetry applies to `sh:name` and `missing-label`.

**Suggested fix.** Use the same predicate sets for every source and index those facts for cross-file queries.

### A3-12. Type hierarchy loses the kind of an untyped subproperty link

Bug · medium severity · high confidence · effort S  
Location — src/features/hierarchy.rs:49, src/features/hierarchy.rs:61, src/features/hierarchy.rs:207, src/knowledge/read.rs:253

**Problem and evidence.** With `ex:p rdfs:subPropertyOf ex:q .` as the only statement, neither `ex:p` nor `ex:q` is used as a predicate or explicitly typed. Their relationship alone establishes that they are properties. The hierarchy treats the nonempty list of superterms as evidence for a class, then passes the class kind to the parent item. Conversely, an ordinary instance typed `ex:TrainingClass` can appear as a class solely because its type IRI ends with `Class`. Document symbols use the same suffix test at `src/features/symbols.rs:17`.

**Suggested fix.** Use the exact RDF and OWL type IRIs and retain the distinction between subclass and subproperty edges when classifying each endpoint.

### A3-13. Semantic token range requests rebuild document-wide data on scroll

Performance · medium severity · high confidence · effort M  
Location — src/features/semantic.rs:118, src/features/semantic.rs:135, src/features/semantic.rs:142, src/features/semantic.rs:329

**Problem and evidence.** Only the reference loop seeks to the visible range. Every Turtle range request still walks all tokens, declarations and prefix uses, scans all triples for type-object offsets and rebuilds the implied-kind map. In a 100,000-triple schema file, each viewport request can make two 100,000-triple passes in addition to the lexical scans, even when the viewport contains one statement.

**Suggested fix.** Seek into ordered token and prefix spans. Cache the type-object and schema-link information on the document analysis so unchanged text can serve successive ranges.

### A3-14. JSON-LD rename checks every new edit against all earlier edits

Performance · medium severity · high confidence · effort S  
Location — src/features/navigation/jsonld.rs:132, src/features/navigation/jsonld.rs:139, src/features/navigation/jsonld.rs:176

**Problem and evidence.** Each distinct edit appended for one URI scans the growing vector to check for an equal range. Renaming a term with 10,000 distinct use sites in one document makes 49,995,000 unsuccessful range comparisons just for those sites, before including the definition.

**Suggested fix.** Keep a per-document set of previously emitted ranges alongside the ordered edit vector, or sort and deduplicate the completed batch.

### A3-15. OWL/XML rename rescans the XML for every relative occurrence

Performance · medium severity · high confidence · effort M  
Location — src/features/navigation/owl.rs:74, src/features/navigation/owl/owx.rs:109, src/features/navigation/owl/owx.rs:183

**Problem and evidence.** For each relative spelling of the renamed IRI, the writer calls `base_at`. With a root `xml:base`, each call creates a scanner at the start of the file and advances it to that occurrence. For 10,000 evenly distributed matching elements, the scans cross roughly 50 million element positions, before the final verification parse.

**Suggested fix.** Resolve base scopes for the sorted edit spans during one forward XML scan, or store the effective base with written references.

### A3-16. Ontology header diagnostics rescan triples for every ontology

Performance · medium severity · high confidence · effort M  
Location — src/features/curation.rs:49, src/features/curation.rs:364, src/features/curation.rs:397, src/features/curation.rs:425, src/knowledge/facts.rs:143

**Problem and evidence.** With house-style diagnostics enabled, each distinct ontology can trigger three full triple scans to establish that its title, description and licence are missing. In a file declaring 1,000 ontologies among 100,000 triples with all headers absent, that is at least 300 million triple visits for one diagnostic pass. The current document can also appear again in its own descriptions.

**Suggested fix.** Use the per-subject header bits already collected by the knowledge layer, or build a subject-to-header map in one pass per relevant document.

### A3-17. The syntax diagnostic cap turns a warning-only file into an error

Bug · medium severity · high confidence · effort S  
Location — src/features/diagnostics.rs:554, src/features/diagnostics.rs:584, src/syntax/parser.rs:1872

**Problem and evidence.** Use a lexically complete invalid IRI such as `<http://example.org/%ZZ>` in 1,001 otherwise well-formed Turtle statements. The parser reports invalid IRIs as warnings. The default editor cap returns the first 1,000 and adds an error claiming there are more than 1,000 syntax errors. The file gains an error-level problem solely because of the reporting limit.

**Suggested fix.** Set the summary severity to the highest omitted severity and describe the omitted diagnostics accurately.

## Low severity

### A3-18. The N-Quads outline splits one subject by its written spelling

Bug · low severity · high confidence · effort S  
Location — src/features/symbols.rs:188, src/features/symbols.rs:232

**Problem and evidence.** In the same named graph, use `<http://example.org/a>` and `<http://example.org/\u0061>` as subjects of statements with different predicates. They denote the same RDF subject. The graph’s child index keys on the source substring, so the outline shows two children despite its one-entry-per-subject contract.

**Suggested fix.** Group named subjects by parsed IRI and blank-node subjects by their label. Keep the first source span for display.
