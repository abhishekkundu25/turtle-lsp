# 10: One prefix scope

**What to build:** spec pattern 2, the seam and its navigation, hover and
refactor callers. In `src/features/prefixes.rs`: `Binding`, `Scope::at` (one
arm per syntax), `Scope::taken`, `binding`, `effective` (last declaration
wins, as `src/workspace/prefixes.rs` ~:99-101 builds the map), `used_names`
(moved from `src/features/diagnostics.rs` ~:655-691, survives error recovery)
and a sweep cursor for whole-file passes. `jsonld` gets
`ActiveContext::prefix_terms()` (`src/jsonld/context.rs`) and the seam calls
it. Callers: A1-3/A3-1, `renamed_iri_at` (`src/features/navigation.rs` ~:716,
~:1043) uses `Scope::at` and `navigation::jsonld::prefixes_at` is deleted;
A3-9, go-to-definition (`navigation.rs` ~:190-201,
`src/sparql/features/navigation.rs` ~:146-151) uses `effective`; A3-10, hover
(`src/features/hover.rs` ~:72-99) gets the JSON-LD binding from the source
index (`use_at` → `UseKind::Compact{prefix}` → `definition`); A3-7, organise
prefixes (`src/features/refactor.rs` ~:449-466) uses `used_names`; the hand
cursors (`navigation.rs` ~:891-897, `refactor.rs` ~:199-205) become the sweep;
the SPARQL `scope_at` (`sparql/features/navigation.rs` ~:77) moves in. Same
bug beyond the audit: SPARQL completion (`src/sparql/features/completion.rs`
~:104) and hover (`src/sparql/features/display.rs` ~:46) use the scope at the
offset; SPARQL diagnostics (`src/sparql/features/diagnostics.rs` ~:97-104)
use each reference's `PrefixSource`.

**Blocked by:** none. **Status:** ready-for-agent

Files: `src/features/prefixes.rs`, **`src/features/navigation.rs`** (the hunks named; ticket 19 follows), `src/features/navigation/jsonld.rs`, `src/features/hover.rs`, **`src/features/refactor.rs`** (~:199-205, ~:449-466 only), **`src/features/diagnostics.rs`** (~:655-691 only), `src/sparql/features/navigation.rs`, `src/sparql/features/completion.rs` (~:104 only), `src/sparql/features/display.rs`, `src/sparql/features/diagnostics.rs`, **`src/jsonld/context.rs`** (the new `prefix_terms` only).

- [ ] `src/features/navigation.rs` tests: renaming `p:old` to `p:new` in `@prefix p: <http://one/> .\np:s p:l p:old .\n@prefix p: <http://two/> .\n` gives `http://one/new`; definition with a prefix file `@prefix ex: <urn:one:> .\n@prefix ex: <urn:two:> .\n` lands on line 1; the SPARQL twin.
- [ ] `src/features/hover.rs` test: `{"@context":{"ex":"http://example.org/"},"ex:label":"x"}`, hover on `ex` shows `http://example.org/` and the context.
- [ ] `src/features/refactor.rs` test: `@prefix dct: <http://purl.org/dc/terms/> .\n.ex:a) dct:title "x" .\n` keeps `dct:` (beside `organise_refuses_unsafe_or_useless_edits`).
- [ ] SPARQL tests: completion and hover between two `PREFIX ex:` declarations use the first; an undeclared-prefix diagnostic follows each use's own declaration.
- [ ] fmt, clippy, lib unit tests, `test/project.test.mjs`, `test/prefix-rename.test.mjs`.
