The CLI shares its analysis and diagnostic code with the editor, and the import layer makes network access an explicit choice. The most serious defects are at the filesystem boundary, where file identity, concurrent saves and directory read errors affect what gets written or reported as clean. The import cache and test suite cover ordinary fetches and offline reloads, but miss important cases involving redirects, competing writers and test isolation. This is a static review of commit `e45b2821` (0.21.3). The scenarios and cost estimates below come from the source.

## A9-1 — A display name can send a fix to a different file

**Category** Bug · **Severity** high · **Confidence** high · **Effort** M

**Location** [src/cli/files.rs:216](../../../../src/cli/files.rs:216), [src/cli/files.rs:82](../../../../src/cli/files.rs:82), [src/batch.rs:981](../../../../src/batch.rs:981), [src/cli/check.rs:55](../../../../src/cli/check.rs:55)

**Problem** The CLI uses a lossy path string as a batch key. A Unix directory can contain two different names that display as `�.ttl`. Directory scans accept both by extension.

**Evidence / scenario** Consider two such files with different, already clean text. Even with zero fixes, `fix_all_in` returns both reported files. The write-back map keeps the last index for their common name. The first result then compares unequal to the second file and can replace its entire contents. The stamp belongs to that second file, so its check passes.

**Suggested fix** Keep the original batch index or file URI through edit planning and write-back. Add a Unix directory-scan test with colliding display names and assert both files keep their bytes.

## A9-2 — An editor save during write-back can be lost

**Category** Bug · **Severity** high · **Confidence** high · **Effort** M

**Location** [src/cli/files.rs:505](../../../../src/cli/files.rs:505), [src/cli/files.rs:528](../../../../src/cli/files.rs:528), [src/cli/files.rs:600](../../../../src/cli/files.rs:600), [src/cli/mod.rs:99](../../../../src/cli/mod.rs:99)

**Problem** `write_back` checks the target before it writes and syncs the temporary file. It then replaces the target without checking again.

**Evidence / scenario** An editor can save after the stamp check and before the rename. `format` or `check --fix` then overwrites that save and reports success. The stale-file test changes the file before calling `write_back`, so it cannot catch this ordering.

**Suggested fix** Stage and sync the output first. Immediately before replacement, verify the original file identity and content. Document any residual race on platforms without conditional replacement, and exercise a save at the commit boundary.

## A9-3 — An incomplete folder scan can pass a CI check

**Category** Bug · **Severity** high · **Confidence** high · **Effort** M

**Location** [src/cli/files.rs:303](../../../../src/cli/files.rs:303), [src/workspace/disk.rs:553](../../../../src/workspace/disk.rs:553), [src/workspace/disk.rs:584](../../../../src/workspace/disk.rs:584), [src/cli/check.rs:51](../../../../src/cli/check.rs:51), [src/cli/mod.rs:107](../../../../src/cli/mod.rs:107)

**Problem** The scanner discards directory enumeration and metadata errors. The CLI receives only the paths, file-cap flag and oversized files.

**Evidence / scenario** With an otherwise clean workspace and a subdirectory the current account cannot list, `check --root .` can exit 0. It gives the same result for a completely readable empty subdirectory. `query` can also return an answer from partial data because its strict loader sees no failure.

**Suggested fix** Carry traversal errors and affected paths in `Scan`. Mark the CLI workspace incomplete and return exit 2. Cover an unreadable directory as well as an unreadable file.

## A9-4 — Write tests can modify tracked fixtures

**Category** Quality · **Severity** high · **Confidence** high · **Effort** S

**Location** [test/lsp-client.mjs:20](../../../../test/lsp-client.mjs:20), [test/cli.test.mjs:32](../../../../test/cli.test.mjs:32), [test/cli.test.mjs:197](../../../../test/cli.test.mjs:197), [src/cli/files.rs:159](../../../../src/cli/files.rs:159), [src/cli/files.rs:298](../../../../src/cli/files.rs:298)

**Problem** Some modifying CLI tests depend on the system temp directory being outside every Git checkout. The test helper creates no root marker and these calls give neither a target nor `--root`.

**Evidence / scenario** If the temp directory is inside a checkout, the subprocess walks up to its `.git` and fixes files throughout that checkout. Removing the temporary workspace afterward cannot restore its siblings. This is the configuration singled out in AGENTS.md.

**Suggested fix** Pass the temporary workspace as `--root` for whole-workspace write tests, or create a root marker in their fixture. Keep root-discovery tests separate and give them a self-contained hierarchy.

## A9-5 — Redirected JSON-LD imports resolve relative identifiers against the wrong URL

**Category** Bug · **Severity** high · **Confidence** high · **Effort** S

**Location** [src/imports/load.rs:166](../../../../src/imports/load.rs:166), [src/imports/load.rs:257](../../../../src/imports/load.rs:257), [src/imports/load.rs:346](../../../../src/imports/load.rs:346), [src/imports/load.rs:487](../../../../src/imports/load.rs:487), [src/imports/load.rs:532](../../../../src/imports/load.rs:532), [src/analysis.rs:217](../../../../src/analysis.rs:217), [src/imports/worker.rs:802](../../../../src/imports/worker.rs:802)

**Problem** A JSON-LD fetch keeps the response body and final URL, but passes the original import base into the parser. The cache stores the final URL in the sidecar and discards it when checking ownership on reload.

**Evidence / scenario** If `/old/onto` redirects to `/v2/onto`, a description with `"@id":"term"` and an absolute property defines `/old/term` instead of `/v2/term`. The same error survives an offline restart. The fetch/cache test uses absolute URNs and checks syntax on reload.

**Suggested fix** Use the final document URL as the JSON-LD parse base both live and from the sidecar. Assert the expanded subject for a relative ID before and after an offline restart.

## A9-6 — Failed body reads do not count toward the import byte budget

**Category** Bug · **Severity** medium · **Confidence** high · **Effort** S

**Location** [src/fetch.rs:35](../../../../src/fetch.rs:35), [src/fetch.rs:114](../../../../src/fetch.rs:114), [src/fetch.rs:234](../../../../src/fetch.rs:234), [src/imports/worker.rs:117](../../../../src/imports/worker.rs:117), [src/fetch.rs:900](../../../../src/fetch.rs:900)

**Problem** The pass debits bytes only after `read_to_vec` succeeds. It loses the bytes consumed before an over-limit error or a partial transfer failure.

**Evidence / scenario** A pass with several interrupted transfers can read more than its 100 MiB allowance. The request limit still applies. The budget test checks the immediate error but never asks what remains after that error.

**Suggested fix** Debit as bytes are read, including error paths, and stop issuing requests once the pass byte allowance is exhausted. Assert remaining allowance after a partial read.

## A9-7 — Two cache writers can remove both successful entries

**Category** Bug · **Severity** medium · **Confidence** high · **Effort** M

**Location** [src/imports/load.rs:451](../../../../src/imports/load.rs:451), [src/imports/load.rs:458](../../../../src/imports/load.rs:458), [src/imports/load.rs:462](../../../../src/imports/load.rs:462), [src/fetch.rs:961](../../../../src/fetch.rs:961)

**Problem** Atomic replacement covers one file. Publishing a representation and deleting the other extensions for the same URL are separate operations.

**Evidence / scenario** Two cold-cache sessions can receive Turtle and TriG for the same URL. If both finish their body writes before either cleans up, each can delete the other’s body. Both loads succeed, but an offline session finds neither. The concurrent-write test exercises the single-file helper only.

**Suggested fix** Publish one current representation per URL through an atomic manifest, or serialize the entire per-URL store across processes. Exercise competing formats and verify an offline reader can load the winner.

## A9-8 — The import worker retains past ontologies for the whole session

**Category** Performance · **Severity** medium · **Confidence** high · **Effort** M

**Location** [src/imports/worker.rs:11](../../../../src/imports/worker.rs:11), [src/imports/worker.rs:59](../../../../src/imports/worker.rs:59), [src/imports/load.rs:225](../../../../src/imports/load.rs:225), [src/imports/load.rs:546](../../../../src/imports/load.rs:546), [src/imports/mod.rs:535](../../../../src/imports/mod.rs:535)

**Problem** The worker keeps a strong analysis reference for each distinct local or cached path it has loaded. Removing an import from the knowledge index leaves that reference alive. Expired fetch errors for distinct IRIs also remain in the map.

**Evidence / scenario** A session that successively opens projects or changes catalog targets retains memory proportional to all distinct loaded paths, even if only one ontology remains active. One hundred distinct 1 MiB source texts alone are around 100 MiB before parse trees and indexes.

**Suggested fix** Prune inactive entries after a completed generation or apply a byte-bounded cache. Remove expired failure entries. Test retention after removing imports.

## A9-9 — Batch position conversion searches all file names for each report

**Category** Performance · **Severity** medium · **Confidence** high · **Effort** S

**Location** [src/batch.rs:320](../../../../src/batch.rs:320), [src/batch.rs:994](../../../../src/batch.rs:994), [src/batch.rs:1003](../../../../src/batch.rs:1003), [src/batch.rs:1011](../../../../src/batch.rs:1011), [src/cli/format.rs:35](../../../../src/cli/format.rs:35)

**Problem** The reports already have input order, yet each report searches the input from the beginning for its own index. This also runs for files with no diagnostics, including the formatter.

**Evidence / scenario** At the default 20,000-file cap, the pass performs 200,010,000 name comparisons for unique names. Fix edit targets add more linear searches. This is an operation count, independent of parsing time.

**Suggested fix** Enumerate reports with their input index, skip position conversion for empty reports, and index edit targets once by stable file identity.

## A9-10 — Fix planning compares each edit with all earlier edits

**Category** Performance · **Severity** medium · **Confidence** high · **Effort** M

**Location** [src/batch.rs:459](../../../../src/batch.rs:459), [src/batch.rs:479](../../../../src/batch.rs:479), [src/batch.rs:488](../../../../src/batch.rs:488), [src/batch.rs:503](../../../../src/batch.rs:503)

**Problem** Conflict detection scans the full list of accepted edits, including edits for other files.

**Evidence / scenario** A round accepting one independent edit in each of 10,000 files checks 49,995,000 previous edits for overlap. These checks all fail on file identity. Independent edits in one file can incur the same cost.

**Suggested fix** Index accepted intervals per file and check adjacent intervals in offset order. Keep the existing rule that touching intervals conflict and accept or reject all edits of one fix together.

## A9-11 — Formatting a small file can allocate 122 MiB for the diff trace

**Category** Performance · **Severity** medium · **Confidence** high · **Effort** M

**Location** [src/cli/diff.rs:9](../../../../src/cli/diff.rs:9), [src/cli/diff.rs:86](../../../../src/cli/diff.rs:86), [src/cli/diff.rs:112](../../../../src/cli/diff.rs:112), [src/cli/diff.rs:121](../../../../src/cli/diff.rs:121)

**Problem** The diff fallback limits edit distance, but stores a quadratic trace before it reaches that limit.

**Evidence / scenario** When formatting changes every line of a 2,100-line file and the old and new lines have no common matches, the search reaches depth 4,000. Its snapshots retain 16,016,003 `isize` elements, about 122 MiB on a 64-bit host, before it falls back to replacing the middle.

**Suggested fix** Give the trace a byte budget and take the existing replacement fallback before allocating an over-budget snapshot, or use a linear-space diff.

## A9-12 — Partially parsed Turtle imports can be reported as fully loaded

**Category** Bug · **Severity** medium · **Confidence** high · **Effort** S

**Location** [src/imports/load.rs:708](../../../../src/imports/load.rs:708), [src/imports/load.rs:745](../../../../src/imports/load.rs:745), [src/imports/load.rs:754](../../../../src/imports/load.rs:754), [src/imports/worker.rs:133](../../../../src/imports/worker.rs:133)

**Problem** For ordinary Turtle, a syntax error sets no truncation status when the document also has a valid triple. The worker then selects `Loaded`.

**Evidence / scenario** An external Turtle vocabulary with a valid class declaration followed by an unfinished statement contributes the first declaration. Its importing file receives no `import-truncated` warning for the lost statement. The same status machinery can already report a partial RDF/XML import.

**Suggested fix** Use the first parse error to mark partial loads for Turtle-family documents with surviving triples. Preserve the original location when a header or base was inserted. Verify the diagnostic on both fresh and cached loads.

## A9-13 — The incremental oracle misses transient stale diagnostics

**Category** Quality · **Severity** medium · **Confidence** high · **Effort** S

**Location** [src/oracle.rs:90](../../../../src/oracle.rs:90), [src/oracle.rs:100](../../../../src/oracle.rs:100), [src/oracle.rs:118](../../../../src/oracle.rs:118), [tests/chaos.rs:2853](../../../../tests/chaos.rs:2853)

**Problem** At intermediate batches marked `analyse`, the oracle computes both documents’ diagnostics and discards them. It compares diagnostics with a fresh workspace only at the final state.

**Evidence / scenario** If an edit leaves a stale warning visible and the next edit clears it, all final comparisons can pass. The per-splice comparison checks the analysis, so it cannot catch a defect confined to retained diagnostics.

**Suggested fix** At requested intermediate checkpoints, compare both documents’ diagnostics with a fresh open on the current text. Exercise a warning that appears on one edit and disappears on the next.

## A9-14 — Explicit non-Unicode CLI arguments panic before error handling

**Category** Bug · **Severity** medium · **Confidence** high · **Effort** M

**Location** [src/main.rs:9](../../../../src/main.rs:9), [src/main.rs:16](../../../../src/main.rs:16), [src/cli/args.rs:144](../../../../src/cli/args.rs:144)

**Problem** The binary collects `std::env::args()` into strings before it starts the worker or enters CLI error handling. On Unix an argument need not be valid UTF-8.

**Evidence / scenario** Naming a `.ttl` file explicitly by a path containing a non-UTF-8 byte causes argument iteration to panic. A directory scan can find that same path. A user should get the result for the file or a normal usage error with exit 2.

**Suggested fix** Use `args_os` and keep path arguments as `OsString` or `PathBuf`. Validate text-valued options explicitly and cover Unix path bytes at the process entry point.

## A9-15 — An existing temporary file can be deleted after exclusive creation fails

**Category** Bug · **Severity** medium · **Confidence** high · **Effort** S

**Location** [src/cli/files.rs:522](../../../../src/cli/files.rs:522), [src/cli/files.rs:526](../../../../src/cli/files.rs:526), [src/cli/files.rs:534](../../../../src/cli/files.rs:534)

**Problem** The error handler unlinks the calculated temp path even when `create_new` failed because that path already existed.

**Evidence / scenario** If an interrupted previous run left the same target-specific name and the OS reuses its PID, the new write returns an error and deletes the pre-existing file. Cleanup should apply only to files the current operation created.

**Suggested fix** Put cleanup under an ownership guard established after successful creation. Retry with a unique name on collision and verify an existing file survives.

## A9-16 — The module boundary check misses a crate-root alias

**Category** Architecture · **Severity** low · **Confidence** high · **Effort** S

**Location** [src/lib.rs:217](../../../../src/lib.rs:217), [src/lib.rs:560](../../../../src/lib.rs:560), [src/lib.rs:567](../../../../src/lib.rs:567), [src/lib.rs:798](../../../../src/lib.rs:798)

**Problem** The boundary scanner resolves paths starting with `crate`, `self` or `super`. It does not record an alias for the crate root.

**Evidence / scenario** For example, a library module could import `use crate as project;` and refer to `project::features::writes`. The declaration has no `::` to inspect, and the second path has no recognized root. The layer test can therefore accept an ordinary source-level dependency outside its allowed set. The public-interface doctest separately checks that listed paths remain accessible, as documented.

**Suggested fix** Recognize crate-root aliases or forbid them in checked modules. Add this form to the synthetic boundary tests.

## A9-17 — The chaos watchdog can miss a completed over-budget iteration

**Category** Quality · **Severity** low · **Confidence** high · **Effort** S

**Location** [tests/chaos.rs:142](../../../../tests/chaos.rs:142), [tests/chaos.rs:171](../../../../tests/chaos.rs:171), [tests/chaos.rs:177](../../../../tests/chaos.rs:177), [tests/chaos.rs:2657](../../../../tests/chaos.rs:2657)

**Problem** Only the polling thread fails an iteration on elapsed time. Replacing or dropping the active slot records its duration but never compares it with the limit.

**Evidence / scenario** With the documented budget override set to 100 ms, a 200 ms iteration entirely between one-second polls can pass. Conversely, work generating the next mutation before `start` is charged to the previous input, so a timeout can name the wrong replay.

**Suggested fix** Give each measured iteration an explicit end that checks elapsed time. Keep polling to detect hangs and clear the previous slot before generating the next input.
