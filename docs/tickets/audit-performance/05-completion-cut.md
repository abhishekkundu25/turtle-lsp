# 05: Completion cuts before it builds

**What to build:** spec "Cut first in completion" (A2-14, A2-15, A2-13,
SPARQL). Delete the unbounded wrappers `prefixed_terms` (~:230),
`namespace_terms` (~:308), `described_candidates` (~:507),
`local_name_candidates` (~:568) in `src/features/completion.rs`; callers pass
`Option<Best>` and a `Fits`; merge `keep_best` (~:416-456) and the inline
copy (~:541-556) into `keep_best_by`. A per-request `Shortener` in
`src/syntax/names.rs` (PN_PREFIX names in `shorten`'s order, borrowing
`split`; `shorten` wraps it); fuzzy runs on the borrowed local name and labels
are built only for kept rows. Do not use `terms_in` (it misses `ex:a:b` and
OBO names). JSON-LD (`src/features/completion/jsonld.rs` ~:109-171):
predicates first, every post-filter (slot fit `fits` ~:293 with `kind_of`
~:277, "IRI not seen", the `@vocab` rule) inside `Fits` before the cut,
namespaces deduped. SPARQL (`src/sparql/features/completion.rs` ~:119-143)
ranks before collecting. A2-13: `ranking.rs` (~:246) dedupes `sh:in`
literals with a hash set and filters before building items.

**Blocked by:** none in phase 2. **Status:** ready-for-agent

Files: **`src/features/completion.rs`** (selection, not ~:131), **`src/features/completion/jsonld.rs`**, **`src/features/completion/ranking.rs`**, `src/syntax/names.rs`, `src/sparql/features/completion.rs`.

- [ ] `src/features/completion.rs`: extend `a_long_list_is_cut_to_what_would_be_shown_anyway` with nested namespaces and a local name holding `:`; a label counter: at most LIMIT+1 plus promoted (today 40,000).
- [ ] `src/features/completion/jsonld.rs`: full list against cut list gives the same first 200.
- [ ] fmt, clippy, lib unit tests, the completion protocol tests.
