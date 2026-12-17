# 09: Completion reads shapes as the validator does

**What to build:** spec decision 9. Findings: `B2/T2/T2-08`,
`B2/T2/T2-09`, `B2/T2/T2-13`. The completion index of shapes
(`DocFacts::shapes`, `src/knowledge/facts.rs` ~:587-717) keeps a shape
with `sh:deactivated true`, and keeps a path only when it is one IRI. A
sequence path is found at request time by `constraint_path`
(`src/features/completion/ranking.rs` ~:729-767), which looks only in the
statement that holds `sh:property` (so a named property shape is missed)
and scans that statement once per property (quadratic).

`PropertyConstraint::path` (~:47-58) becomes the list of IRIs of the path
(one IRI, or the members of a sequence of IRIs; empty when it is neither).
`DocFacts::shapes` reads it through the by-subject map it already builds
(~:590-596) and its nested `list` (~:684-715), and skips a shape or a
property shape that is deactivated, with the validator's rule
(`"true"^^xsd:boolean` only, as `Compiler::is_true`). `constraint_path`'s
scan (about 35 lines) is deleted; `predicates_for` (~:166-171) and
`objects_for` (~:241-246) read the stored path.

**Blocked by:** none. Builds on PR 07 (ticket 07 edits `facts.rs`, ticket
09 edits other hunks of `ranking.rs`). **Status:** done. **Size:** S
(about 60 changed lines, 35 deleted).

Files: `src/knowledge/facts.rs` (~:47-58, ~:587-717), **`src/features/completion/ranking.rs`** (~:161-246, ~:729-767), `src/knowledge/tests.rs` (the oracle `shapes_from_the_model` ~:1212-1355), `test/completion-ranking.test.mjs`.

- [ ] Red first, through the protocol: `test/completion-ranking.test.mjs`, "a deactivated shape requires nothing" (`ex:S sh:deactivated true ; sh:targetClass ex:C ; sh:property [ sh:path ex:p ; sh:minCount 1 ]`: the item `ex:p` has no "required by"; base: `required by ex:S`, first in the list) and "a named property shape with a sequence path offers its last step" (`ex:S sh:targetClass ex:C ; sh:property ex:P . ex:P sh:path ( ex:p ex:q ) ; sh:minCount 1 .`: inside the value of `ex:p`, `ex:q` is offered as required; base: absent). Both fail on the base.
- [ ] Red first: `timing_sequence_paths_rank_in_linear_time` in `src/features/completion/ranking.rs` tests beside `sh_in_literals_are_deduplicated_once_each`: one shape with N inline `sh:property [ sh:path ( ex:p ex:qI ) ]`, N = 1,000 and 2,000, `t(2N) <= 2.2 * t(N)`. Fails on the base (about 4x).
- [ ] Class test: the differential `the_builder_finds_the_shapes_of_the_model_that_target_classes` (`src/knowledge/tests.rs` ~:1412) gets corner rows for `sh:deactivated true`, `false`, `"true"` (a string), on a node shape and on a property shape, and a named sequence path; its oracle reads both from `shacl::model`.
- [ ] Budget: `node bench/perf.mjs --only typed-completion` does not move outside the spread.
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone, `test/completion-ranking.test.mjs`.
