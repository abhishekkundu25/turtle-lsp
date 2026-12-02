# 06: RDF/XML reports what it refuses

**What to build:** spec pattern 5. In `src/rdfxml/grammar.rs`: one
`refuse(place, [(Option<&Attr>, what)])` helper replaces the two copied
conflict loops (~:1316-1326, ~:1340-1355); A4-5, `rdf:datatype` with a
resource, node ID, `rdf:type` or property attribute (~:1366-1398) and a child
node element under a datatyped property (~:1129-1143) are errors; A4-6, a
node element's `rdf:resource`, `rdf:datatype`, `rdf:parseType` and annotation
attributes (~:1178-1186) are errors, the blank subject kept. In
`src/rdfxml/xml.rs`: A4-7, `is_qname` beside `is_nc_name` (~:393), used for
element and attribute names (~:1508, ~:1546) and after `xmlns:` (~:1655);
`is_name` stays for PI targets and DOCTYPE; A4-8, control characters and
`]]>` in text found by the byte scan in `decode` (~:1368); A4-12, a malformed
XML declaration is an error. Update the module doc's "where the two depart"
list.

**Blocked by:** none. **Status:** ready-for-agent

Files: **`src/rdfxml/grammar.rs`** (not `name_iri`/`name_ref`, ~:791-896, which phase 2 owns), `src/rdfxml/xml.rs`, `src/rdfxml/grammar/tests.rs`.

- [ ] `src/rdfxml/grammar/tests.rs` (`oxrdfxml_reads_what_this_parser_reports` and `errors_at`): `<ex:p rdf:datatype="urn:T" rdf:resource="urn:o"/>`, `<owl:Class rdf:resource="urn:x"/>`, `<p:a:b xmlns:p="urn:ex:"/>`, `<ex:>`, `<p>a]]>b</p>`, `<?xml version "1.0"?>` each give an error.
- [ ] The W3C RDF/XML suite, the oxrdfxml corpus comparison, `mutated_corpus_files_are_survived`, `tests/owx_oracle.rs` and `tests/owx_robot.rs` stay green.
- [ ] fmt, clippy, lib unit tests, those integration tests.
