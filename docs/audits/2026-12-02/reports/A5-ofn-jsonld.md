The OWL Functional reader separates grammar recovery from RDF mapping, and OWL/XML can reuse the mapping with its own source spans. The JSON-LD reader also has clear stages, but several decisions need information that an earlier stage discards, including the graph wrapper’s keys and the effective URL of a cached context. The most consequential findings affect server availability, graph membership, and whether an editor rename preserves data. This review traces source at e45b2821. All examples and cost estimates below come from static inspection.

## High severity

### A5-1. Local term dependencies can exhaust the process stack

**Bug · high severity · high confidence · effort M**  
**Location** — src/jsonld/context.rs:1427, :1806, :1833, :1869, :1885, :2063.

The context processor recursively creates each term that a definition references. Its cycle check catches a repeated term. A forward chain such as the one in `{"@context":{"a":"b","b":"c","c":"urn:end"}}` has no cycle, and each unresolved link adds nested calls. JSON nesting stays constant. Neither the remote-context limit nor the context-step counter bounds this call depth. A sufficiently long valid chain can terminate the server during a parse. The exact stack threshold depends on the caller and build.

**Suggested fix** — Resolve dependencies with an explicit work stack, preserving the active/completed states and the source span of each term. A checked dependency-depth limit with a diagnostic would also contain the failure.

### A5-2. An IRI rename can silently discard a property

**Bug · high severity · high confidence · effort S**  
**Location** — src/jsonld/rename.rs:141, :167, :175, :186; src/jsonld/json.rs:125, :133.

In `{"@id":"urn:s","urn:old":1,"urn:\u006eew":2}`, rename the predicate `urn:old` to `urn:new`. The duplicate check compares the replacement with the raw source of the other key. The strings differ in source but decode to the same JSON key. On the next parse the later property wins, and the triple with value 1 disappears. The existing rename contract calls for refusing this edit.

**Suggested fix** — Compare final decoded key values for each affected object. Use the parser’s decoded member key for unchanged members and retain the decoded replacement alongside the edit.

### A5-3. A term rename can invalidate the whole context

**Bug · high severity · high confidence · effort S**  
**Location** — src/jsonld/source.rs:642, :647; src/jsonld/rename.rs:629, :658, :673, :681.

In `{"@context":{"p":"urn:prop","q":"\u0070"},"p":1,"q":2}`, rename the term `p` to `r`. Expansion has already recorded that the definition of `q` references `p`. The rename planner first compares the raw source with the old name, skips the escaped spelling, and never reaches its escape check. It changes the definition key and the ordinary use, leaving `q` mapped to the now undefined term `p`. Context processing then fails. Both values should still have predicate `urn:prop`.

**Suggested fix** — Select references by their recorded definition ID first. Replace a whole escaped term using its complete span, or refuse the rename before returning any edits.

### A5-4. A root graph with an index puts its triples in the default graph

**Bug · high severity · high confidence · effort S**  
**Location** — src/jsonld/expand.rs:128, :201, :849, :1259; src/jsonld/to_rdf.rs:97, :317.

For `{"@index":"row","@graph":[{"@id":"urn:s","urn:p":1}]}`, the top-level expansion rule only unwraps an object whose sole expanded entry is `@graph`. Here the indexed graph object should survive, so its contents belong to a graph named by a fresh blank node. Expansion retains no index on the node and uses the broader graph-object predicate when deciding to unwrap. Conversion consequently emits the triple in the default graph. A default-graph query and a named-graph query can both return the wrong answer.

**Suggested fix** — Preserve whether the result map contains exactly the graph entry until the top-level unwrap decision. Keep the broader graph-object predicate for container processing.

### A5-5. An IRI rename can write a different IRI from the requested target

**Bug · high severity · high confidence · effort S**  
**Location** — src/jsonld/rename.rs:236, :253, :264, :270, :420; src/jsonld/context.rs:811.

Consider `{"@context":{"urn":"https://example.org/"},"https://example.net/old":1}`. Request an IRI rename of its predicate to `urn:new`. In this context that spelling expands to `https://example.org/new`. The planner correctly rejects it during candidate selection, then returns the same spelling unconditionally when selection fails. The edit succeeds with the wrong predicate.

**Suggested fix** — Make candidate selection fallible. Return a rename error if no spelling expands to the requested IRI under the use’s expansion rules. Apply the same check to term-definition edits.

## Medium severity

### A5-6. The processed-context cache can reuse a previous redirect destination

**Bug · medium severity · high confidence · effort M**  
**Location** — src/jsonld/context.rs:899, :993, :1339, :1534, :1539, :1582; src/jsonld/loader.rs:270, :481.

Suppose a context URL first resolves to `https://example.org/v1/root` and later to `https://example.org/v2/root`. Both documents contain `{"@context":"terms.jsonld"}`. The two directories have different term definitions, and the v1 child is still available. The cached result matches the requested URL and text, then checks the text of its old v1 dependency. It can return the v1 definitions without asking for the v2 child. A fresh processor without the shared cache resolves the child against v2. The desktop memory cache also stamps only the body file although its sidecar supplies the effective URL.

**Suggested fix** — Include the effective document URL in processed-result identity and dependency validation. Track changes to the sidecar when reusing the desktop entry. The parsed JSON tree can still be shared by identical text.

### A5-7. A context file read can exceed its byte limit or wait indefinitely

**Bug · medium severity · high confidence · effort S**  
**Location** — src/jsonld/loader.rs:614, :619, :624, :627; src/workspace/contexts.rs:100; src/imports/load.rs:91.

The local reader checks metadata and then reads the path to EOF. If a regular workspace file grows after the check, the read can allocate and return more than the stated maximum. On Unix a workspace path can also identify a FIFO. Its reported size can be zero while the synchronous read waits for a writer. The workspace path check establishes containment but does not establish a regular file or limit bytes read.

**Suggested fix** — Require a regular file, use an open mode that cannot block on a special file, check the opened handle, and limit the read to the configured maximum plus one byte.

### A5-8. Renaming an outer prefix also changes uses of a shadowing inner prefix

**Bug · medium severity · high confidence · effort M**  
**Location** — src/jsonld/rename.rs:587, :595, :603, :673; src/features/navigation/jsonld.rs:270.

Consider `{"@context":{"p":"https://outer.example/"},"p:child":{"@context":{"p":"https://inner.example/","p:k":{"@type":"@id"}},"p:k":"urn:item"}}`. Rename the outer prefix `p` to `r`. The nested property is classified as a use of the explicit term `p:k`. The planner checks that this term is defined in the same document, then rewrites its use to `r:k`. The context-key planner correctly leaves the inner definition alone because its prefix is the inner `p`. The resulting property uses the outer namespace and loses the inner term’s IRI coercion.

**Suggested fix** — Record or look up the prefix definition ID for the definition key of a compact-IRI term. Rewrite that term’s uses only if its defining key changes in the same rename.

### A5-9. Sorting statements can give a named graph the wrong outline children

**Bug · medium severity · high confidence · effort M**  
**Location** — src/jsonld/to_rdf.rs:107, :125, :279, :317, :342; src/features/symbols.rs:129.

In `{"@id":"urn:g","@graph":[{"@id":"urn:inside","urn:p":1}],"urn:link":{"@id":"urn:outside","urn:p":2}}`, the RDF walk visits ordinary properties before graph contents. It creates statements in the order g, outside, inside and records the graph’s statement range as 2..3. Sorting puts them in source order g, inside, outside. Triple statement indices are repaired, but the graph range still selects outside. The outline can show outside under g and inside at the top level even though the quads carry the correct graph names.

**Suggested fix** — Build outline membership from stable graph ownership after statement ordering. A single range cannot in general represent membership when a graph node also describes ordinary nested properties.

### A5-10. An out-of-range JSON number becomes a valid RDF literal containing null

**Bug · medium severity · high confidence · effort S**  
**Location** — src/jsonld/to_rdf.rs:411, :508, :512, :562; src/jsonld/json.rs:420.

In `{"urn:p":{"@type":"@json","@value":1e400}}`, the number passes JSON token validation and overflows the binary64 conversion. The serializer writes the text `null` and emits it as an `rdf:JSON` literal. A real JSON null has that same canonical form. RFC 8785 number serialization requires an error for infinity.

**Suggested fix** — Propagate canonicalization failure to conversion, point the diagnostic at the numeric token, and omit the invalid literal. Check nested numbers through the same path.

### A5-11. Source indexing repeatedly scans earlier objects in a context array

**Performance · medium severity · high confidence · effort M**  
**Location** — src/jsonld/mod.rs:148, :161; src/jsonld/expand.rs:578; src/jsonld/source.rs:571, :642, :678, :685.

For an embedded array of N one-term context objects, each mapping a distinct name to an absolute HTTPS IRI, the source-index builder tries to resolve each complete IRI as a term. Each miss scans all preceding frames and the current frame. The maps within individual frames leave that outer scan intact. At 1,000 objects this gives 500,500 frame probes for the mapping values alone. This cost occurs on open and on a full reparse after an edit. The count is derived from the loop, with no timing claim.

**Suggested fix** — Keep a cumulative name-to-definition lookup as the array advances, or record the resolved definition directly during context processing. Preserve visibility of forward references within each individual object.

### A5-12. The OWL IRI validation cache survives a change of prefix binding

**Bug · medium severity · high confidence · effort S**  
**Location** — src/ofn/grammar.rs:350, :430, :696, :731, :752; src/ofn/rdf.rs:503, :525.

In `Ontology(Declaration(Class(owl:A)) Prefix(owl:=<http://example.org:80>) Declaration(Class(owl:A)))`, the grammar reports the misplaced prefix and deliberately accepts its binding for recovery. The second expansion is now `http://example.org:80A`, which has an invalid port. The validation cache recognizes the spelling `owl:A` from the first declaration and reuses its successful check. The mapper does distinguish the binding change and can emit a declaration containing the invalid IRI. The second axiom should carry an IRI diagnostic and contribute no triples.

**Suggested fix** — Key abbreviated-IRI validation by binding and spelling, or clear those entries on the first explicit rebinding of a built-in prefix.

### A5-13. Source-index references can cross a context reset

**Architecture · medium severity · high confidence · effort M**  
**Location** — src/jsonld/context.rs:1461; src/jsonld/expand.rs:578; src/jsonld/source.rs:569, :679, :695; src/jsonld/rename.rs:673.

The source index reconstructs definition resolution from object frames before and after processing. Its array walk filters out nulls. In `{"@context":{"p":"https://example.org/"},"urn:child":{"@context":[null,{"q":"p:k"}],"q":1}}`, expansion correctly maps `q` to the absolute IRI `p:k`. The reconstructed index falls back to the enclosing context and associates the prefix of `p:k` with the definition of `p` that the reset removed. Renaming that earlier prefix can therefore change the independent IRI to `r:k`. The original definition and the final property are in different scopes.

**Suggested fix** — Record context-string references as each ordered context entry is applied, including resets and remote entries. Let expansion and rename consume those recorded definition IDs.

## Low severity

### A5-14. The OWL mapper silently truncates its own error list

**Bug · low severity · high confidence · effort S**  
**Location** — src/ofn/mod.rs:62, :170; src/ofn/rdf.rs:367, :378, :381, :903, :1287.

A document with 10,001 otherwise grammatical annotation assertions, each containing `"x@bad tag"^^rdf:PlainLiteral`, produces one mapping error per axiom. The mapper stores all these errors, then truncates them to 10,000. Its overflow handling adds a marker for warnings only. The grammar has no errors in this example, so it contributes no overflow marker either. The documented result is 10,000 errors followed by one diagnostic saying that further errors were omitted.

**Suggested fix** — Retain the first omitted mapping error’s span and emit the overflow marker when combining grammar and mapping diagnostics. Bound the mapping collector as errors arrive.
