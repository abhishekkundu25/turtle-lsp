# 08: A result on a literal focus node is shown in the data file

**What to build:** spec decision 8. Finding: `A1/S7/S7-13`. A literal
focus node (`sh:targetObjectsOf`, `sh:targetNode "x"`) has no definition
and no reference, so `Placer::described`
(`src/features/shacl_validate.rs` ~:852-894) answers `None` for
`Term::Value` and the result lands on the constraint in the shapes file.
`check data.ttl` then filters it out and exits 0. The `Term::Blank` arm
already finds the first workspace triple that has the node as its object
(~:882-885); the `Term::Value` arm uses the same tail. A triple whose
predicate is in the `sh:` namespace is passed over, so that a literal that
is also a parameter value is not placed in the shapes file.

**Blocked by:** none (lock: 07 edits other functions of the file).
**Status:** done. **Size:** S (about 10 lines).

Files: **`src/features/shacl_validate.rs`** (`Placer::described` ~:866-892), **`test/cli.test.mjs`**.

- [ ] Red first: `a_literal_focus_node_is_placed_on_its_data_triple` in `src/features/shacl_validate.rs` tests beside `violation_on_the_triple_with_related_shape`: `ex:CodeShape a sh:NodeShape ; sh:targetObjectsOf ex:code ; sh:pattern "^[a-z]+$" .`, `data.ttl` with `ex:a ex:code "ok", "BAD1" .`, dataset `d.nt` with `"BAD2"`: one result on `"BAD1"` in `data.ttl`, one on `"BAD2"` in `d.nt`. Fails on the base (both on `sh:pattern` in `shapes.ttl`).
- [ ] Red first: `test/cli.test.mjs`, "check: a violation on a literal focus node fails the data file" beside "check: a SHACL violation is reported at the triple's line": `check data.ttl d.nt` exits 1. Fails on the base (exit 0).
- [ ] Class test: over the SHACL fixtures of `test/fixtures`, every result whose focus node is the object of a workspace data triple is in a data document.
- [ ] fmt, clippy, lib unit tests, `timeout 120 node --test --test-timeout=30000 test/cli.test.mjs`, `test/shacl-validate.test.mjs`.
