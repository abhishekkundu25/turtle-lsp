The syntax-specific completion modules share candidate selection, ranking and LSP item construction. The highest-impact defects occur when a label becomes source text. An accepted item can denote a different RDF term, introduce a duplicate context definition, or break the containing string. The 200-item limit bounds the response, but several paths still do work proportional to the whole workspace or quadratic in the size of one query or shape. This assessment covers commit `e45b2821` by static inspection. The examples mark the cursor with `|`, and the cost estimates count operations.

### A2-1. A vocabulary alias can change the IRI inserted by a ranked completion

**Bug · high severity · high confidence · Effort S**  
**Location** — `src/features/completion.rs:796`, `src/features/completion.rs:848`, `src/features/completion.rs:601`, `data/vocab.tsv:17057`.

A property shape can specify `sh:in (<https://schema.org/Person>)`. With no schema prefix in scope, completing its object offers `schema:Person` and declares `schema:` as **http**://schema.org/. The resulting IRI differs from the only value the shape permits. The catalogue accepts both namespace spellings, but `written` uses the catalogue's primary namespace for the import. The converse occurs on local-name search with a declared HTTPS prefix: the edit uses the HTTPS binding, while the candidate's IRI uses HTTP.

**Suggested fix** — Preserve the candidate's exact namespace separately from its catalogue entry. Check that expanding the proposed label with its proposed binding yields the original IRI.

### A2-2. A JSON-LD prefix import can duplicate an existing term definition

**Bug · high severity · high confidence · Effort S**  
**Location** — `src/features/completion/jsonld.rs:104`, `src/features/completion/jsonld.rs:189`, `src/features/completion/jsonld.rs:305`, `src/jsonld/context_edit.rs:135`.

Consider `{"@context":{"foaf":{"@id":"urn:field","@prefix":false}},"foaf:na|":"Ada"}`. The existing term is absent from the prefix map because it has `@prefix:false`. Accepting the catalogue item `foaf:name` inserts a second member named `foaf` into the same context. The document now has duplicate keys, and the new item's meaning depends on how the processor handles them. The existing term should retain its definition.

**Suggested fix** — Check the proposed prefix against all term definitions in the active context. When the name is taken, use a full IRI or a fresh prefix.

### A2-3. Embedded SPARQL edits can close the enclosing Turtle string

**Bug · high severity · high confidence · Effort S**  
**Location** — `src/features/embedded.rs:482`, `src/features/completion/ranking.rs:246`, `src/sparql/features/completion.rs:629`.

Suppose a shape for class `<urn:C>` and path `<urn:p>` permits `sh:in ("red")`. In a short, double-quoted `sh:select` query with the pattern `?s a <urn:C> . ?s <urn:p> |`, the SPARQL completion can insert the literal `"red"`. The mapper translates its range and escapes LF only. It inserts the interior quotes directly into the Turtle source, which closes the query string at the first quote. Backslashes inside a SPARQL edit can also lose one escape level.

**Suggested fix** — Encode replacement text for the actual outer Turtle delimiter, for both the primary edit and prefix edits. Verify that decoding the edited Turtle literal yields exactly the edited SPARQL query.

### A2-4. JSON-LD completion writes decoded term names directly between quotes

**Bug · high severity · high confidence · Effort S**  
**Location** — `src/features/completion/jsonld.rs:240`, `src/features/completion/jsonld.rs:260`, `src/features/completion/jsonld.rs:206`, `src/features/completion.rs:719`.

In `{"@context":{"a\"b":"urn:property"},"a|":1}`, the decoded term name is `a"b`. Accepting that context term changes the key to `"a"b"`, which is invalid JSON. The bare-key path also just wraps the label in quotes. A term containing a backslash can silently change value even when the result parses.

**Suggested fix** — Serialize each inserted key or type value as a JSON string. Strip just the serialized outer quotes when the edit already sits inside a quoted token. Keep the user-facing label decoded.

### A2-5. Mapping semantic tokens in a long embedded query is quadratic

**Performance · high severity · high confidence · Effort M**  
**Location** — `src/features/embedded.rs:326`, `src/features/embedded.rs:443`.

Each semantic token calls `Lit::offset` twice. Each call walks the literal from its start, even when the literal has no escapes. For 5,000 tokens spread evenly through 50,000 ASCII bytes, the two endpoint walks visit roughly 250 million bytes in one request. The embedded parse cache does not cover this conversion. Completion also remaps the same replacement range for every candidate.

**Suggested fix** — Use direct offset addition for unescaped literals and an escape-offset index for the rest. Map identical edit ranges once per response.

### A2-6. Completing in the middle of a Turtle name keeps part of the old name

**Bug · medium severity · high confidence · Effort S**  
**Location** — `src/features/completion.rs:142`, `src/features/completion.rs:941`, `src/features/completion.rs:958`.

With FOAF declared, complete `foaf:na|.old` to `foaf:name`. The edit produces `foaf:name.old`, a different, syntactically valid IRI. The backward word scan accepts dots and percent escapes. The forward scan stops at either. A statement-ending dot does need to survive, but the internal dot in this example belongs to the name.

**Suggested fix** — Use the lexer's name span to replace the complete token. Retain a partial-token fallback for unfinished input and distinguish internal punctuation from the statement terminator.

### A2-7. Bare JSON-LD key completion can delete the member separator

**Bug · medium severity · high confidence · Effort S**  
**Location** — `src/features/completion/jsonld.rs:423`, `src/features/completion/jsonld.rs:516`, `src/features/completion/jsonld.rs:537`.

In `{"@context":{"label":"urn:label"}, la|: "Ada"}`, accepting `label` replaces `la:` with `"label"`. This leaves `"label" "Ada"`. The scanner extends the bare token run over the adjacent colon. In the other direction, a colon already behind the cursor in a bare compact key such as `foaf:na|` changes the frame to value position and suppresses key completion.

**Suggested fix** — Give the bare-key recovery path one decision about the member separator and use that decision for both the replacement span and the frame state.

### A2-8. RDF/XML suggests reserved RDF names as property element names

**Bug · medium severity · high confidence · Effort S**  
**Location** — `src/features/completion/rdfxml.rs:332`, `src/features/completion/rdfxml.rs:437`, `src/features/completion/rdfxml.rs:803`, `src/rdfxml/grammar.rs:1274`.

A Turtle workspace file can legally use `rdf:about` as a predicate. In an RDF/XML document with RDF bound, complete `<rdf:ab|/>` inside `rdf:Description`. The predicate-use index qualifies `rdf:about` as a property, and its local name is a valid XML name. Accepting the item makes `<rdf:about/>`, which the RDF/XML grammar rejects. The final filter does not apply the grammar's reserved-element list.

**Suggested fix** — Expose the grammar's node/property element-name check and apply it to every proposed expanded element name, including names added by ranking. Preserve the property-element exception for `rdf:li`.

### A2-9. OWL Functional completion offers a term whose prefix it cannot declare

**Bug · medium severity · high confidence · Effort S**  
**Location** — `src/features/completion/ofn.rs:86`, `src/features/completion/ofn.rs:627`, `src/features/completion.rs:708`.

The existing test supplies `Prefix(foaf:=<rel>)` and completes `foaf:Ag|` inside `SubClassOf`. The item advertises the catalogue's `foaf:Agent`. The header rejects another declaration of the same prefix name, so accepting the item leaves the invalid binding in place. The test asserts that this unusable item has no additional edit.

**Suggested fix** — When a required declaration cannot be made, write the full IRI or omit the candidate. Keep this case distinct from a term that already has a valid binding.

### A2-10. Predicate ranking misses domains declared in another bundled vocabulary

**Bug · medium severity · high confidence · Effort S**  
**Location** — `src/features/completion/ranking.rs:671`, `src/features/completion/ranking.rs:690`, `data/vocab.tsv:12600`.

The bundled ORG vocabulary declares `org:basedAt` with domain `foaf:Person`. On a subject typed `foaf:Person`, with no workspace copy of the ORG axioms, domain ranking searches only the FOAF vocabulary's property table. It cannot promote `org:basedAt`; with nothing typed, domain ranking also fails to introduce it as a candidate.

**Suggested fix** — Index bundled properties by expanded domain IRI across vocabulary boundaries. Store the owning vocabulary with each property entry.

### A2-11. JSON-LD completion treats keys inside opaque JSON values as RDF properties

**Bug · medium severity · high confidence · Effort M**  
**Location** — `src/features/completion/jsonld.rs:84`, `src/features/completion/jsonld.rs:496`, `src/features/completion/jsonld.rs:547`, `src/jsonld/context_edit.rs:201`.

For `{"@context":{"payload":{"@id":"urn:payload","@type":"@json"}},"payload":{"foaf:na|":"Ada"}}`, the inner object is ordinary JSON data. The scan sees a key position and the outer active context. It can offer `foaf:name` and change the surrounding context on acceptance, although the key has no RDF meaning. The source index already distinguishes objects that JSON-LD expansion visited.

**Suggested fix** — Suppress RDF completion in known JSON literal spans. Preserve lexical recovery for unfinished RDF objects.

### A2-12. Each ordinary Turtle completion scans every triple for embedded queries

**Performance · medium severity · high confidence · Effort S**  
**Location** — `src/features/completion.rs:131`, `src/features/embedded.rs:261`, `src/features/embedded.rs:407`, `src/features/embedded.rs:416`.

Completing an ordinary predicate in a 100,000-triple document tests 100,000 predicates before examining the token under the cursor. This happens even if the document contains no query. On a query hit, `Queries::new` collects the same indices again and builds a whole-document subject index before the embedded parse cache is consulted.

**Suggested fix** — Reject non-string cursor locations first. Retain query-literal spans with the analysis and locate a containing span directly. Reuse the subject index when a query needs its prefixes.

### A2-13. A large SHACL enumeration costs quadratic time on each object completion

**Performance · medium severity · high confidence · Effort S**  
**Location** — `src/features/completion/ranking.rs:246`, `src/features/completion.rs:826`, `src/knowledge/facts.rs:688`.

For each literal in `sh:in`, ranking formats the literal and searches all prior formatted literals for a duplicate. One supported list of 10,000 distinct values produces 49,995,000 string equality checks. Filtering by typed text and limiting the response to 200 items both happen later.

**Suggested fix** — Deduplicate formatted literal keys with a hash set while preserving first-seen order and detail. Apply the typed filter before constructing completion items.

### A2-14. Unqualified Turtle completion compares every described IRI with every in-scope prefix

**Performance · medium severity · high confidence · Effort M**  
**Location** — `src/features/completion.rs:519`, `src/features/completion.rs:531`, `src/syntax/names.rs:87`.

For a nonempty unqualified subject, object or class search, the code shortens every described IRI before testing whether its local name matches. With 100,000 described terms and 40 prefixes this makes about four million prefix checks per request, plus allocations for shortened labels that the text filter can immediately discard. The partial selection happens after this work.

**Suggested fix** — Retrieve terms under in-scope namespaces or index the namespace matches. Apply the local-name filter to borrowed text, preserving the longest valid binding rule, before allocating a display label.

### A2-15. JSON-LD builds all namespace completion items before filtering and truncation

**Performance · medium severity · high confidence · Effort M**  
**Location** — `src/features/completion/jsonld.rs:109`, `src/features/completion/jsonld.rs:138`, `src/features/completion/jsonld.rs:155`, `src/features/completion.rs:237`, `src/features/completion.rs:395`.

For `ex:|` in a JSON-LD key and a 50,000-term workspace namespace, the unbounded helper can allocate 50,000 candidates, each with owned label, detail and IRI. Only afterwards does the JSON-LD path discard the wrong term kinds, deduplicate IRIs and select at most 200 results. Broad unprefixed matches can do the same across several context namespaces.

**Suggested fix** — Pass the JSON-LD slot filter into namespace enumeration and use bounded selection. Preserve IRI deduplication, preferred term spellings and promoted candidates when selecting the top items.
