# Triage: A4 — `src/rdfxml` and `src/owx`

| ID | Verdict | Verified | Corrected severity | One-line reason | Effort |
| --- | --- | --- | --- | --- | --- |
| A4-1 | SKIP | yes | low | Explicitly by design (`xml.rs:1210`, `rename.rs:115`), matches `oxrdfxml`, and DTD `ATTLIST` defaults are virtually nonexistent in real RDF/XML or OWL/XML. | M |
| A4-2 | MUST | yes | high | Rebuilds strings and locks the global `Iri` interner ~300k times per parse on a 20 MB file like PATO (~25–40% of its 71 ms parse), on every keystroke since RDF/XML is not spliced. | S |
| A4-3 | SHOULD | yes | medium | Cloning/sorting the full namespace scope per matching `Use` blows up memory/time when renaming a very frequent IRI in a multi-namespace file; rare enough for SHOULD, cheap `Rc` snapshot fix (note `rename.rs:909` still needs scope on `Value`). | S |
| A4-4 | SHOULD | yes | low | Error is already reported and `ntriples.rs:75` guards export, but validating before `Iri::intern` and dropping invalid `langString` triples is cheap and stops global interner leaks on invalid `xml:lang` (e.g. `en_US`). | S |
| A4-5 | MUST | yes | medium | `rdf:datatype` with `rdf:resource`, `rdf:nodeID`, property attributes, or a nested node silently drops the datatype and emits a resource/blank-node triple with no syntax error. | S |
| A4-6 | MUST | yes | medium | Property-only attributes (`rdf:resource`, `rdf:datatype`, `rdf:parseType`, `rdf:annotation`, `rdf:annotationNodeID`) are silently ignored on node elements, so the common `<owl:Class rdf:resource="..."/>` mistake silently produces a blank node. | S |
| A4-7 | MUST | yes | medium | Non-QName XML names (`<ex:>` under default `xmlns`, `<p:a:b>`, `<:a>`, `xmlns:a:b`) pass `is_name` and silently emit bogus IRI triples with no error while compliant parsers reject them. | S |
| A4-8 | SHOULD | yes | low | Real XML 1.0 gap (misses diagnostics on pasted control chars or literal `]]>` in text that strict parsers reject); cheap to check in the existing byte scan with zero allocation on valid text. | S |
| A4-9 | SHOULD | yes | low | Commented-out `<Prefix>` tags suppress auto-import completion for that prefix and unclosed `<Prefix` tags scan quadratically; cheap linear or parser-backed fix. | S |
| A4-10 | SHOULD | yes | low | Literal `<!ATTLIST` plus a quote inside a comment or CDATA blocks all renames in the file; 5-line fix by recording real `ATTLIST` defaults in `xml::Prolog` during `internal_subset`. | S |
| A4-11 | SKIP | yes | low | Contrived edge case (`&#35;` in an OWL `xmlns` URI during completion lookahead), and the small duplicated tag-skipping helper is minor cleanup not worth an M refactor. | M |
| A4-12 | SHOULD | yes | low | Malformed declarations (`<?xml?>`, `<?xml version "1.0"?>`, substring matches) pass without error; low impact (missing prolog diagnostic only) and cheap to parse properly. | S |
| A4-13 | SHOULD | yes | low | `trim_start()` strips Unicode whitespace like U+00A0, placing an empty error span after the offending character; 2-line fix matching `src/owx/reader.rs:815`. | S |

## MUST FIX

### A4-2 — Cache resolved QName IRIs per parse
- **Problem:** Every typed node element, property element, and property attribute allocates a fresh `String` with `format!("{ns}{local}")`, hashes it twice, and locks a global `Iri` interner shard mutex, even when the same handful of QNames repeat hundreds of thousands of times in a 20 MB ontology re-parsed on every keystroke.
- **Evidence:** `src/rdfxml/grammar.rs:861-867` (`name_iri`), `src/rdfxml/grammar.rs:791-798` (`intern`), `src/rdfxml/grammar.rs:895-896` (`name_ref` also locks `Iri::intern` per prefix use), `src/syntax/iri.rs:97-104`.
- **Fix:** Assign each pushed namespace binding a sequential `u32` ID in `src/rdfxml/xml.rs:1671-1675` (carried on `Ns::Bound`) and cache `(ns_id, local) -> Iri` in a per-parse `FxHashMap` on `Grammar` (mirroring Turtle's `iri_cache`), checking `iri_budget` and `check_absolute` only on misses; cache `name_ref` prefix interning in a small `FxHashMap<&'a str, Iri>` as well.

### A4-5 — Reject `rdf:datatype` combined with resource/node/property-attribute objects
- **Problem:** A property element carrying `rdf:datatype` alongside `rdf:resource`, `rdf:nodeID`, property attributes, or a nested node element is silently accepted as a resource/blank-node property with the datatype discarded, contradicting RDF/XML 7.2.15/7.2.16/7.2.21 and `oxrdfxml`.
- **Evidence:** `src/rdfxml/grammar.rs:1364-1404` (`prop_elt` takes the `Object::Node` branch while keeping `datatype`), `src/rdfxml/grammar.rs:1129-1144` (`start` does not check `datatype.is_some()` before allowing a child node), `src/rdfxml/grammar.rs:1561-1562` (`end` drops `datatype` on `Object::Node`).
- **Fix:** In `prop_elt`, when `a.datatype.is_some()`, report an error on `a.resource`, `a.node_id`, `a.type_`, or the first property attribute; in `start`, when the parent is `State::Prop { datatype: Some(_), .. }`, report an error on a child node element and keep the literal/error recovery consistent.

### A4-6 — Reject property-only RDF attributes on node elements
- **Problem:** Node elements silently ignore `rdf:resource`, `rdf:datatype`, `rdf:parseType`, `rdf:annotation`, and `rdf:annotationNodeID`; writing `<owl:Class rdf:resource="..."/>` instead of `rdf:about` silently drops the IRI and emits a blank node with zero diagnostics.
- **Evidence:** `src/rdfxml/grammar.rs:930-956` (`attrs` puts those attributes into dedicated `Attrs` fields), `src/rdfxml/grammar.rs:1178-1226` (`node_elt` validates only `about`/`ID`/`nodeID` conflicts and never inspects the property-only slots).
- **Fix:** In `node_elt`, check `a.resource`, `a.datatype`, `a.parse_type`, `a.annotation`, and `a.annotation_node` and emit an `rdfxml-syntax` error at each attribute's name span while continuing to parse the element and its children.

### A4-7 — Validate XML QNames instead of raw XML Names on tags and attributes
- **Problem:** Element names, attribute names, and `xmlns:` prefixes are validated only with `is_name`, which allows leading, trailing, or multiple colons; `<ex:>` under a default namespace or `<p:a:b>` silently resolves and emits wrong IRI triples with no error.
- **Evidence:** `src/rdfxml/xml.rs:372-395` (`is_name` permits `:`), `src/rdfxml/xml.rs:1508`, `1546`, `1655` (`start_tag` uses `is_name` and strips `xmlns:` without checking `NCName`), `src/rdfxml/xml.rs:1797-1819` (`resolve` splits on the first interior colon).
- **Fix:** Add `is_qname(s)` (`is_nc_name(s)` or `split_once(':')` with both sides `is_nc_name`) and enforce it on element and attribute names in `start_tag` (which also validates `xmlns:<NCName>`), keeping `is_name` only for non-namespace XML contexts such as DOCTYPE/PI names.
