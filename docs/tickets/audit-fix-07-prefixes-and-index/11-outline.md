# 11: The outline is bounded and follows the parse

**What to build:** spec decision 7, "Outline". Findings: `A1/A4/A4-20`,
`A1/A4/A4-16`, `A1/S3/S3-02`.

- **A4-20.** `document_symbols` (`src/features/symbols.rs` ~:90-165)
  formats every type of the subject, and scans them again for the kind,
  for each statement of that subject (the `detail` closure ~:95-105,
  `kind_for` ~:13). Kind and detail are computed once per subject.
  **Decision D7(d):** recommended, the detail is the label, else the first
  3 types and `, … (+N)` for the rest. If the maintainer picks another
  cap, one constant and the README line change.
- **A4-16.** `quad_symbols` (~:170-240) groups N-Quads statements by the
  token text (~:188-189, ~:232-235); it groups by the parsed IRI or
  blank-node identity and shows the first spelling.
- **S3-02.** `jsonld::to_rdf::node` (`src/jsonld/to_rdf.rs` ~:323-343)
  records `GraphBlock.statements` as indexes while statements are pushed;
  `sort_statements` (~:102-128) then renumbers the statements and not the
  graphs. The ranges are set after the sort (from the new indexes), and
  `out.graphs` is in text order.

**Blocked by:** 07 (the kind function that this ticket caches per subject).
**Status:** done.
**Size:** M.

Files: **`src/features/symbols.rs`** (~:90-165, ~:170-240 and tests), **`src/jsonld/to_rdf.rs`** (~:102-128, ~:323-343; PR 09 edits ~:269-284), `test/display.test.mjs`, `test/nquads.test.mjs`.

- [ ] Red first: `src/features/symbols.rs` test `the_outline_of_a_subject_with_many_types_stays_small` (the A4-20 input of `SP/audit2/astra/A4.md`: one subject, 200 types, 500 statements; the serialized `documentSymbol` answer is under 100 KB). Fails on the base (about 11 MB).
- [ ] The detail text for 1, 3 and 5 types is the literal the decision names (`a:T1, a:T2, a:T3, … (+2)`).
- [ ] Red first: `an_nquads_subject_is_listed_once_whatever_its_spelling` (one subject written plainly and with a `\u` escape).
- [ ] Red first: `src/jsonld/to_rdf.rs` (or `src/features/symbols.rs`) test `a_property_after_graph_stays_outside_the_graph_in_the_outline` (the S3-02 input: a nested node or `@included` after `@graph`).
- [ ] `timing_the_outline_of_a_20000_graph_trig_file_is_quick` passes unchanged; `node bench/perf.mjs --only document-symbol-rss` stays within its 1.3 ratio (figures in the PR description).
- [ ] `test/display.test.mjs` and `test/nquads.test.mjs`: one case each over `textDocument/documentSymbol`.
- [ ] fmt, clippy, lib unit tests, `timing_` tests alone, the two Node files, `cargo test --test jsonld_oracle`, `cargo test --test w3c_jsonld`.
