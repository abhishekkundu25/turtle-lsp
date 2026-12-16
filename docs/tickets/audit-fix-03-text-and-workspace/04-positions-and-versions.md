# 04: Every ranged change applies, in time linear in the batch

**What to build:** four findings in the conversion of a `didChange` to byte
edits (`Workspace::change_doc`, `src/workspace.rs` ~:487-541, and
`LineStarts`, `src/analysis.rs` ~:918-980).

- `A1/S9/S9-3` (medium, corrected from high): `utf16_to_bytes`
  (~:918-930) returns `None` when the column overflows (`checked_add`), and
  `change_doc` (~:513-518) then skips the change with `continue`. The server's
  text is no longer the editor's. Use `saturating_add`; the result is clamped
  to the line (`clamped`, ~:904). `LineStarts::offset` then has no `None`
  case: make it return `u32`, so `change_doc` cannot skip a ranged change.
- `B2/T4/b2-T4-1`: each UTF-16 endpoint walks `char_indices` from the line
  start (~:949-962), so N edits on one long line cost N times the line.
  `LineStarts` keeps one cursor (line, UTF-16 column, byte offset). It stays
  valid while each replacement starts at or after it, and `offset` walks from
  the nearer of the line start and the cursor. Edits sent from the end of the
  line (what Monaco and a Replace All send) and from its start are then
  linear.
- `B2/T4/b2-T4-2`: `LineStarts::replace` (~:966-980) adds `grown` to every
  later start even when `grown == 0`. Skip the loop then; the starts at the
  edit are still found again (a CRLF pair may change).
- `B2/T6/b2-T6-8`: `change_doc` applies the changes, then sets
  `doc.version = version` (~:526) whatever the version is. An older
  `didChange` replaces newer text, and a second change with the same version
  keeps the pull-diagnostics result ID (`pull_diagnostics`, `src/server.rs`
  ~:1538-1541). **Open choice 03-A (not one of D1 to D8):** recommended: a
  change whose version is lower than the document's is refused whole (one
  log line), and the result ID uses a new `Workspace::revision(uri)` that
  counts the changes accepted since the open, not the client's version. If
  the maintainer wants a change with an equal version refused too, the test
  below changes its second half; if the maintainer wants no refusal at all,
  only the revision part is built.

**Blocked by:** none. `src/analysis.rs` is shared with 02 (separate hunks:
02 deletes `starts_line` at ~:782 and adds a `use` line; this ticket edits ~:904-980). **Status:** todo.
**Size:** S to M (about 100 source lines; the cursor is about 40).

Files: `src/analysis.rs` (~:904-980 and tests ~:1373, ~:1660), `src/workspace.rs` (~:355-365, ~:487-541), `src/workspace/document.rs` (the revision field), `src/server.rs` (~:1538-1539: one line, the version part of the result ID), `src/workspace/tests.rs`, `test/protocol.test.mjs`.

- [ ] Red first, `A1/S9/S9-3`: `src/workspace/tests.rs`, `a_column_of_u32_max_is_the_end_of_its_line`, beside `change_doc_applies_ranged_changes_in_order` (~:1251): on `ex:a ex:p "é" .` and on a line with a 4-byte character, a ranged change with `end.character = 4294967295` replaces to the line end in UTF-16 and in UTF-8. Fails on `main` before the fix (the change is dropped). Repro: `$SP/audit2/repro/fable-S9/e4.mjs`.
- [ ] Red first, `B2/T6/b2-T6-8`: `test/protocol.test.mjs`, "an older didChange does not replace newer text, and a repeated version is not reported unchanged", beside "a pull returns the diagnostics, then unchanged" (~:40): versions 3 then 2, then a pull with the previous result ID after a second text at the same version. Fails on `main` before the fix. Repro: `$SP/audit3/repro/b2-T6/state.mjs`.
- [ ] Red first, `B2/T4/b2-T4-1` and `B2/T4/b2-T4-2`: `src/workspace/tests.rs`, `timing_a_batch_of_edits_on_one_long_line_is_linear_in_utf16` (8,000 and 16,000 replacements on one line, from the end and from the start) and `timing_equal_length_edits_do_not_move_the_later_lines` (10,000 and 20,000 edits over 320,000 and 640,000 lines), beside `timing_typing_in_the_middle_of_a_big_file_is_spliced` (~:2408). Each: double the input, at most 2.2 times the time. Both fail on `main` before the fix (about 3.8 times).
- [ ] Class test: `src/analysis.rs` tests, `line_starts_agree_with_the_line_index_on_random_texts_and_edits`, beside `line_starts_convert_positions_as_the_line_index_does` (~:1373) and `line_starts_follow_edits` (~:1660): seeded random texts (ASCII, 2-, 3- and 4-byte characters, `\n`, `\r\n`, lone `\r`), random positions with columns up to `u32::MAX`, both encodings, random batches of replacements in both orders. After each replacement `LineStarts` equals `LineStarts::new(text)`, and every `offset` equals `offset_in` on a fresh `LineIndex`. A failure prints the seed.
- [ ] The incremental oracle stays green: `timeout 120 cargo test --release --locked --test chaos`, `--test corpus_edits`.
- [ ] fmt, clippy, lib unit tests, the `timing_` tests one at a time.
