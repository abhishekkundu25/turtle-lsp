# 13: What other documents display has its own change channel

**What to build:** one counter, `described_generation`
(`src/knowledge/update.rs` ~:18-36), gates everything that another open
document shows: its diagnostics, inlay hints, semantic tokens and lenses
(`check_described` and `described_settled`, `src/server.rs` ~:910-932;
`Refresh::knowledge_changed`, `src/server/refresh.rs` ~:61-67). It moves
only when `Changes` (`src/knowledge.rs` ~:177-228) is not empty, and
`Changes` lists what lints read. Two display facts are not in it.

- `A1/A5/A5-4`: replacing one unique label with another changes no
  collision, so no text key is listed (`note_texts`/`settle_texts`,
  ~:117-134) and the inlay hint in another file keeps the old label.
- `B2/T4/b2-T4-K1`: a predicate count that crosses zero
  (`step(&mut entry(…).predicate, add)`, ~:401-406; the result is dropped)
  changes how another file's token is classified
  (`src/features/semantic.rs` ~:441), and no refresh follows.

Add a second counter, `Knowledge::display_generation`, that `change()`
(~:337-370) moves when a label or definition text of any subject changed
(the existing tracking is limited to terms, ~:68-76 and ~:93-109; this diff
is not) or a predicate count crossed zero. The server debounces it with the
timer of ticket 12, and when it settles `Refresh` asks for the display
refreshes only (`workspace/inlayHint/refresh`,
`workspace/semanticTokens/refresh`, `workspace/codeLens/refresh`); it does
not make the open documents' diagnostics due and does not move the pull
result ID. `Refresh` (~:28-32, ~:94-108) keeps "display stale" apart from
"diagnostics stale".

**Blocked by:** 12 (lock: `check_described`, `refresh.rs`). **Status:**
done (86250ae1, 1f6aa3bb). **Size:** M (about 80 lines).

Files: `src/knowledge.rs` (one field, one accessor), `src/knowledge/update.rs` (~:86-134, ~:337-370, ~:401-406), `src/server/refresh.rs` (~:28-32, ~:61-67, ~:94-108), `src/server.rs` (`check_described`/`described_settled` ~:910-932), `src/knowledge/tests.rs`, `test/display.test.mjs`.

- [ ] Red first, `A1/A5/A5-4`: `test/display.test.mjs`, "a label edited in one file refreshes the hints of another", beside "the client is asked to refresh inlay hints and code lenses once the workspace is indexed" (~:171): `inlayHints.labels: all`, `Apple` becomes `Pear` in `a.ttl`; the client gets `workspace/inlayHint/refresh`, and the hint in `b.ttl` then reads `Pear`. Fails on `main` before the fix (`new refreshes 0`). Repro: `$SP/audit2/repro/astra-A5/hints.mjs`.
- [ ] Red first, `B2/T4/b2-T4-K1`: `test/display.test.mjs`, "an IRI first used as a predicate in one file is a property in another", beside "tokens classify prefixes, classes, properties, individuals, datatypes and keywords" (~:62): the client gets `workspace/semanticTokens/refresh` and the token type changes. Fails on `main` before the fix. Repro: `$SP/audit3/repro/b2-T4/refresh.mjs`.
- [ ] `src/knowledge/tests.rs`, `the_display_generation_moves_with_what_other_documents_show_and_only_then`, beside `a_label_edit_changes_only_its_keys` (~:476) and `described_generation_moves_only_when_the_described_set_does` (~:353): it moves for a label text, a definition text and a predicate count crossing zero; it does not move for a comment, a literal of another predicate or a second use of a predicate; `described_generation` does not move in the label case.
- [ ] A display-only change sends no `workspace/diagnostic/refresh` and no `publishDiagnostics` for other documents (asserted in the first test).
- [ ] The class test is the refresh oracle of ticket 18. The keystroke rows of `bench/perf.mjs` do not move (the diff runs over the keys the edit touched, as the existing one does).
- [ ] fmt, clippy, lib unit tests, `timeout 120 node --test --test-timeout=30000 test/display.test.mjs test/knowledge.test.mjs`.
