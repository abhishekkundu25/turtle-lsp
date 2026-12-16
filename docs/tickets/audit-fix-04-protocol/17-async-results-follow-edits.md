# 17: SHACL and reasoning results stay on the text they were computed for

**What to build:** `B1/S10/S10b-5` (dup `B1/S7/B1-S7-10`). SHACL results
and reasoning findings are stored per URI as LSP ranges
(`src/server/shacl.rs` ~:26-41, ~:116-124; `src/server/reasoning.rs`
~:44-62, ~:146-155) with no record of the text they were computed on.
`diagnostics_for` (`src/server.rs` ~:1466-1491) adds them to the report of
whatever the document is now. After an edit above them they are published
on the wrong lines, or past the end of the document, until the next run;
with `shacl.onType` off, until the next save.

**Open choice 04-A (not one of D1 to D8).** Recommended: the results move
with the text. Each stored result set keeps the analysis it was computed on
(the jobs already carry `Arc<Analysis>`: `src/features/shacl_validate.rs`
~:66-70, `src/reasoning/worker.rs` ~:27-29). The server keeps, per URI with
stored results, the edit composed since that analysis (`syntax::splice::Edit`
and `Edit::then`, which `src/workspace/document.rs` ~:106-133 already
composes per batch). `diagnostics_for` maps each stored range through that
edit: a range before the edit stays, a range after it moves by the change
in length, a range the edit touches is left out until the next run. A
full-text change leaves all of them out. The smaller option is to leave
every stored result of an edited document out until the next run (about 40
lines); it is not recommended, because with `shacl.onType` off the list of
violations would disappear at the first keystroke. If the maintainer picks
it, the first acceptance line below changes to "no stored result is shown
for an edited document".

**Blocked by:** 20 (lock only: the `DidChange` arm of `src/server.rs`).
`audit-fix-03` edits `change_doc` and
`src/workspace/document.rs` (the revision count); this ticket reads the
composed edit there and adds one accessor. **Status:** done (5b3a1303). **Size:** M
(about 150 lines). The reason: the mapping needs the old line index, the
composed edit and the new line index; no part of it exists per URI today
(the workspace drops its edit at the next analysis, `document.rs` ~:240).

Files: `src/server/shacl.rs` (~:26-41, ~:116-124), `src/server/reasoning.rs` (~:44-62, ~:146-155), `src/features/shacl_validate.rs` (the outcome carries the analyses, ~:64-70), `src/reasoning/worker.rs` (the same), `src/workspace/document.rs` and `src/workspace.rs` (one accessor for the edit of a batch), `src/server.rs` (`diagnostics_for` ~:1466-1491, the `DidChange` arm ~:1044-1066: one call), `test/shacl-validate.test.mjs`, `test/reasoning.test.mjs`.

- [ ] Red first: `test/shacl-validate.test.mjs`, "after an edit above it, a violation is published on its own line, and none past the end of the text", beside "shacl.onType false: typing does not validate, saving does" (~:364): a violation on the last statement; insert a line above (the range moves down by one), then delete the statement (the result is gone). Fails on `main` before the fix (`shacl-violation` at a line outside the document). Repro: `$SP/audit3/repro/b1-S10/N5/stale.mjs`, `$SP/audit3/repro/b1-S7/lsp/stale.mjs`.
- [ ] `test/reasoning.test.mjs`: the same two steps for a reasoning finding.
- [ ] `src/server/tests.rs`, beside `an_embedded_open_or_close_validates_once_the_host_pauses` (~:893): a full-text `didChange` leaves the stored results out; the next run brings them back.
- [ ] Class test: `test/shacl-validate.test.mjs`, "whatever is typed, every published SHACL result is where a fresh run puts it, or absent": seeded random ranged edits to a document with five violations and `shacl.onType` off; after each edit, every published `shacl-violation` range is inside the text and equals the range a fresh server gives for the same text for that focus node; then a save, and the list is complete again.
- [ ] The keystroke rows of `bench/perf.mjs` do not move, the two `…-typing` rows ("keystroke -> diagnostics while validating") included.
- [ ] fmt, clippy, lib unit tests, `timeout 120 node --test --test-timeout=30000 test/shacl-validate.test.mjs`, then `test/reasoning.test.mjs`.
