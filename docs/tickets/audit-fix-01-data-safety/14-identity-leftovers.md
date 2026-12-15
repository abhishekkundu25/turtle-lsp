# 14: The same file under another state or spelling gives the same result

**What to build:** spec part 2 (B2/T5/b2-T5-8, B1/S3/X-2). Two places
compare files by something that is not the file.

- b2-T5-8: `shacl_validate::run` sorts its documents by `(Source, uri)`
  (`src/features/shacl_validate.rs` ~:263), and `Source::Open` sorts
  before `Source::Disk`. With `shacl.maxTriples` near the size of the
  data, the dataset that gets the rest of the budget depends on which tabs
  are open: after a save with no edit, a violation in another file
  becomes a skip note. Sort by URI only. One line.
- X-2: `context_changed` finds the users of a context file by comparing
  the URL each document wrote with the changed file's URL as text
  (`src/workspace/contexts.rs` ~:217-222). On a file system that ignores
  case, a document that writes `INNER.jsonld` for `inner.jsonld` loads the
  file and then never follows its changes. Ticket 12 leaves these
  comparisons on `file_key` (one spelling per path as written). Compare by
  the path the loader reads (`canonical`, `src/workspace/uri.rs`), for
  the users recorded in `record_contexts` (~:19-24) and the changed file
  alike. `canonical` reads the file system, so it is called when a use is
  recorded and when a file changes, not on each lookup of a keystroke.

**Blocked by:** 12 (`file_key` in `contexts.rs`), 13 (the shared test file). **Status:** todo.
**Size:** S.

Files: `src/features/shacl_validate.rs` (~:263 and one test), **`src/workspace/contexts.rs`**, **`src/workspace/tests.rs`**.

- [ ] Red, b2-T5-8: `src/features/shacl_validate.rs` test
  `open_and_disk_sources_give_the_same_results_at_the_limit`, beside
  `max_triples_bounds_the_whole_run` (~:2056): the same documents with
  every mix of `Source::Open` and `Source::Disk` give the same results
  per URI. Fails on `main` for the audit's case (limit 5, two datasets).
  The sort at ~:263 is the pinned behaviour; no existing test names it.
- [ ] Red, X-2: `src/workspace/tests.rs`,
  `a_context_named_in_another_letter_case_reaches_its_users`, beside
  `aliased_spellings_of_a_context_file_reach_its_users` (~:1781): a
  document with `"@context": "INNER.jsonld"` is analysed again when
  `inner.jsonld` changes on disk. Fails on `main` on macOS. The test
  skips itself where `INNER.jsonld` does not open `inner.jsonld` (a
  case-sensitive volume) and says so.
- [ ] The gated row `jsonld-contexts-keystroke` of `bench/perf.mjs` (a
  Turtle keystroke beside 200 JSON-LD context users) stays inside the
  gate: no file-system call was added to a keystroke.
- [ ] `test/shacl-validate.test.mjs` passes; the SHACL cost tests beside
  the dataset tests (`two_hundred_datasets_index_no_more_than_their_own_triples`
  ~:2018) pass unchanged.
- [ ] fmt, clippy, lib unit tests, `test/shacl-validate.test.mjs`, `test/jsonld.test.mjs`.
