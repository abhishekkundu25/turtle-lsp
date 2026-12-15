# 15: Three lints read the same data wherever it is written

**What to build:** spec decision 7, "Lints". Findings: `B1/S2/S2b-6`,
`A1/S8/S8-7`, `A1/A4/A4-17`.

- **S2b-6.** The SPARQL `undescribed-term` lint takes every reference
  (`src/sparql/features/diagnostics.rs` ~:72-90, the `uses` closure). The
  structure already marks graph names, SERVICE endpoints and LOAD sources
  with `TermRole::Graph` (`src/sparql/structure.rs` ~:1044, ~:1159, `add_ref(.., TermRole::Graph, ..)`); they are
  left out of the uses given to `lint::undescribed` (`unknown-term` and
  `deprecated-term` keep them).
- **S8-7.** `Checks::missing` (`src/features/curation.rs` ~:305-359) reads
  this document's four label and comment properties itself (~:309-317)
  and the other documents through indexes that also count `sh:name` and
  `dcterms:description` (~:351-355). It reads this document through the
  same `a.label` and `a.comment_en`.
- **A4-17.** `Structure::label_overlap`
  (`src/features/skos_structure.rs` ~:149-169) admits IRI subjects only.
  A concept is keyed by IRI or by (document, blank-node id), and the
  warning names a blank node readably.

**Blocked by:** 02 (same function in `sparql/features/diagnostics.rs`).
**Status:** todo. **Size:** S.

Files: **`src/sparql/features/diagnostics.rs`** (~:72-90, after 02), `src/features/curation.rs` (~:300-359 and tests), `src/features/skos_structure.rs` (~:149-169 and tests), `test/label-lints.test.mjs` is NOT edited (PR 08 owns it): protocol cases go in `test/lint.test.mjs`.

- [ ] Red first: `src/sparql/features/diagnostics.rs` test `a_graph_name_is_no_undescribed_term` (`SELECT * { GRAPH <urn:g> { ?s ?p ?o } SERVICE <http://example.org/sparql> { } }` and `LOAD <urn:x>`: no `undescribed-term`; a term in a triple pattern still gets one). Fails on the base.
- [ ] Red first: `src/features/curation.rs` test `sh_name_counts_as_a_label_in_the_same_file` (one file with `sh:name` only: no `missing-label`; the same statement moved to a second file: the same answer). Fails on the base.
- [ ] Red first: `src/features/skos_structure.rs` test `a_blank_concept_with_overlapping_labels_is_reported`.
- [ ] `timing_20000_typed_concepts_are_not_quadratic` and `timing_many_spaced_labels_are_not_quadratic` pass unchanged.
- [ ] fmt, clippy, lib unit tests, `test/lint.test.mjs`, `test/label-lints.test.mjs`, `test/sparql.test.mjs`.
