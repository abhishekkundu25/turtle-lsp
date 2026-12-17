# 04: The declaration keyword is found by search, and the message uses it

**What to build:** Findings: `A1/S1/S1-5`, `A1/S8/S8-10`.
`prefixes::declaration_keyword` (`src/features/prefixes.rs` ~:390-397)
finds the token that starts the last declaration with
`a.tokens().iter().any(..)`; for an `@prefix` declaration nothing matches
and every call scans all tokens, once per fix. It uses
`binary_search_by_key(&p.span.start, |t| t.start)` (the tokens are in text
order). `diagnostics::undeclared_prefixes` (`src/features/diagnostics.rs`
~:652) passes `declaration_keyword(a)` to `add_prefix_note` in place of
the literal `"@prefix"`, as the fix's title does
(`src/features/quickfix.rs` ~:439, read only).

**Blocked by:** none. **Status:** done. **Size:** S.

Files: **`src/features/prefixes.rs`** (~:386-397 and one test), **`src/features/diagnostics.rs`** (~:652 only; PR 08 edits ~:116-131, ~:181-187, ~:806-836), `test/cli.test.mjs` is NOT edited (PR 08 owns it).

- [ ] Red first: `src/features/prefixes.rs` test `timing_fixes_for_many_undeclared_uses_after_an_at_prefix_are_linear` (a file whose last declaration is `@prefix`, N and 2N uses of an undeclared well-known prefix; `batch::analyse` with `fixes: true`; `t(2N) <= 2.2 * t(N)`). Fails on the base.
- [ ] Red first: `src/features/diagnostics.rs` test `the_undeclared_prefix_note_uses_the_documents_keyword` (`PREFIX ex: <urn:ex:>\nfoaf:a ex:p 1 .`: the message names `PREFIX foaf:`).
- [ ] `timing_many_undeclared_uses_are_not_quadratic` (`src/batch.rs` ~:1540) passes unchanged.
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone, `test/cli.test.mjs`, `test/unknown-term.test.mjs`.
