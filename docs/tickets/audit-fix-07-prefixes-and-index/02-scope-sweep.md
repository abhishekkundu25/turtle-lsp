# 02: A pass over a query keeps one scope

**What to build:** spec decision 1, `Scope` and `Sweep`. SPARQL
diagnostics, code actions and the term rename are linear in prefixes plus
references. Findings: `A1/S2/S2-1`, `A1/A1/A1-11`, `B2/T1/b2-T1-7`. In
`src/features/prefixes.rs`: `Scope::write` (~:98) uses an owned reverse
index (namespace to preferred name, built by the function `Shortener::new`
uses, on first write, and cleared when a declaration is added; a
`Shortener<'a>` borrows its map and cannot be stored in the `Scope` that
owns the map); `Sweep` (~:106-145)
gets a constructor for a `SparqlAnalysis` that applies each `PREFIX` line
as the offsets pass it. Callers that build `Scope::in_query` (~:69-82) per
reference move to the sweep: the `runs` loop of SPARQL diagnostics
(`src/sparql/features/diagnostics.rs` ~:95-115: one walk in text order,
uses grouped by run in the same pass); `shortenable`
(`src/sparql/features/actions.rs` ~:296-316) and the "is anything
shortenable" test for the lazy action (~:196-210), which stops at the
first match; `sparql_term_edits` (`src/sparql/features/rename.rs`
~:299-322). The Turtle rename (`src/features/navigation.rs` ~:958) already
sweeps and gets linear through `Scope::write`; that file is not edited.

**Blocked by:** 01. **Status:** todo. **Size:** M.

Files: **`src/features/prefixes.rs`** (~:17-145), **`src/sparql/features/diagnostics.rs`** (~:95-115), **`src/sparql/features/actions.rs`** (~:196-210, ~:296-316; PR 08 edits ~:29-160), **`src/sparql/features/rename.rs`** (~:299-322; PR 09 edits ~:21-34 and ~:163-232).

- [ ] Red first: `src/sparql/features/diagnostics.rs` test `timing_an_update_with_a_prologue_per_operation_is_linear` (N and 2N operations, each with its own `PREFIX` line and one use; `t(2N) <= 2.2 * t(N)`). Fails on the base.
- [ ] Red first: `src/sparql/features/actions.rs` test `timing_code_actions_with_many_prefixes_and_iris_are_linear`, beside `timing_the_fixes_of_many_undeclared_uses_take_linear_time` (~:720).
- [ ] Red first: `src/sparql/features/rename.rs` test `timing_a_term_rename_under_many_prefixes_is_linear` (N uses and N prefixes, then 2N of both; through `rdf_term_rename`), and the Turtle twin in `src/features/navigation.rs` tests is NOT added here (PR 09 owns that file): the Turtle case is asserted in `src/features/prefixes.rs` tests through `Sweep::at(..).write(..)` over N uses.
- [ ] Behaviour unchanged: `src/features/prefixes.rs` `scope_holds_the_declarations_above_the_offset` (~:541) gains the query form (a use between two `PREFIX ex:` lines is written with the first); `test/sparql-actions.test.mjs`, `test/sparql-rename.test.mjs`, `test/sparql.test.mjs` pass unchanged.
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, the three Node files, `cargo test --test chaos`.
