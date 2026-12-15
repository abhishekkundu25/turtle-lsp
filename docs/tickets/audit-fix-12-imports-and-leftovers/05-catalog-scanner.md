# 05: The XML catalog is read by the XML scanner

**What to build:** spec decision 5. Findings: `B2/T7/b2-T7-1`,
`B1/S9/B1-S9-4`. `parse_catalog` (`src/imports/catalog.rs` ~:71-115)
reads the catalog with its own tag reader (`tag_end`, `attributes`,
`unescape`, ~:127-203). It matches only the literal tag name `uri`, so
`<cat:uri …>` with a namespace prefix maps nothing (b2-T7-1), and it
never reads `xml:base` (B1-S9-4). `parse_catalog` walks the events of
`rdfxml::xml::Scanner` instead: it is `pub(crate)` already, `imports` may
name it, and it gives resolved names, attributes and DOCTYPE entities
with their limits. `uri` matches in the OASIS catalog namespace and with
no namespace (today's catalogs have none). The scanner does not apply
`xml:base`; the walk keeps its own stack of bases for `catalog`, `group`
and `uri`, and joins `uri` to the innermost (`xml:base=""`, as Protégé
writes it, changes nothing). The three hand-written functions (about 75
lines) are deleted. `src/rdfxml/xml.rs` is not edited.

**Blocked by:** none. Builds on PR 06 (ticket 01 there leaves `Scanner`'s
events as they are and counts this reader as PR 12's). In this wave, PR 11
ticket 14 gives the scanner a depth field; `Scanner::new` keeps its
default, which is what a catalog wants. **Status:** todo. **Size:** S
(about 40 lines added, 75 deleted).

Files: `src/imports/catalog.rs` (~:71-203 and tests).

- [ ] Red first, `src/imports/catalog.rs` tests beside `catalog_entries_resolve_relative_to_the_catalog`, each fails on the base: `a_prefixed_catalog_entry_maps_like_one_in_the_default_namespace` (`<cat:catalog xmlns:cat="urn:oasis:names:tc:entity:xmlns:xml:catalog"><cat:uri name="urn:book" uri="book.xml"/></cat:catalog>` maps `urn:book`; base: nothing); `xml_base_on_catalog_group_and_uri_rebases_relative_uris` (`<group xml:base=".lib/"><uri name="http://ex.com/j" uri="j.jsonld"/></group>` maps to `dir/.lib/j.jsonld`; base: `dir/j.jsonld`; `xml:base=""` changes nothing; an absolute `xml:base` on `<uri>`).
- [ ] Class test: `every_spelling_of_a_catalog_maps_the_same`: a table of catalogs (default namespace, prefixed, no namespace, inside `<group>`, with comments, with an entity in a value) gives the mappings of its plain form; a `<x:uri>` in another namespace gives none.
- [ ] The inputs of the existing "garbage never panics" test still do not panic; `grep -n "fn tag_end\|fn attributes\|fn unescape" src/imports/catalog.rs` finds nothing.
- [ ] fmt, clippy, lib unit tests, `test/imports.test.mjs`.
