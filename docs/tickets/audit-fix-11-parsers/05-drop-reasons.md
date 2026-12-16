# 05: A dropped JSON-LD value says the right reason, about the right IRI

**What to build:** spec decision 5. Findings: `A1/S3/S3-12`,
`A1/S3/S3-13`.

- S3-12: IRI expansion gives nothing for two reasons, a keyword-like word
  (`@foo`) and a term mapped to `null`. The key path tells them apart
  (`src/jsonld/expand.rs`, `entries` ~:716-725); the `@type` value
  (`keyword` ~:849) and `@id` (`id` ~:1345-1360) always say "looks like a
  keyword". One four-line helper `null_reason(s)` (the lines of
  ~:720-724) serves the three sites.
- S3-13: for an invalid IRI the lint parses the text at the span
  (`src/jsonld/lint.rs`, `dropped` ~:61-109), which for a term is the
  term's name: "Invalid IRI 'name': No scheme found". `dropped` takes the
  `SourceIndex` and reads the expanded IRI of the use at that span
  (`use_at`, `src/jsonld/source.rs` ~:228-232). `Dropped` is not changed
  (it is `Copy`). The caller is `jsonld_lints`
  (`src/features/diagnostics.rs` ~:709).

**Blocked by:** 02 (lock: `expand.rs`, `lint.rs`). Builds on PR 09
(`SourceIndex`). **Status:** todo. **Size:** S (about 30 lines).

Files: **`src/jsonld/expand.rs`** (~:716-725, ~:849, ~:1345-1360), **`src/jsonld/lint.rs`** (`dropped` ~:61-109), `src/features/diagnostics.rs` (~:709, one call), `tests/jsonld_lints.rs`.

- [ ] Red first, `src/jsonld/lint.rs` tests: `a_type_or_vocab_value_mapped_to_null_is_not_reported` beside `keyword_like_is_reported_and_null_terms_are_not` (`{"@context": {"@vocab": "http://example.org/", "gone": null}, "@id": "http://example.org/a", "@type": "gone", "p": 1}`: no finding; base: "'gone' looks like a keyword…") and `an_invalid_iri_from_a_term_names_the_iri` beside `dropped_keys_iris_and_tags_at_their_spans` (`"name": "http://exa mple.org/name"`: the message names that IRI and its parse error; base: "Invalid IRI 'name': No scheme found…"). Both fail on the base.
- [ ] Class test in `tests/jsonld_lints.rs`: a table over every place a string is IRI-expanded (key, `@id`, `@type`, a `@vocab`-coerced value, a type map key): a null-mapped term gives no finding, an `@word` gives the keyword finding; and for every `invalid-iri` finding of the fixtures the message holds the IRI the index records at the span.
- [ ] fmt, clippy, lib unit tests, `cargo test --test jsonld_lints`, `test/jsonld.test.mjs`.
