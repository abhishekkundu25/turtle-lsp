Both frontends use the same XML event scanner, and OWL/XML also reuses the Functional Syntax signature table and RDF mapping. These choices concentrate fixes for namespace and character handling in one place. The largest correctness gap is that the scanner silently discards internal attribute defaults, which can change the graph of a valid document. RDF/XML also repeats work proportional to namespace length on every parse and copies entire namespace scopes during rename. This assessment is based on static inspection of commit `e45b2821`; the cost estimates are operation and byte counts.

### A4-1 — Internal attribute defaults silently change the graph

Bug · high severity · high confidence · Effort M

**Location** `src/rdfxml/xml.rs:1209`, `src/rdfxml/grammar.rs:1189`, `src/owx/reader.rs:1773`, `src/rdfxml/rename.rs:115`

**Problem and evidence.** The scanner skips every internal `ATTLIST` declaration. For example, take `<!DOCTYPE C [<!ATTLIST C rdf:about CDATA "urn:s">]><C xmlns="urn:ex:" xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"/>`. The expected type triple has subject `<urn:s>`. The grammar sees no subject attribute and generates a blank node. An OWL/XML ontology with a defaulted `ontologyIRI` likewise reaches the header reader without that IRI. Rename already accounts for this limitation. Parsing gives no indication that the graph is incomplete.

**Suggested fix.** Apply defaults from the internal subset before resolving start-tag namespaces. Preserve their declaration spans for diagnostics. Until supported, diagnose a default that affects an element.

### A4-2 — Repeated RDF names rebuild and hash the full IRI on every use

Performance · high severity · high confidence · Effort M

**Location** `src/rdfxml/grammar.rs:791`, `src/rdfxml/grammar.rs:864`, `src/syntax/iri.rs:97`

**Problem and evidence.** Each occurrence of a typed element, ordinary property element or property attribute formats the namespace and local name into a fresh string. Even a repeated name enters the global interner, hashes the string and takes a shard lock. The per-parse budget counts distinct stored IRIs, so it does not bound this repeated work. At 100,000 occurrences of a predicate in an 80-byte namespace, namespace copies alone total 8 MB per parse, plus 100,000 temporary strings, hashes and lock acquisitions. If both namespace length and use count grow, the work grows as their product.

**Suggested fix.** Give each active namespace binding a cheap identity and cache the interned IRI by binding identity and local name. Check the existing byte budget on a miss. Cover namespace shadowing when verifying the cache.

### A4-3 — Rename retains a full namespace table for each occurrence

Performance · high severity · high confidence · Effort M

**Location** `src/rdfxml/grammar.rs:303`, `src/rdfxml/grammar.rs:627`, `src/rdfxml/rename.rs:302`, `src/rdfxml/rename.rs:581`

**Problem and evidence.** Each matching use walks the open scopes, builds a map, copies its prefix strings and sorts them. The use retains the resulting vector until planning ends. A root with 100 active prefixes and 50,000 matching uses yields five million retained entries for one rename. Even a match in an `rdf:about` value incurs this cost, although the value edit uses its base and spelling.

**Suggested fix.** Share an immutable namespace snapshot among uses with the same bindings. Store a scope only on element and attribute names that may need a new QName.

### A4-4 — An invalid language tag becomes part of an RDF literal

Bug · medium severity · high confidence · Effort S

**Location** `src/rdfxml/grammar.rs:980`, `src/rdfxml/grammar.rs:1026`, `src/rdfxml/grammar.rs:1631`, `src/syntax/iri.rs:4`

**Problem and evidence.** In `<C xmlns="urn:ex:" xml:lang="en US"><p>hello</p></C>`, the grammar reports the invalid tag, then stores `Some(iri)` anyway. The resulting property triple has an `rdf:langString` object tagged `en us`, which cannot represent an RDF language-tagged string. The append-only global interner also retains each distinct invalid spelling beyond the document lifetime.

**Suggested fix.** Validate before interning. Represent an invalid language scope explicitly and omit literals that depend on it. An inner valid tag or empty reset can restore normal processing.

### A4-5 — A typed literal property can silently become a resource property

Bug · medium severity · high confidence · Effort S

**Location** `src/rdfxml/grammar.rs:1364`, `src/rdfxml/grammar.rs:1372`, `src/rdfxml/grammar.rs:1558`, `src/rdfxml/expected.rs:469`

**Problem and evidence.** Within an RDF node with the usual `rdf` binding, `<p xmlns="urn:ex:" rdf:datatype="urn:T" rdf:resource="urn:o"/>` emits the property triple with object `<urn:o>` and no syntax error for the conflicting datatype. The reader saves the datatype, chooses the node-object path, then discards the datatype when closing the property. It also accepts a nested node as the object of a property with `rdf:datatype`. A typed literal property permits text content. The completion code already treats the datatype as fixing the object form.

**Suggested fix.** Check the literal production's attribute and child constraints before committing to an object. Report the conflicting attribute or child at its own span.

### A4-6 — Node elements accept property-only RDF attributes

Bug · medium severity · high confidence · Effort S

**Location** `src/rdfxml/grammar.rs:930`, `src/rdfxml/grammar.rs:1178`, `src/rdfxml/grammar.rs:1226`

**Problem and evidence.** With the standard RDF binding, `<rdf:Description rdf:resource="urn:o"/>` is silently accepted. Attribute classification recognizes `resource`, but the node reader checks only conflicts among `ID`, `about` and `nodeID`. It then leaves the resource unused. A node element cannot take `rdf:resource`. The same path ignores `rdf:parseType` and `rdf:datatype` on a node.

**Suggested fix.** Check the classified attributes against the active production, and report each forbidden attribute while retaining recoverable children.

### A4-7 — An XML Name is accepted where a namespace-qualified name is required

Bug · medium severity · high confidence · Effort S

**Location** `src/rdfxml/xml.rs:372`, `src/rdfxml/xml.rs:1508`, `src/rdfxml/xml.rs:1546`, `src/rdfxml/xml.rs:1797`, `src/rdfxml/grammar.rs:863`

**Problem and evidence.** `<p:a:b xmlns:p="urn:ex:"/>` passes the XML Name check. Resolution splits at the first colon and passes local name `a:b` to RDF/XML. The grammar can therefore emit a type triple for `<urn:ex:a:b>` without reporting the malformed element name. A QName permits one separator between two NCNames. The same distinction applies to attribute names.

**Suggested fix.** Validate both QName components before namespace resolution. Keep the broader Name rule in contexts where XML allows it.

### A4-8 — The XML text path accepts forbidden character data

Bug · medium severity · high confidence · Effort S

**Location** `src/rdfxml/xml.rs:398`, `src/rdfxml/xml.rs:425`, `src/rdfxml/xml.rs:893`, `src/rdfxml/xml.rs:1368`

**Problem and evidence.** In `<C xmlns="urn:ex:"><p>a]]>b</p></C>`, plain text reaches the RDF literal unchanged. XML forbids a literal `]]>` in character data. A literal U+0001 in the same position also passes the plain-text path, although the scanner rejects the equivalent numeric reference as an invalid XML character. Both readers consume these events, and OWL/XML's fault counter misses the error.

**Suggested fix.** Check the physical source for XML characters and check ordinary character data for the forbidden delimiter before decoding references. Preserve legal spellings such as `]]&gt;` and report the precise source span.

### A4-9 — OWL prefix completion counts comments as declarations

Bug · medium severity · high confidence · Effort M

**Location** `src/owx/expected.rs:715`, `src/owx/expected.rs:722`, `src/features/completion/owx.rs:290`

**Problem and evidence.** Inside an ontology, `<!-- <Prefix name="ex" IRI="urn:ex:"/> -->` causes `declarable` to return `ex` as occupied. The completion provider removes candidates that would add a real declaration for it. The attribute-value quote handling is downstream of this error. The outer search scans every textual occurrence of `Prefix`, with no element, namespace or comment context. It also searches forward for a raw `>` on each apparent tag, so overlapping suffix scans can give quadratic work on incomplete text.

**Suggested fix.** Collect names from OWL `Prefix` start events, including real misplaced declarations that should block another declaration. Reuse the scanner's attribute boundaries and decoded values.

### A4-10 — RDF rename treats example DTD text as an active declaration

Bug · medium severity · high confidence · Effort S

**Location** `src/rdfxml/rename.rs:121`, `src/rdfxml/rename.rs:138`, `src/rdfxml/rename.rs:303`

**Problem and evidence.** A valid RDF/XML file containing the comment `<!-- Example: <!ATTLIST C label CDATA "x"> -->` refuses a rename of an actual IRI in the file. The refusal says the DOCTYPE supplies defaults, even if the document has no DOCTYPE. The substring search cannot distinguish a comment or CDATA section from an internal declaration.

**Suggested fix.** Record the declaration's span while scanning the internal subset and use that fact in the rename decision.

### A4-11 — Forward completion scans implement conflicting XML rules

Architecture · medium severity · high confidence · Effort M

**Location** `src/rdfxml/xml/cursor.rs:455`, `src/rdfxml/expected.rs:574`, `src/owx/expected.rs:435`, `src/owx/expected.rs:489`

**Problem and evidence.** Two forward scans separately implement the scanner's attribute and empty-tag recovery rules. OWL's phase lookahead has another implementation and compares raw namespace values. For example, put the cursor at a new ontology child before `<p:Import xmlns:p="http://www.w3.org/2002/07/owl&#35;">urn:x</p:Import>`. The reader decodes `&#35;` to `#` and recognizes an import. Lookahead misses it and permits an axiom before it. Accepting that completion makes the import misplaced.

**Suggested fix.** Share start-tag scanning and namespace-value decoding for cursor lookahead. Leave the decision about allowed OWL phases in `owx::expected`.

### A4-12 — The XML declaration does not require a version assignment

Bug · medium severity · high confidence · Effort S

**Location** `src/rdfxml/xml.rs:355`, `src/rdfxml/xml.rs:1045`, `src/rdfxml/xml.rs:1075`

**Problem and evidence.** Either `<?xml?>` or `<?xml version "1.0"?>` before a valid root passes declaration checking. The first has no version. In the second, the helper treats the equals sign as optional. Searching for `version` anywhere in the declaration also accepts a match inside a longer name.

**Suggested fix.** Parse ordered pseudo-attributes with required whitespace, equals signs and paired quotes. Require the version before applying its namespace rules.

### A4-13 — Unicode whitespace moves an error past the offending text

Bug · low severity · high confidence · Effort S

**Location** `src/rdfxml/xml.rs:898`, `src/rdfxml/grammar.rs:1656`

**Problem and evidence.** Put one nonbreaking space (U+00A0) between `<rdf:RDF …>` and its first child. The grammar correctly identifies non-XML whitespace, then uses Rust's Unicode `trim_start()` to position the error. The resulting span is empty and starts after the character. The scanner makes the same mistake for a nonbreaking space before the root.

**Suggested fix.** Skip only the four XML whitespace characters when computing the diagnostic start.
