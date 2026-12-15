# 01: A write-back replaces only the file it read

**What to build:** spec part 1 (A1/A5/A5-1, B2/T3/b2-T3-5). `format` and
`check --fix` write through `cli::files::write_back` (`src/cli/files.rs`
~:537-570; callers `src/cli/format.rs` ~:82 and `src/cli/check.rs` ~:68).
Two faults are in it today:

- The error handler removes the temporary path whatever failed (~:566-569).
  When `create_new` fails because a file of that name exists, the file that
  is removed is not ours (A5-1).
- The stamp is compared once, before the temporary file is written and
  synced (~:541-544). A save by an editor after that point is renamed over
  (b2-T3-5).

Split `write_back` into two steps inside the same file, and keep its
signature:

- `Staged::new(target, new)` makes the temporary file with `create_new`.
  Only a `Staged` that exists removes its file (`Drop`); a failed
  `create_new` removes nothing.
- `Staged::commit(read)` reads the target's stamp again and compares it
  with `read` as the last step before `rename`. On a difference it returns
  `changed since it was read; not written`, and the drop removes the
  temporary file.

`write_back` is `Staged::new(..)?.commit(read)`, with the first stamp check
and the read-only check where they are. The test below calls the two steps
with a write between them, so it needs no timing.

Not in this ticket: the interval between the second stamp check and
`rename` stays (see the spec, "Out of scope": closing it needs an exchange
rename, which is platform code); `sync_all` stays until ticket 02.

**Blocked by:** none. **Status:** todo. **Size:** S (about 40 source lines).

Files: **`src/cli/files.rs`** (`write_back` and its tests only), `test/cli.test.mjs`.

- [ ] Red, A5-1: `src/cli/files.rs` test
  `write_back_leaves_a_temporary_file_it_did_not_make`, beside
  `write_back_in_a_folder_that_cannot_be_written_fails_without_a_trace`
  (~:682): the test makes `.a.ttl.turtle-lsp-<its own pid>.tmp` with known
  bytes, calls `write_back`, and expects an error, `a.ttl` as it was, and
  the other file with its bytes. Fails on `main` before the fix (the file
  is gone).
- [ ] The split first, with no change of behaviour: `Staged::new` and
  `commit` exist, the stamp is still compared only before staging, and the
  four existing `write_back_*` tests (~:622-695) pass.
- [ ] Red, b2-T3-5: `src/cli/files.rs` test
  `a_save_between_staging_and_the_rename_is_kept`: stage,
  write other text (another length) to the target, commit. Expected: the
  error `changed since it was read`, the target holds the other text, and
  the folder holds no temporary file. Fails after the split and before the
  second check: the commit renames over the other text. (The audit's
  timing repro, `$SP/audit3/repro/b2-T3/save.mjs`, is not ported: it needs
  an 8 MB file and a poll.)
- [ ] A5-1 at the CLI, `test/cli.test.mjs`, beside
  `check --fix: a file that cannot be written does not stop the others;
  exit 2` (~:547): `sh -c ': > .x.ttl.turtle-lsp-$$.tmp; exec turtle-lsp
  format x.ttl'` (the shell's PID is the formatter's) exits 2 and the
  `.tmp` file is still there; skipped on Windows.
- [ ] Class test, table-driven, `write_back_never_loses_another_writers_bytes`:
  for each state of the target at commit (unchanged; same length with a
  later time; another length; deleted; replaced by a folder) with and
  without a temporary file of another owner: after the call, either the
  result is `Ok` and the target is the new text, or it is `Err` and the
  target and the other file are byte for byte what the other writer left.
  In both cases no temporary file of this process stays (`Dir::names`).
- [ ] fmt, clippy, lib unit tests, `test/cli.test.mjs`, `test/cli-stdin.test.mjs`.
