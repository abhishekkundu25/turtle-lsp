# 05: A run that could not do its job fails

**What to build:** spec pattern 6. A9-3: `Scan.unreadable: Vec<(PathBuf,
String)>` in `src/workspace/disk.rs` (~:515), filled where `read_dir`,
`file_type` and `metadata` errors are dropped today (~:553-586); the CLI's
scan closure (`src/cli/files.rs` ~:303-355) warns `"<dir>: cannot be read:
<error>; skipped"` and sets `incomplete`; the exit-code help in
`src/cli/mod.rs` (~:109) names it. A9-1 and A9-9: `check --fix` pairs fixes
with files by position (`src/cli/check.rs` ~:55-64) and the batch carries the
index it has (`src/batch.rs` ~:762-773, ~:981, ~:995); JSON output keeps
names. A9-14: `src/main.rs` reads `args_os`; a non-UTF-8 argument gives a usage
error, exit 2. A7-4: SHACL diagnostics deduplicate through a key-to-index map
and keep the stricter `severity_rank`, merging related information
(`src/features/shacl_validate.rs` ~:293-316).

**Blocked by:** none. **Status:** ready-for-agent

Files: **`src/workspace/disk.rs`** (the scan, ~:515-586, only), `src/cli/files.rs`, `src/cli/check.rs`, `src/cli/mod.rs`, `src/batch.rs`, `src/main.rs`, **`src/features/shacl_validate.rs`** (the dedup only), `test/cli.test.mjs`, **`src/workspace/tests.rs`** (one new test near the scan tests).

- [ ] `test/cli.test.mjs`: two shapes, one `sh:Warning` and one violation with the same range and message, `check` exits 1; a `chmod 000` subfolder (with the existing root and Windows skips) makes `check` exit 2 and name it; a non-UTF-8 argument through `sh -c` exits 2 (skip where the file system refuses it).
- [ ] `src/features/shacl_validate.rs` test beside `the_per_file_limit_keeps_errors_over_warnings`: one ERROR kept.
- [ ] `src/batch.rs` unit test: two files with the same display name and different paths through `fix_all` each keep their own text; `src/workspace/tests.rs`: `scan.unreadable` filled.
- [ ] fmt, clippy, lib unit tests, `test/cli.test.mjs`, `test/cli-json.test.mjs`.
