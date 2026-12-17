# 10: The shape lint knows a path stated in another file, and reads each file once

**What to build:** spec decision 10. Findings: `A1/S7/S7-7`,
`B2/T5/b2-T5-7`. In `lint` (`src/features/shacl_lint.rs` ~:112-289) the
"missing path" check asks `path_elsewhere` (~:317-329) but the "this is a
node shape" arm (~:163-179) does not, so a property shape whose `sh:path`
is in another file gets `shacl-misplaced`. And `path_elsewhere` scans every
triple of each describing document for each lookup, the current file
included.

`path_elsewhere` becomes a method of `Ctx` (~:60-65) with a map from a
described document to the set of its subjects that have `sh:path`, built
once per document (the pattern of `skos_structure::orphans`). The node arm
asks it too. `shacl-misplaced` joins `NEEDS_INDEX` (~:28-36), as
`shacl-missing-path` is there for the same reason.

**Decision 10-F (local): recommended "yes, `shacl-misplaced` waits for the
index".** It also holds back the local finding "a `sh:NodeShape` cannot
have `sh:path`" until the index is ready. If the maintainer does not want
that, then that local finding gets its own code and only the cross-file
arm waits.

**Blocked by:** none. Builds on PR 07 (ticket 08 edits ~:330-361 of the
file). **Status:** done. **Size:** S.

Files: **`src/features/shacl_lint.rs`** (`NEEDS_INDEX` ~:28-36, `Ctx` ~:60-65, `lint` ~:154-179, `path_elsewhere` ~:317-329), `test/shacl-lint.test.mjs`.

- [ ] Red first: `test/shacl-lint.test.mjs`, "a property shape whose path is in another file is not a node shape": `a.ttl` `ex:PS sh:targetClass ex:C ; sh:minCount 1 ; sh:maxCount 1 .`, `b.ttl` `ex:PS sh:path ex:name .`: no `shacl-misplaced` on `a.ttl` after the index is ready. Fails on the base (two warnings).
- [ ] Red first: `timing_the_shape_lint_reads_a_file_once_for_its_shapes` in `src/features/shacl_lint.rs` tests beside `a_misplaced_parameter_written_two_times_is_marked_twice`: N `ex:sI a sh:PropertyShape .`, N = 8,000 and 16,000: N `shacl-missing-path` findings and `t(2N) <= 2.2 * t(N)`. Fails on the base (about 3.5x).
- [ ] Class test (lint and validator agree): for every shape node of the SHACL fixtures, when the lint treats it as a node shape, `shacl::model` over all files has no `sh:path` for it.
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone, `test/shacl-lint.test.mjs`.
