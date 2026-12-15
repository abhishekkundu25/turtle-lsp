# 09: The fix oracle: fix twice equals fix once; no fix without a live finding

**What to build:** the class-level tests of this PR, so that the next fix
kind cannot reopen the class. Findings: none of its own (it keeps the 15
closed). A new integration file `tests/fix_oracle.rs`, through the public
`batch::fix_all`, `batch::analyse`, `features::{diagnostics, quickfix,
refactor}` and `sparql::features::code_actions`:

1. **Convergence.** For every file of `test/fixtures` that `fix_all` can
   write (Turtle, TriG, JSON-LD, SPARQL), safe and unsafe: the second
   `fix_all` on the first one's output applies 0 fixes and returns the same
   text.
2. **Stale replay.** For each such file and each mutation from a fixed
   table (delete a token, change a predicate, change a `@prefix` or
   `PREFIX` namespace, change a JSON-LD key): the diagnostics of the
   original, replayed on the mutated text. Every action that comes back
   names a diagnostic that the mutated text's own diagnostics hold with the
   same code, range and data.
3. **Kind and syntax.** Each action applied alone gives a text read as the
   same syntax, with no more syntax errors than before.

And one assertion in the chaos test's own hunk: `fix_all_keeps_the_tokens`
(`tests/chaos.rs` ~:1318-1333) runs `fix_all` on its output and requires 0
applied. A failure there that is not one of the 15 findings is fixed in
this ticket with a unit test on the reduced input (AGENTS.md rule), or, when
it belongs to another PR's scope, reported in the README's Departures.

**Blocked by:** 01-06. **Status:** todo. **Size:** tests only (source 0;
the test file about 250 lines).

Files: `tests/fix_oracle.rs` (new), **`tests/chaos.rs`** (~:1318-1333 only; PR 06 edits ~:838-858).

- [ ] The three properties pass; each is shown to fail when its fix is reverted locally (01/02 for convergence, 04/05 for replay, 06 for kind), and the PR description says which revert was tried.
- [ ] `timeout 120 cargo test --release --locked --test fix_oracle` runs under 60 s.
- [ ] `timeout 120 cargo test --release --locked --test chaos` passes with the new assertion; a replay line is recorded for any failure fixed here.
- [ ] No new `pub` item: the file uses paths already in the "Public interface" doctest of `src/lib.rs`.
