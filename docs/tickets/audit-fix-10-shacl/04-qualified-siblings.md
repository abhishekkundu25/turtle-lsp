# 04: Qualified sibling shapes are found once per parent

**What to build:** spec decision 4. Finding: `A1/A4/A4-12`.
`Compiler::qualified` (`src/shacl/validate.rs` ~:847-891) walks, for each
qualified child, every parent and every `sh:property` value of it, with
`Vec::contains` on a growing list: cubic time and quadratic space at
compile time, before any cancel check. `Compiler` (~:537-548) gets a map
from a parent to the `Rc<[ShapeIx]>` of all its qualified shapes, filled
once; a child with one parent shares it. The evaluation
(`C::Qualified` in `Run::constraint` ~:1484-1528) skips the shape itself
when it asks `conforms_to_any`. The per-child list and the `contains` scan
are deleted.

**Blocked by:** 01 (lock: `Compiler`); runs beside 03 (separate hunks).
**Status:** done. **Size:** S.

Files: **`src/shacl/validate.rs`** (`Compiler` ~:537-548 and its two initialisers, `qualified` ~:847-891, `C::Qualified` ~:1500), **`src/shacl/validate/tests.rs`** (the `Compiler { .. }` literal of `every_constraint_loop_is_metered` ~:1604).

- [ ] Red first: `timing_disjoint_qualified_siblings_compile_in_linear_time` in `src/shacl/validate/tests.rs` beside `timing_equals_over_large_value_sets_is_linear`: N property shapes with `sh:qualifiedValueShapesDisjoint true` under one node shape, N = 1,600 and 3,200, `t(2N) <= 2.2 * t(N)` (best of three). Fails on the base (about 6.5x).
- [ ] The W3C case `qualifiedValueShapesDisjoint-001` passes (`cargo test --test w3c_shacl`); a new unit test with two parents of one child gives the union of the siblings.
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone with `--test-threads=1`.
