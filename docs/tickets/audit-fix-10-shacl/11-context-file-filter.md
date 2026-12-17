# 11: `check` of some files applies the settings to the files it only reads

**What to build:** spec decision 11. Finding: `B2/T5/b2-T5-2`. When
`check data.ttl` reads `shapes.ttl` only as context, the SHACL results of
the context file skip the settings filter: `analyse_in`
(`src/batch.rs` ~:278-292) takes them raw, while a checked file's results
go through `diagnose::compose` (`src/diagnose.rs` ~:133-136). So
`lint.ignore: ["shacl-skipped"]` holds for `check .` and not for
`check data.ttl`, and the exit code differs. The predicate of that
`retain` becomes `pub(crate) fn shown(settings, diagnostic) -> bool` in
`diagnose.rs`; `compose` and the context branch of `analyse_in` both call
it. (`DiagnosticInputs::new` already exists; the plan's "one constructor"
is not the fault.)

**Blocked by:** none. Builds on PR 08 (tickets 01-03 edit `fix_all_in`
and other functions of `batch.rs`). **Status:** done. **Size:** S (about
8 lines).

Files: `src/diagnose.rs` (`compose` ~:98-139), **`src/batch.rs`** (`analyse_in` ~:278-292), **`test/cli.test.mjs`**.

- [ ] Red first: `test/cli.test.mjs`, "check: a context file's skipped SHACL run respects lint.ignore" beside "check: one file is checked with the workspace's prefixes and shapes as context": `turtle-lsp.json` `{"shacl":{"maxTriples":1},"lint":{"ignore":["shacl-skipped"]}}`, one shape triple in `shapes.ttl`, one data triple in `data.ttl`; `check --format json --max-warnings 0 data.ttl` exits 0 with no `shacl-skipped`, as `check .` does. Fails on the base (exit 1). The test uses `maxTriples: 1`, so it holds under either answer to decision D4 (`0` = no limit).
- [ ] Class test (subset invariance) in `tests/diagnostics_agree.rs` beside `an_open_document_has_the_diagnostics_check_reports`: for each file F of a three-file workspace with settings, the problems `batch::analyse` of F alone reports for the files it shows equal those of the whole-folder run for the same files.
- [ ] fmt, clippy, lib unit tests, `cargo test --test diagnostics_agree`, `test/cli.test.mjs`.
