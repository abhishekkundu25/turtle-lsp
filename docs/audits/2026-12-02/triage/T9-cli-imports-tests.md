# Triage: A9 — CLI, Imports, and Tests

| ID | Verdict | Verified | Corrected severity | One-line reason | Effort |
|---|---|---|---|---|---|
| A9-1 | MUST | yes | high | Lossy display-name key in `check --fix` can silently overwrite a clean file with another file's bytes on Unix when two non-UTF-8 filenames collide. | S |
| A9-2 | SHOULD | yes | low | Re-checking `Stamp` right before `rename` shrinks the `fsync` TOCTOU window cheaply, though POSIX `rename` cannot eliminate it completely. | S |
| A9-3 | MUST | yes | high | `scan_roots_capped` silently drops `read_dir`/`file_type`/`metadata` errors, letting CI `check` exit 0 on an unreadable folder and `query` answer on partial data. | S |
| A9-4 | SHOULD | yes | low | Test-only footgun already warned in `AGENTS.md`, but adding a `.git` marker or `--root` in test helpers trivially prevents rewriting tracked fixtures under a custom `TMPDIR`. | S |
| A9-5 | SHOULD | yes | medium | Real bug (sidecar already stores `final_url` and `jsonld/loader.rs` uses it), but lower impact because `ACCEPT` prefers Turtle/TriG/NT/NQ and requires redirect plus relative `@id` without `@base`. | S |
| A9-6 | SHOULD | yes | low | Byte budget skips failed/over-limit reads and `request()` ignores exhausted bytes; opt-in network and 100-request cap bound impact, and a counting reader is small. | S |
| A9-7 | SKIP | yes | low | Requires two concurrent cold-cache fetches of the same URL to get different RDF formats in the same millisecond; worst harm is a cache miss, not worth cross-process locking. | M |
| A9-8 | SHOULD | yes | low | `Memo` retains every loaded `Arc<Analysis>` and expired failure for the whole LSP session; rare outside long import-churning sessions, cheap to prune after completed passes. | S |
| A9-9 | SHOULD | yes | medium | `to_code_points` runs `O(N^2)` linear name scans on every `check`/`format` (200M comparisons at the 20k-file cap, even with zero diagnostics); trivial to index by position. | S |
| A9-10 | SHOULD | yes | medium | `fix_all_in` overlap check is `O(E^2)` across all accepted edits in a round, stalling `check --fix` on large workspaces or single files with many fixes; a per-file `BTreeMap` is tiny. | S |
| A9-11 | SHOULD | yes | low | Affects `format --diff` only (not `format`/`--check`), but a wholly reformatted ~2,100-line file spikes 122 MiB before falling back; lowering `MAX_EDITS` or capping trace bytes is trivial. | S |
| A9-12 | SHOULD | yes | low | Syntactically broken external Turtle/TriG/NT/NQ/JSON-LD imports with surviving triples report `Loaded` instead of `import-truncated`; cheap to align with RDF/XML and OWL formats. | S |
| A9-13 | SKIP | yes | low | Test-oracle design (intermediate calls warm caches); chaos edit mode already samples 1–4 batches uniformly so single-batch stale diagnostics are caught without slowing chaos runs. | S |
| A9-14 | SHOULD | yes | low | `std::env::args()` panics (exit 101) on explicit non-UTF-8 Unix args (e.g. shell glob); rare Linux-only edge case with no data loss, worth handling cleanly via `args_os`. | M |
| A9-15 | SHOULD | yes | low | Error handler unlinks `.tmp` even when `create_new` failed with `AlreadyExists` (e.g. PID reuse in containers); cheap to guard cleanup and add a unique counter. | S |
| A9-16 | SKIP | yes | low | Internal architecture test, not a security boundary; nobody writes `use crate as alias;` by accident, and similar limits (macros, re-exports) are accepted by design. | S |
| A9-17 | SKIP | yes | low | Test-only hang detector with a 30 s default budget (10x slowest iteration); missing a sub-second `CHAOS_ITERATION_BUDGET_MS` override between 1 s polls does not matter in practice. | S |

## MUST FIX

### A9-1 — Colliding lossy display names can overwrite a clean file in `check --fix`
When a Unix folder holds two `.ttl` files with invalid UTF-8 bytes that display to the same lossy string (using U+FFFD replacement characters), both load with distinct `file:` URIs but the same `BatchFile.name`. Even with zero fixes applied, `check --fix` builds a `name -> index` map that keeps only the second file's index, compares the first file's text against the second file, and overwrites the second file on disk with the first file's bytes (passing the stamp check); `edits_of` also misroutes edits by `name`.
- **Evidence**: [src/cli/files.rs:216-234](../../../../src/cli/files.rs:216-234), [src/cli/files.rs:81-84](../../../../src/cli/files.rs:81-84), [src/cli/check.rs:54-80](../../../../src/cli/check.rs:54-80), [src/batch.rs:980-982](../../../../src/batch.rs:980-982).
- **Recommended fix**: Key write-back in `src/cli/check.rs` by `BatchFile.uri` (or match non-context files by index), and keep file indices directly through edit planning in `fix_all_in` instead of looking up by `name`. Add a Unix test with two colliding non-UTF-8 filenames and assert both keep their bytes.

### A9-3 — Unreadable directories or metadata errors let `check` exit 0 in CI
`scan_roots_capped` silently ignores `std::fs::read_dir`, directory-entry, `file_type`, and `std::fs::metadata` errors. Because `Scan` returns only paths, `truncated`, and `too_large`, an unreadable subdirectory (or unreadable target directory) leaves `Workspace::incomplete` false, so `check` and `format` exit 0 instead of 2, and `query` silently answers from partial data.
- **Evidence**: [src/workspace/disk.rs:553-565](../../../../src/workspace/disk.rs:553-565), [src/workspace/disk.rs:584-586](../../../../src/workspace/disk.rs:584-586), [src/cli/files.rs:303-314](../../../../src/cli/files.rs:303-314), [src/cli/check.rs:51](../../../../src/cli/check.rs:51), [src/cli/query.rs:47](../../../../src/cli/query.rs:47).
- **Recommended fix**: Add an `errors: Vec<(PathBuf, String)>` field to `Scan`, record `read_dir`/entry/`file_type`/`metadata` errors in `scan_roots_capped`, and in `src/cli/files.rs` warn on stderr and set `incomplete = true` (exit 2 for `check`/`format` and error for `query`). Add a Unix test with a `chmod 000` subdirectory.
