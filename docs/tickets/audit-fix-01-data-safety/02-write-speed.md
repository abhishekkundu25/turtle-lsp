# 02: Writing 2,000 files takes about as long as checking them

**What to build:** spec part 1, performance row P8 of
ROOT-CAUSE-PLAN.md (no TSV row). `write_back` calls `f.sync_all()` for each
file (`src/cli/files.rs` ~:562), which is `F_FULLFSYNC` on macOS: the plan
measured 9.45 s to rewrite 2,000 files and 71.1 s for 16,000.

**Decision D2 (not yet approved).** Recommended: remove the `sync_all`
call. The rename stays atomic, so a reader sees the old text or the new,
and a crash of the process leaves the old file; only a power loss in the
seconds after the run can lose the new text, as with `rustfmt` and `ruff`.
If the maintainer keeps the sync: this ticket adds only the benchmark row,
reported and not gated, and the spec's budget line for it is removed.

`bench/perf.mjs` has no scenario for a writing run (its CLI scenario is
`big-file-peak`, ~:941). Add `cli-format-write`: `format` on a copy of
2,000 unformatted files in the system temp folder, against `format --check`
on the same tree.

Parallel writes with rayon are not in this ticket. They are a follow-up
only if the budget below fails after the sync is gone.

**Blocked by:** 01 (same function). **Status:** todo. **Size:** S (one
source line; the scenario is bench code).

Files: **`src/cli/files.rs`** (one line), `bench/perf.mjs`.

- [ ] Red: `node bench/perf.mjs --only cli-format-write` on `main` shows
  the writing run over 3 times the `--check` run (record both numbers, the
  run count and the spread in the ticket).
- [ ] Green: the writing run is at most 3 times the `--check` run on the
  same machine and tree. The limiter is named in the note (expected: one
  `open`, `write`, `rename` per file).
- [ ] Ticket 01's tests pass unchanged: no test read the sync.
- [ ] `--list` names the new scenario; AGENTS.md is not edited here (the
  close-out adds the line).
