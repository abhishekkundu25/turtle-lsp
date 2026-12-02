# 17: A dataset validates the shared nodes it reaches

**What to build:** spec pattern 7 (A7-2), after 16. Per shape in
`src/shacl/validate.rs` (`focus_nodes`, `among` ~:1712-1745, ~:1857,
~:1933-1938): a shape whose paths are all predicates and whose constraints
check only values keeps the endpoint filter; bounded paths, sequences and
nested shapes walk backwards with `incoming` from the dataset endpoints to the
path depth with a node cap; `sh:sparql`, a closure path, `sh:class` while the
dataset adds `rdfs:subClassOf`, a dataset that adds shapes, or a walk past
its cap validate without the filter. In `src/features/shacl_validate.rs`
(~:478-486, `Placer::location` ~:679-687): a result on a shared focus is
placed at the dataset endpoint that reached it, with related information at
the focus.

**Blocked by:** 16 (and 04, 05 for `shacl_validate.rs`). **Status:** ready-for-agent

Files: **`src/shacl/validate.rs`**, `src/shacl/validate/tests.rs`, **`src/features/shacl_validate.rs`**.

- [ ] `src/features/shacl_validate.rs` test beside `a_dataset_shows_only_the_results_its_data_changes`: shared `ex:alice ex:manager ex:bob` and a shape `sh:targetNode ex:alice; sh:property [ sh:path (ex:manager ex:email); sh:maxCount 0 ]`; a TriG dataset adds `ex:bob ex:email "b"`: one violation, placed in the dataset.
- [ ] The cost tests beside it (~:1769, ~:1787) stay green.
- [ ] fmt, clippy, lib unit tests, `test/shacl-validate.test.mjs`, the dataset protocol tests.
