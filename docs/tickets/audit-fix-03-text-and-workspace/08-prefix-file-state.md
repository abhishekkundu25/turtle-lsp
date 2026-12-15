# 08: A prefixes.ttl has a saved state and a live state

**What to build:** `PrefixEntry` (`src/workspace/prefixes.rs` ~:17-23) is
one map per `prefixes.ttl` with one stamp and a `from_open` flag. It serves
open documents and indexed files alike, and its stamp means "last read",
not "last announced". Five findings come from that one shape. Model the two
states: the **saved** map (from the file, with its stamp and whether a change
event was handled for that stamp) and, while the file is open, the **live**
map (from the buffer). Open documents read live when there is one; indexed
files (`prefix_jobs`, `src/workspace/disk.rs` ~:195) always read saved.

- `B1/S9/B1-S9-5`: while a `prefixes.ttl` has unsaved edits, a closed file
  that is indexed again takes the unsaved prefixes (`prefix_file_map`
  ~:85-113 reads the buffer for every caller). Indexed files read saved.
- `B1/S9/B1-S9-6`: `prefixes_changed` (~:189-201) returns early when the
  entry's stamp equals the file's, but a lazy lookup may have made that
  entry before the event came, so the event is dropped. Return early only
  for an entry whose stamp was already announced.
- `A1/S9/S9-7`: `files_changed` skips an open `prefixes.ttl` ("handled on
  save", `src/workspace/disk.rs` ~:406-409), so a change on disk under an
  open tab (git pull) never reaches the closed files. With two states the
  disk event updates saved and lists the indexed files to parse again; the
  open documents keep live. The same guard for an open context file (~:394):
  a disk change of an open context file whose buffer equals the new disk
  text runs `context_changed(key, true)`.
- `A1/A5/A5-6`: a new, unsaved `prefixes.ttl` supplies nothing to open
  files: the directory cache keeps "no file" and the lookup needs a file on
  disk (`external_prefixes_as` ~:44-66, `find_prefix_file` ~:255-282).
  Opening or closing a document named `prefixes.ttl` clears the cached
  directories below it, and the nearest-file search counts an open one.
- Plan item P6, no audit ID: `invalidate_open_prefixes` (~:161-166) drops
  the SPARQL file list and outdates every open document below on each edit
  of an open `prefixes.ttl`. With a live map, an edit that leaves the parsed
  prefixes equal (a comment, a blank) outdates nothing.
- `A1/A5/A5-2`: both map builders parse with no base (`prefix_file_map`
  ~:98, `open_prefixes_by_uri` ~:137), so a relative namespace in
  `prefixes.ttl` resolves differently in the file itself and in the files it
  serves. Use `parse_with_base` with the URI of the `prefixes.ttl`.

**Blocked by:** none in this PR. `audit-fix-01/12-doc-key` and
`audit-fix-01/13-active-layer` change how open documents are keyed. No
`DocKey` type lands: the key is still the `String` of
`workspace::uri::normalize_uri`, which keeps the query and the fragment
after that ticket, and `workspace::uri::file_key` is the file without them.
This ticket reads `self.open` through that key.
**Status:** todo. **Size:** M (about 150 lines in one 282-line file). It is
one state model, so it is one ticket; if it must be split, A5-2 and A5-6
(lookups) go first and the saved/live/announced state second, in order.

Files: `src/workspace/prefixes.rs` (all but `find_prefix_file`'s name test, which is ticket 13), `src/workspace/disk.rs` (~:394, ~:406-409 only), `src/workspace.rs` (`open_doc_from` ~:438-480 and `edited` ~:544-560: the prefix-file branch), `src/workspace/tests.rs`, `test/query-cli.test.mjs`.

- [ ] Red first, `B1/S9/B1-S9-5`: `src/workspace/tests.rs`, `an_indexed_file_parsed_again_reads_the_saved_prefixes_not_the_unsaved_ones`, beside `an_edit_to_an_open_prefix_file_reaches_open_documents_now_and_indexed_files_on_save` (~:1696). Fails on `main` before the fix. Repro: `$SP/audit3/repro/b1-S9/unsaved-prefixes.mjs`.
- [ ] Red first, `B1/S9/B1-S9-6`: `src/workspace/tests.rs`, `a_prefix_file_event_after_a_lazy_read_still_reaches_the_other_files`, beside `prefixes_are_cached_by_file_and_a_change_reaches_only_the_files_it_serves` (~:857): the data file's event comes first, then the `prefixes.ttl` event. Fails on `main` before the fix. Repro: `$SP/audit3/repro/b1-S9/prefix-event-order.mjs`.
- [ ] Red first, `A1/S9/S9-7`: `src/workspace/tests.rs`, `an_open_prefix_file_changed_on_disk_reaches_the_closed_files`. Fails on `main` before the fix. Repro: `$SP/audit2/repro/fable-S9/e12.mjs`.
- [ ] Red first, `A1/A5/A5-6`: `src/workspace/tests.rs`, `a_new_unsaved_prefix_file_supplies_prefixes_to_open_documents`. Fails on `main` before the fix. Repro: `$SP/audit2/repro/astra-A5/header.mjs`.
- [ ] Red first, `A1/A5/A5-2`: `test/query-cli.test.mjs`, "a relative namespace in prefixes.ttl names one predicate in every file": `@prefix ex: <vocab/> .`, an `ASK` with the absolute IRI is `true`. Fails on `main` before the fix. Repro: `$SP/audit2/repro/astra-A5/relative.sh`.
- [ ] `src/workspace/tests.rs`, `an_edit_of_a_prefix_file_that_changes_no_prefix_analyses_nothing_again`: after a comment is typed in an open `prefixes.ttl`, the open documents below it give their diagnostics without a new analysis (their analysis is the same `Arc`), and after a prefix is changed they are analysed again.
- [ ] `a_prefix_edit_checks_everything_again` (~:2180) and `a_prefix_file_and_a_data_file_changed_together_parse_the_data_once` (~:1899) stay green: an unchanged file is not parsed twice.
- [ ] The class test for these five is the replay oracle of ticket 11 (its `UNSAVED_PREFIXES` scenarios come from `$SP/audit3/repro/b1-S9/diff.mjs`).
- [ ] fmt, clippy, lib unit tests, `timeout 120 node --test --test-timeout=30000 test/prefix-rename.test.mjs test/prefix-import.test.mjs`. The keystroke rows of `bench/perf.mjs` do not move (an edit to an open `prefixes.ttl` still parses no indexed file).
