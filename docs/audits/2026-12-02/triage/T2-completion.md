# Triage: A2 Completion

| ID | verdict | verified | corrected severity | one-line reason | effort |
|---|---|---|---|---|---|
| A2-1 | MUST | yes | high | `written` (and `rdfxml::qname`) imports `v.namespace` instead of the IRI's actual alias namespace (`https://schema.org/` -> `http://schema.org/`), and `local_name_candidates_where` drops the declared alias `ns`, inserting wrong IRIs. | S |
| A2-2 | MUST | yes | medium | `context_prefixes` omits non-prefix terms (including ordinary JSON-LD property terms like `schema`/`time`/`org` or `@prefix: false`), so importing a catalogue prefix inserts a shadowed duplicate key in `@context`. | S |
| A2-3 | MUST | yes | high | `embedded::completion` escapes only `\n` in short strings and ignores quotes, backslashes, and `\r`, so `sh:in` literals or escaped SPARQL text close or corrupt the enclosing Turtle string. | S |
| A2-4 | SHOULD | yes | low | JSON-LD completion inserts decoded term names raw between quotes; real, but requires a term name containing `"` or `\`, and escaping via `serde_json::to_string` is trivial. | S |
| A2-5 | SHOULD | yes | medium | `Lit::offset` rescans from byte 0 per token/edit, making `semantic_tokens` quadratic on very long embedded queries; 50 KB queries are rare, but an unescaped fast path and monotonic/indexed lookup are cheap. | S |
| A2-6 | SHOULD | yes | low | `word_end` stops at `.`, `%`, and `\` unlike `word_start`, leaving suffixes like `.old` attached when completing mid-token in dotted or escaped names; rare and cheap to fix. | S |
| A2-7 | SHOULD | yes | medium | `is_bare_token` includes `:` while `TokenKind::Colon` switches to `Expect::Value`, so unquoted keys eat a trailing `:` or suppress `pfx:local` completion; real and cheap, though JSON keys are usually quoted. | S |
| A2-8 | SHOULD | yes | low | `rdfxml::elements` checks `rdf:Description` but not `grammar::RESERVED_ELEMENTS`; only fires if another workspace file uses a syntax name like `rdf:about` as a predicate or class, and the fix is a few lines. | S |
| A2-9 | SKIP | yes | low | By design and pinned by unit test (`ofn.rs:627`): avoids adding a duplicate `Prefix` error when the header already declares that prefix with an invalid IRI. | S |
| A2-10 | SKIP | yes | low | By design (`ranking.rs:689` limits domain lookup to the class's own vocabulary); indexing all bundled vocabularies would eagerly parse `vocab.tsv` and spam completions with unrelated vocabularies (`bibo`, `dash`, `dbo`, `org`). | S |
| A2-11 | SHOULD | yes | low | `jsonld::scan` does not suppress completion inside `@type: "@json"` values and falls back to the outer scope, offering RDF keys and context edits; real, but `@json` literals are uncommon. | M |
| A2-12 | MUST | yes | medium | Every Turtle completion scans all triples for embedded queries before checking `Kind::String`, and a query hit rescans and builds a full-document subject `FxHashMap` on every keystroke. | S |
| A2-13 | SHOULD | yes | medium | `ranking::objects_for` deduplicates `sh:in` literals with linear `.iter().any(...)`, which is quadratic up to the 10k list cap; huge literal enumerations are uncommon, and a `FxHashSet` fix is 3 lines. | S |
| A2-14 | MUST | yes | medium | `described_candidates_best` shortens every described IRI across all prefixes before `fuzzy`, doing millions of prefix checks and ~100k discarded `String` allocations per unqualified keystroke at 100k-triple scale. | M |
| A2-15 | MUST | yes | medium | `jsonld.rs` still calls unbounded `prefixed_terms`/`namespace_terms` instead of `Best`+`Fits`, allocating tens of thousands of candidates and strings before filtering and truncating to 200 on every keystroke. | M |

## MUST FIX

### A2-1. Vocabulary alias rewrites IRI namespace
- **Problem**: Accepting a ranked completion for an alias namespace (such as `https://schema.org/Person`) declares the vocabulary's primary namespace (`http://schema.org/`), silently emitting a different IRI. Conversely, local-name search with a declared HTTPS alias binds `Candidate.iri` to the primary HTTP namespace, breaking ranking and deduplication.
- **Evidence**: `src/features/completion.rs:848-856` (`written`), `src/features/completion.rs:601-634` (`local_name_candidates_where`), `src/features/completion/rdfxml.rs:722-728` (`qname`), `data/vocab.tsv:17057`.
- **Fix**: Split `iri` with `split_namespace(iri)` in `written` and `rdfxml::qname` and import the actual `ns` instead of `v.namespace`. In `local_name_candidates_where`, preserve the in-scope `ns` alongside `v` when building `Candidate.iri`, `detail`, and calling `fits`.

### A2-2. JSON-LD prefix import duplicates an existing non-prefix term
- **Problem**: Any JSON-LD term in `@context` whose `prefix` flag is `false` (ordinary property terms like `schema`, `time`, or `org`, or `@prefix: false` terms) is excluded from `context_prefixes`. Completing a catalogue prefix or local name with that name inserts a duplicate key at the start of `@context`, causing `json-duplicate-key` and leaving the inserted compact IRI shadowed by the existing term.
- **Evidence**: `src/features/completion/jsonld.rs:104`, `109`, `136`, `149`, `189-205`, `305-311`; `src/jsonld/context_edit.rs:135-142`, `185-196`.
- **Fix**: Do not propose a prefix import when `ctx.term(p).is_some()` (treat taken term names as unavailable for auto-import in `jsonld::complete`, falling back to skipping the import candidate or writing the full IRI).

### A2-3. Embedded SPARQL edits break or corrupt the enclosing Turtle literal
- **Problem**: When mapping SPARQL completion edits into a SHACL query literal, only `\n` is escaped for single-quoted strings. Inserting a `sh:in` literal (e.g. `"red"`), quotes, backslashes, or `\r` closes a short Turtle string or loses an escape level inside both short and triple-quoted Turtle strings.
- **Evidence**: `src/features/embedded.rs:482-505`; `src/features/completion/ranking.rs:246-255`; `src/sparql/features/completion.rs:152-155`, `629`.
- **Fix**: Escape `t.new_text` for the actual enclosing Turtle delimiter (`"`, `'`, `"""`, `'''`), always escaping `\` (and quotes/newlines/CR/closing-triple-quote edges as required by that delimiter), for both `Edit`/`InsertAndReplace` and `additional_text_edits`.

### A2-12. Every Turtle completion scans all triples for embedded queries
- **Problem**: `complete_in` calls `embedded::completion` before checking whether the cursor is inside a `Kind::String` token, scanning all 100k triples on every ordinary keystroke. When inside an embedded query, `embedded::at` calls `query_triples` twice and builds a whole-document subject `FxHashMap` (`Index::new`) before checking the embedded parse cache.
- **Evidence**: `src/features/completion.rs:131-140`; `src/features/embedded.rs:174-186`, `261-271`, `406-419`.
- **Fix**: Check whether `offset` falls inside a `Kind::String` token via `a.tokens().partition_point(...)` at the start of `embedded::holding` (or before calling `embedded::completion`). For single-query lookup in `embedded::at`, avoid `Queries::new`/`Index::new` and fetch `sh:prefixes` for that one subject directly (or cache query-triple indices on `Analysis`).

### A2-14. Unqualified Turtle completion shortens every described IRI across all prefixes
- **Problem**: On every non-empty unqualified keystroke in Subject, Object, or Class position, `described_candidates_best` calls `shorten(&iri, prefixes)` for every described IRI in `Knowledge` before running `fuzzy`. At 100k described terms and 30–40 prefixes, this performs millions of prefix checks and allocates ~100k heap `String`s only to discard almost all of them.
- **Evidence**: `src/features/completion.rs:519-559`; `src/syntax/names.rs:87-104`.
- **Fix**: Iterate namespaces in `prefixes` via `k.terms_in(ns)` (checking `is_described`), test `fuzzy(typed, local)` and `is_pn_local(local)` on borrowed `&str` before any allocation, resolve longest-namespace tie-breaking only for matches, and allocate labels only for the top `LIMIT + 1` (plus promoted) winners.

### A2-15. JSON-LD completion builds unbounded namespace candidates before filtering
- **Problem**: Unlike Turtle, OFN, and RDF/XML (which use `Best` and `Fits` to bound allocations), `jsonld::complete` calls unbounded `prefixed_terms` and `namespace_terms` across `@vocab` and every context prefix, allocating full `Candidate`s and cloning every IRI into `seen` before filtering term kinds and truncating to 200.
- **Evidence**: `src/features/completion/jsonld.rs:109`, `130`, `139`, `154-158`; `src/features/completion.rs:230-238`, `308-317`, `392-408`.
- **Fix**: Compute `ranking::predicates_for` before candidate collection, pass `Some(best)` and a `Fits` predicate into `prefixed_terms_where` and `namespace_terms_best`, and deduplicate repeated namespaces in the `prefixes` loop (matching `ofn.rs` and `rdfxml.rs`).
