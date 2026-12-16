# 08: The Turtle slot comes from one walk of the statement

**What to build:** spec decision 5, "Slot". Findings: `A1/S8/S8-1`,
`A1/S8/S8-5`, `B1/S8/B5`, `B2/T2/T2-18`, `B2/T2/T2-03`. `slot_at`
(`src/features/completion.rs` ~:901-943) reads the token before the cursor
and its recorded role, so a token with no reference (after a SPARQL-style
directive, after an undeclared prefix, inside an unfinished `<<`) falls to
a default arm. It becomes one forward walk over the tokens of the
statement that holds the cursor: from the statement's start (after the
previous `.`, a directive's end, `{` or `}`), with a stack for `[ ]`,
`( )`, `<< >>` and `{ }` and a count of terms on each level. The slot is
the state at the cursor:

| Where | Slot |
|---|---|
| after a `PREFIX`, `BASE` or `VERSION` line (S8-1) | subject |
| second and later items of `( … )` (S8-5) | object |
| after a predicate, whatever its prefix resolves to (S8-5) | object |
| inside `<< … >>`: first, second, third term (B5) | subject, predicate, object |
| after `>>` at statement level (B5) | predicate |
| first term inside a TriG `{ }` (T2-18) | subject, with no directive keywords |
| after `^^` (T2-03) | datatype, with no keywords |

The keyword match in `complete_in` (~:243-252) reads the two new facts
(graph interior, datatype) from the slot.

**Blocked by:** none. **Status:** todo. **Size:** M.

Files: **`src/features/completion.rs`** (~:76-83 `Slot`, ~:243-252, ~:901-943 and tests; ticket 07 edits ~:150-205 and ~:829-841), `test/trig.test.mjs`, `test/completion-ranking.test.mjs` (run only).

- [ ] Red first: one table test in `src/features/completion.rs`, `the_slot_follows_the_statement`, a row per line of the table above with the items that prove the slot (a class offered or not, `a` offered or not, `true` offered or not, `@prefix` offered or not). Each row fails on the base; the rows are the triggers of `SP/audit2/fable/S8.md` (S8-1, S8-5), `SP/audit3/batch1/S8.md` (B5) and `SP/audit3/batch2/T2.md` (T2-18, T2-03).
- [ ] The existing slot tests of the module and `test/completion-ranking.test.mjs` pass unchanged.
- [ ] `timing_completion_at_the_end_of_a_long_statement_scales_linearly` (one subject with N and 2N objects, completion after the last comma; `t(2N) <= 2.2 * t(N)`).
- [ ] `test/trig.test.mjs`: no directive inside a graph block, over the protocol.
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone, `test/trig.test.mjs`, `test/completion-ranking.test.mjs`, `test/latency.test.mjs`, `cargo test --test chaos`.
