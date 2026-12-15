# 02: A fix that does not remove its diagnostic is not applied again

**What to build:** `check --fix` on a JSON-LD file whose remote context did
not load leaves the file as it is, and no run of `check --fix` applies one
fix twice. Finding: `B1/S10/S10b-1`. Two root causes, both fixed. (1) The
finding is made without its precondition. When a context of the document
did not load, the expansion records `ErrorCode::LoadingRemoteContextFailed`
(`src/jsonld/context.rs` ~:138, raised at ~:1391-1423; offline, that is
the default for a remote `@context`) and the active context is empty, so
`jsonld::lint::undefined_prefixes(text, index)` (`src/jsonld/lint.rs`
~:128) reports every compact IRI, and `Scope::taken`
(`src/features/prefixes.rs` ~:92) sees no term. The prefix may be defined
by the context that is missing, so `undefined_prefixes` reports nothing
then. It learns the fact through the smallest carrier, chosen when the
ticket is built and written in the README's Departures: one field of
`SourceIndex` (`src/jsonld/source.rs`) set when the index is finished, or
the document's errors passed in by its two callers. The
diagnostic and its fix go together, because the fixer's `undefined_at`
(`src/features/quickfix.rs` ~:339-356, not edited) reads the same
function. (2) The round loop has no progress check: in `fix_all_in`, a fix
taken in a round is remembered by (file, code, message, replaced text) and
skipped when a later round offers it again; a round that takes nothing new
ends the run (spec decision 1, "Progress").

**Blocked by:** 01 (same function). **Status:** todo. **Size:** S.

Files: **`src/batch.rs`** (`fix_all_in`, the round's end only), `src/jsonld/lint.rs` (`undefined_prefixes` ~:128 and its tests), **`src/jsonld/source.rs`** (one field of `SourceIndex`, if that carrier is taken; PR 09 edits `UseKind` and `finish`), `test/cli.test.mjs`.

- [ ] Red first: `test/cli.test.mjs` "check --fix: a JSON-LD file whose remote context is not loaded is left as it is" (`{"@context":"http://127.0.0.1:9/ctx.jsonld","rdfs:label":"x"}`, no `--network`; run `check --fix --unsafe-fixes` twice; the file is byte-equal to its start after each run; stderr has no "Applied"). Fails on the base: 20 `"rdfs"` members after one run. `--unsafe-fixes` keeps the test valid under either answer to D3(b).
- [ ] Red first: `src/jsonld/lint.rs` test `no_undefined_prefix_under_a_context_that_did_not_load` (the document above with a loader that fails: no `jsonld-undefined-prefix`; the `loading remote context failed` error is still reported). And through the fixer: `src/features/quickfix.rs` test beside `a_stale_undefined_prefix_diagnostic_gets_no_fix` (~:1409), test only.
- [ ] `src/batch.rs` test `a_fix_whose_diagnostic_stays_is_applied_once`: a fix that leaves its diagnostic (a test-only fix source if no real fix has that shape after change (1); the ticket says which was used) is applied at most once and `FixOutcome.left` counts it.
- [ ] The same document with a context that loads (a `file:` context in the workspace) still gets its fix.
- [ ] fmt, clippy, lib unit tests, `test/cli.test.mjs`, `test/jsonld.test.mjs`, `cargo test --test chaos`.
