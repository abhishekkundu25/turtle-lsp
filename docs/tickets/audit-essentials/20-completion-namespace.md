# 20: Completion writes the namespace the term uses

**What to build:** spec pattern 2 (A2-1, A2-2), after 10 and 11. A
vocabulary lookup that also returns the namespace the IRI actually has
(`src/vocab.rs` ~:213, from `split_namespace`); completion imports that
namespace and builds the candidate IRI from the in-scope namespace
(`src/features/completion.rs` ~:601-634, ~:841-858;
`src/features/completion/rdfxml.rs` ~:707-728): namespace plus local name
equals the IRI. The unknown-term fix (`src/features/diagnostics.rs`
~:118-119) uses the same lookup. JSON-LD prefix import tests the name against
every term of the active context via `Scope::taken` (`completion/jsonld.rs`
~:104, ~:305-311; `completion.rs` ~:283, ~:851).

**Blocked by:** 10, 11 (`diagnostics.rs` ~:118-125), 09 (`completion/jsonld.rs`). **Status:** ready-for-agent

Files: `src/vocab.rs`, **`src/features/completion.rs`**, `src/features/completion/rdfxml.rs`, **`src/features/completion/jsonld.rs`**, **`src/features/diagnostics.rs`** (~:118-119 only).

- [ ] `src/features/completion.rs` test beside `each_prefix_import_is_made_once_for_all_its_terms`: completing `https://schema.org/Person` imports `https://schema.org/`; the inserted IRI equals the term's IRI.
- [ ] `src/features/completion/jsonld.rs` test beside `adds_the_prefix_to_the_nearest_context`: `{"@context":{"foaf":{"@id":"urn:field","@prefix":false}},"foaf:na|":"Ada"}` adds no second `foaf` key.
- [ ] A diagnostics test: the unknown-term fix for `<https://schema.org/Persn>` writes `https://`.
- [ ] fmt, clippy, lib unit tests, `test/completion*.test.mjs` that cover imports.
