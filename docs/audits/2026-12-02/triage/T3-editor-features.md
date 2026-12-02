# Triage: A3 — Editor Features (`src/features`)

| ID | Verdict | Verified | Corrected severity | One-line reason | Effort |
|---|---|---|---|---|---|
| A3-1 | SHOULD | yes | medium | Real (also A1-3): `prefixes_at` uses end-of-doc `prefix_map()`, breaking term renames when a prefix is redefined in one file; rare, cheap `Scope::at` fix. | S |
| A3-2 | MUST | yes | high | Real: shared `prefixes.ttl` renames skip all dependent SPARQL queries and files with a later local redeclaration, and mis-target inherited uses before a local decl. | M |
| A3-3 | MUST | yes | medium | Real: `quickfix::for_diagnostic` trusts stale diagnostic ranges clamped by `offset_in`, so a normal edit-before-refresh race can delete or corrupt live triples. | M |
| A3-4 | MUST | yes | medium | Real: JSON-LD stores decoded `prefix_len` as source bytes; causes wrong prefix spans and an unchecked slice panic in `inlay.rs:50` on escaped prefix + multibyte UTF-8. | M |
| A3-5 | SHOULD | yes | low | Real: `refactor::resolve` checks `writes()` instead of `has_prefixes()` and emits `@prefix` with zero matches; requires syntax switch or IRI deletion before resolve, 2-line fix. | S |
| A3-6 | SKIP | yes | low | Contrived: requires a JSON-LD value object with `@index` before `@value` holding the exact same whitespace-padded string as the label; not worth the plumbing. | M |
| A3-7 | MUST | yes | medium | Real: `organise` ignores syntax errors outside the prefix block and drops prefixes used in a broken statement under repair (breaks organize-on-save); `unused-prefix` already handles this. | S |
| A3-8 | SHOULD | yes | low | Real: Turtle rename writes `<new_iri>` verbatim even with dot segments (`/./`, `/../`) that resolve differently against a base; rare input, cheap fix reusing `expand_iri`. | S |
| A3-9 | SHOULD | yes | low | Real: Go to Definition on a shared prefix picks the first declaration (`find`) instead of the last effective one (`rfind`); rare, 1-char fix. | S |
| A3-10 | MUST | yes | medium | Real: hovering the prefix part of any JSON-LD compact IRI reads empty Turtle prefix lists and displays an empty namespace from project prefixes. | S |
| A3-11 | SKIP | yes | low | By design: `curation.rs:295-298` explicitly documents reusing `Analysis::label`/`comment_en` cross-file to avoid scans on opt-in house-style lints. | S |
| A3-12 | SHOULD | yes | low | Real: type hierarchy turns untyped `rdfs:subPropertyOf` endpoints into classes and suffix-matches `Class`/`Property` (also in `symbols.rs`); cosmetic, cheap fix via `Knowledge::term_kind`. | S |
| A3-13 | MUST | yes | medium | Real: `semanticTokens/range` scans all tokens, prefix uses, and triples twice per viewport scroll, making scroll highlighting O(file) on 100,000-triple files. | M |
| A3-14 | SHOULD | yes | low | Real: JSON-LD `Changes::push` linearly scans earlier edits (and reparses URI) per edit (O(N²)); rename is infrequent, 5-line fix with a `HashSet`. | S |
| A3-15 | SHOULD | yes | low | Real: OWL/XML rename calls `base_at` (full XML rescan from byte 0) per relative IRI occurrence; hits large Protégé files with `xml:base`, rename is infrequent. | M |
| A3-16 | SHOULD | yes | low | Real: opt-in `headers` rescans triples up to 3× per `owl:Ontology` (and double-scans `a`), though most files have 0–1 ontologies; cheap fix via `Curated.header`. | S |
| A3-17 | SHOULD | yes | low | Real: the 1,000-item syntax cap emits an `ERROR` even when all parse diagnostics are `Invalid IRI` warnings; rare (>1,000 warnings), 5-line fix. | S |
| A3-18 | SKIP | yes | low | Too rare and negligible: requires an N-Quads file to spell the same subject IRI with different `\u` escapes in one named graph, and only splits an outline entry. | S |

## MUST FIX

### A3-2. Shared prefix rename breaks dependent SPARQL queries and mixed-scope Turtle files
- **Problem:** Renaming a prefix declared in `prefixes.ttl` never updates sibling SPARQL (`.rq`) queries that depend on that `prefixes.ttl`, leaving them with undeclared prefixes. In Turtle files that use the shared prefix before locally redeclaring it, renaming the shared prefix skips the file completely, and starting a rename on such an inherited use renames the later local declaration instead.
- **Evidence:** `src/ide/navigation.rs:248-273` (SPARQL edits run only for `Target::Iri`, not `Target::Prefix`); `src/features/navigation.rs:606-639` (skips any sibling declaring `old` anywhere; treats local `declares(a, &old)` as owning the cursor even before the first local declaration); `src/features/navigation.rs:669-676`.
- **Fix:** Determine whether the cursor is bound by a local declaration (`declaration_at`) or by `prefixes.ttl`. For a shared prefix rename, rewrite uses up to the first local redeclaration in every dependent Turtle/TriG file and in dependent SPARQL documents sharing that `prefixes.ttl`, checking name collisions across all affected scopes first.

### A3-3. Stale removal/replace diagnostics can delete or corrupt live triples
- **Problem:** `quickfix::for_diagnostic` trusts the client's `Diagnostic` range without verifying that the current document still has that diagnostic's target. After an edit, before refreshed diagnostics arrive, `offset_in` clamps stale columns onto a shorter replacement line and `removal` deletes the entire line, wiping out a valid triple; replace fixes (`unknown-term`, `undescribed-term`, `label-whitespace`) similarly overwrite unrelated text.
- **Evidence:** `src/features/quickfix.rs:370-415` (`unused-prefix`/`duplicate-prefix` and `Replace` branches); `src/features/quickfix.rs:201-211` (`removal` expands to the full line when alone); `src/analysis.rs:828-854` (`offset_in` clamps out-of-range columns).
- **Fix:** Before emitting edits in `for_diagnostic`, verify freshness against the current `Analysis`: for `unused-prefix`/`duplicate-prefix`, require an exact matching `PrefixDecl::span` (and that the prefix is still unused/duplicate); for `Replace` fixes, verify the span still matches a `Ref` or literal string token with the expected text/issue.

### A3-4. JSON-LD decoded `prefix_len` causes wrong spans and a panic in inlay hints
- **Problem:** JSON-LD records `prefix_len` as the colon offset in the decoded string, not the raw JSON source bytes. When a compact IRI prefix contains a JSON escape (e.g. `\u0065`), navigation/highlights select the wrong bytes, and `inlay.rs` slices `&text[start + prefix_len + 1 .. end]` unchecked, panicking if that shifted byte offset lands inside a multibyte UTF-8 character.
- **Evidence:** `src/jsonld/expand.rs:338-354` and `src/jsonld/source.rs:375-388` (store decoded `colon as u32`); `src/features/navigation/jsonld.rs:45-47,60-63`; `src/features/inlay.rs:49-51` (unchecked string slice).
- **Fix:** Compute the source byte offset of the unescaped colon in the raw JSON string when constructing `Form::PName` and `UseKind::Compact` (storing source `prefix_len` and local start, or resolving via the raw JSON token), and use `.get(...)` in `inlay::placed` so malformed/escaped spans can never panic.

### A3-7. Organise prefixes drops prefixes used in a statement under repair
- **Problem:** `Organise prefixes` only checks for syntax errors inside the leading prefix block and collects used prefixes solely from `parsed.prefix_uses`. When a user edits a statement in the body and triggers organise (or saves with organize-on-save), error recovery skips that statement and `organise` deletes its declared prefix—even though `unused-prefix` diagnostics already preserve it.
- **Evidence:** `src/features/refactor.rs:449-466` (checks errors only in `first..region_end` and reads only `a.parsed.prefix_uses`), vs. `src/features/diagnostics.rs:670-691` (lexes `Kind::PName` tokens whenever any parse error exists).
- **Fix:** Extract the recovery-aware used-prefix helper from `src/features/diagnostics.rs:670-691` and use it in `refactor::organise` (or skip pruning unused prefixes whenever `a.parsed.errors` has an error).

### A3-10. Hover on any JSON-LD compact IRI prefix shows a nonexistent project namespace
- **Problem:** Hovering over the prefix part of any compact IRI in JSON-LD (e.g. `ex` in `"ex:label"`) enters the Turtle prefix-hover branch because `prefixes_written` is `true` for `Syntax::JsonLd`. Since JSON-LD leaves `parsed.prefixes` and `parsed.prefix_uses` empty, hover falls back to empty name/namespace and displays `**:** → <> from the project prefixes`.
- **Evidence:** `src/features/hover.rs:72-99` (`Syntax::JsonLd => true`, searches `a.parsed.prefix_uses` and `a.external`); `src/jsonld/mod.rs:29` (`prefixes` and `prefix_uses` stay empty in JSON-LD).
- **Fix:** Handle `Syntax::JsonLd` compact-IRI prefixes (or any `jsonld::term_at(a, offset)`) using `a.source_index`, displaying the context term name, its mapped namespace IRI, and its context origin (this document, workspace context file, or remote context).

### A3-13. Semantic token range requests scan the entire document on every scroll
- **Problem:** `semantic::range` only seeks `p.refs` to `from..to`, while still scanning every token in `a.tokens()`, every entry in `p.prefix_uses`, and all triples twice (allocating a whole-file `type_objects` `FxHashSet` and `implied_kinds` `IriMap`). On targeted 100,000-triple files, every viewport scroll repeats full-document passes and allocations.
- **Evidence:** `src/features/semantic.rs:118-148` (unbounded loops over `a.tokens()`, `p.prefix_uses`, `p.triples` for `type_objects`, and `implied_kinds(p)`); `src/features/semantic.rs:320-341` (`implied_kinds` scans all triples × `SCHEMA_LINKS`).
- **Fix:** Binary-search (`partition_point`) `a.tokens()`, `p.prefixes`, and `p.prefix_uses` to `from..to`; restrict `type_objects` to triples overlapping `from..to` (or cache it); and cache `implied_kinds` lazily on `Analysis` (e.g. `OnceLock<IriMap<u32>>`) so scrolling reuses it without rescanning triples.
