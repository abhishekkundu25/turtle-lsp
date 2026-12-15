# 07: The shared shapes are compiled once for all datasets

**What to build:** spec decision 7. Findings: `A1/S7/S7-11`,
`A1/S7/S7-12`. With N dataset files, `validate_unit`
(`src/features/shacl_validate.rs` ~:475-588) asks every shared document
again whether it has shapes (~:485-491), and `report_known`
(`src/shacl/validate.rs` ~:2098-2156) builds the shape model and compiles
every root shape again for each dataset.

- `Shared` (~:424-455) computes "a shared document has shapes" once.
- The compile part of `report_known` (~:2109-2130) becomes
  `pub(crate) fn compile(g) -> Compiled` (`Compiled` holds the model, the
  compiled shapes, the roots and the compile failures). `Shared` builds it
  once, lazily; `validate_dataset` (~:2064-2083) reuses it when the overlay
  adds no shape triple, and compiles fresh otherwise.
- `Added::new` (`src/shacl/validate/scope.rs` ~:36-55) must also count as a
  shape triple one whose object is an `sh:` IRI (a dataset that types a new
  node `sh:NodeShape` or `sh:ConstraintComponent`); without that the reuse
  is unsound.
- `validate_report` keeps its `pub` signature (`src/lib.rs` lists it).

**Blocked by:** 03, 04, 06 (lock: `Compiler`, `Run` initialiser,
`report_known`), 18 (lock: ~:2129). Builds on PR 04 (ticket 17
reshapes `shacl_validate.rs` first, and ticket 19 too if it was built there;
line numbers move. If PR 04's ticket 19 moved to PR 12, it is built after
this PR is merged, and this ticket does not wait for it). **Status:** todo.
**Size:** M.

Files: **`src/shacl/validate.rs`** (`report_known` ~:2098-2160, `validate_dataset` ~:2064-2083), `src/shacl/validate/scope.rs` (~:36-55), **`src/features/shacl_validate.rs`** (`Shared` ~:424-455, `validate_unit` ~:485-536), **`src/shacl/validate/tests.rs`**.

- [ ] Red first (S7-12), `src/features/shacl_validate.rs` tests beside `two_hundred_datasets_index_no_more_than_their_own_triples`: `timing_datasets_do_not_recompile_the_shared_shapes`: N `.nt` datasets and N node shapes in the shared files (both grow: the base cost is shapes x datasets), N = 200 and 400, `t(2N) <= 2.2 * t(N)`. Fails on the base (about 4x).
- [ ] Red first (S7-11), same place: `timing_datasets_do_not_ask_every_shared_document_for_shapes`: N `.ttl` documents and N `.nt` datasets, three shapes in the one file that sorts last (so that the scan never stops early and compiling is cheap), N = 2,000 and 4,000, `t(2N) <= 2.2 * t(N)`. Fails on the base (about 4x; the audit measured 4 s at N = 8,000).
- [ ] Class test beside `a_dataset_shows_only_the_results_its_data_changes`: `a_reused_compile_gives_the_results_of_a_full_compile`: for datasets that add no shape triple, that add `a sh:NodeShape`, and that add `a sh:ConstraintComponent`, the results equal those of `validate_report` over the shared graph plus the dataset.
- [ ] A compile failure of a shared shape is still shown once, not once per dataset.
- [ ] Budget: `node bench/perf.mjs --only check-cli` (row `check-workspace`) does not get slower (same machine, 5 alternating runs, inside the spread).
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, `cargo test --test w3c_shacl`, `cargo test --test memory_growth`, `test/shacl-validate.test.mjs`.
