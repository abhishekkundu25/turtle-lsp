# 04: One fixer per query; a stale SPARQL spelling fix does nothing

**What to build:** spec decision 2, SPARQL half. Findings: `A1/A1/A1-13`,
`B2/T3/b2-T3-10`. In `src/sparql/features/actions.rs` the quick-fix half of
`code_actions` (~:29-160: the closures `quick`, `span`, `flagged`,
`flagged_now` and the loop) becomes a `pub(crate) struct Fixer`, shaped as
`features::quickfix::Fixer`: `new(q, k, enc, uri)`, `for_diagnostic(d)`,
`add_all_missing()`. Its live set is computed once per fixer: the query's
own checks by (code, span), and the knowledge-based findings
(`unknown-term`, the lint code) by (code, span, replacement), from the same
function that makes the diagnostics. The `unknown-term` arm (~:131-149)
offers a fix only when the live set holds it: a spelling that now resolves
through another `PREFIX` has no such finding. `code_actions` calls the
fixer; `batch::Input::fixes` (`src/batch.rs` ~:694-731) makes one fixer per
query, calls `for_diagnostic` per diagnostic and no longer builds and drops
"Add all missing prefixes" each time.

**Blocked by:** none. **Status:** done. **Size:** M (about 150 lines moved
into the type, about 40 new).

Files: **`src/sparql/features/actions.rs`** (~:29-160 and tests only; PR 07 edits `shortenable` ~:290-315), **`src/batch.rs`** (~:694-731 only), `src/sparql/features/mod.rs` (the export), `test/sparql-actions.test.mjs`.

- [ ] Red first: `src/sparql/features/actions.rs` test `a_spelling_fix_of_an_older_prefix_binding_gets_no_fix`, beside `a_diagnostic_of_an_older_query_gets_no_fix` (~:730): the diagnostics of `PREFIX s: <http://schema.org/> SELECT * { ?x s:nam ?y }` replayed after the `PREFIX` line was changed to another namespace, same byte range for `s:nam`: no action. Fails on the base (the fix writes `s:name`).
- [ ] The unchanged query still gets "Change to 's:name'".
- [ ] Red first: `src/sparql/features/actions.rs` test `timing_fixes_per_diagnostic_scale_linearly` (N and 2N findings in one query through `batch::analyse` with `fixes: true`; `t(2N) <= 2.2 * t(N)`), beside `timing_the_fixes_of_many_undeclared_uses_take_linear_time` (~:720). Fails on the base.
- [ ] `test/sparql-actions.test.mjs`: the protocol answers are unchanged for current diagnostics (the existing tests pass without edits).
- [ ] fmt, clippy, lib unit tests, `timing_` tests one at a time, `test/sparql-actions.test.mjs`, `test/cli-json.test.mjs`, `cargo test --test chaos`.
