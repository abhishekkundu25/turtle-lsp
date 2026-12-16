# 05: An RDF fix needs the finding it was made for, and writes a name that reads back

**What to build:** spec decision 2, RDF half. Findings: `A1/A4/A4-13`,
`B2/T3/b2-T3-1`, `B2/T3/b2-T3-2`, `B2/T3/b2-T3-3`.

- **Live finding (A4-13).** `Fixer` (`src/features/quickfix.rs`) gets a
  lazy cell beside `flagged` (~:243-247): the `Replace` findings the
  document has now, as (code, span, replacement), from
  `diagnostics::vocabulary_terms`, the lint and `curation::whitespace`
  (~:627). The `unknown-term`, lint and `label-whitespace` arms (~:505-533)
  ask it; `Fixer::written` (~:276-279) is deleted.
- **Prefixed replacement (b2-T3-3).** In `vocabulary_terms`
  (`src/features/diagnostics.rs` ~:116-131) the arm `(Some(p), _)` writes
  `p:` and the target IRI minus the namespace `p` is bound to at the use
  (the use's IRI minus its written local name), not the vocabulary's whole
  local name. A replacement equal to the written text attaches no fix.
- **JSON-LD replacement (b2-T3-2).** For a bare use (`bare_replacement`,
  ~:181-187, from `jsonld_term_uses`, ~:806-836) the proposed spelling is
  expanded in the context at the use (`a.source_index`); when it does not
  give the target IRI, the full IRI is written.
- **JSON-LD key collision (b2-T3-1).** A replacement in a key is compared,
  decoded, with the other keys of its object (`jsonld::json::path_to`,
  PR 01) and with the other replacements proposed in that object; on a
  collision neither use gets a fix.

**Blocked by:** `jsonld::json::path_to` from PR 01 (its ticket 06) (decoded sibling keys of
the object at an offset). **Status:** todo. **Size:** M.

Files: **`src/features/quickfix.rs`** (~:243-290, ~:505-533 and tests), **`src/features/diagnostics.rs`** (~:116-131, ~:181-187, ~:806-836 and tests; PR 07 edits ~:652), `test/unknown-term.test.mjs`, `test/label-lints.test.mjs`.

- [ ] Red first: `src/features/quickfix.rs` test `a_label_fix_replayed_on_a_literal_that_is_no_label_gets_no_fix`, beside `a_diagnostic_of_an_older_text_gets_no_fix` (~:1249): the diagnostics of `ex:a rdfs:label " x " .` replayed on `ex:a ex:code  " x " .` laid out so that the literal keeps its range. Fails on the base.
- [ ] Red first: `src/features/diagnostics.rs` test `a_spelling_fix_never_writes_a_key_the_object_has` (`{"@context":{"@vocab":"http://schema.org/"},"name":"a","nam":"b"}`: no fix data on `nam`); and two misspellings of one term in one object: neither has fix data.
- [ ] Red first: `a_jsonld_spelling_fix_expands_to_the_suggested_iri` (a context that defines the suggested word as another term: the replacement is the full IRI).
- [ ] Red first: `a_prefix_that_holds_the_start_of_the_term_is_not_repeated` (the b2-T3-3 trigger from `SP/audit3/batch2/T3.md`; the replacement expands to the suggested IRI under `Scope::at`).
- [ ] Protocol: `test/unknown-term.test.mjs` and `test/label-lints.test.mjs` each gain the replayed-diagnostic case over `textDocument/codeAction`; `test/unknown-term.test.mjs` also the JSON-LD key-collision case (`test/jsonld.test.mjs` is not edited: PR 09 adds its tests there).
- [ ] fmt, clippy, lib unit tests, the two Node files, `test/jsonld.test.mjs`, `test/cli.test.mjs`, `cargo test --test chaos`.
