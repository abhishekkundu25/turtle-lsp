# 12: `check` reports the reasoning findings the editor shows

**What to build:** spec decision 12. Finding: `B1/S10/S10b-3`. With
`reasoning.diagnostics` on, the editor shows `turbowl/…` errors and
`check` exits 0: `batch::Input` has a SHACL step and no reasoning step
(`Input::try_diagnostics`, `src/batch.rs` ~:633-660, leaves
`DiagnosticInputs::reasoning` empty), and `--select turbowl/cax-dw` is
refused as an unknown code (`src/cli/output.rs`, `CODES` ~:365-538,
`is_known_code` ~:544-546).

**Decision D3(a): recommended yes.** `Input::reasoning`, beside
`Input::shacl` (~:664-690), returns nothing unless the settings turn
reasoning and its diagnostics on; otherwise it runs
`reasoning::run_inline` once (`Spawn::Inline`: `batch` also runs in the
browser) and `analyse_in` (~:274, ~:293-297) passes each file's findings
to `try_diagnostics`. The project-prefix map the job needs is built today
inside `Server::reason` (`src/server.rs` ~:1977-1987); that loop becomes a
helper in `reasoning` that takes a closure, and the server and `batch` call
it. A run that stops at its time or size limit gives the note
`reasoning-skipped`, and `src/cli/check.rs` (~:117-133) treats it as it
treats `shacl-skipped` today: a warning that `--min-severity` never
hides, kept also from a context file. The exit code follows the warning
rules (exit 1 only with `--max-warnings 0`); exit 2 for a skipped SHACL
or reasoning run is not introduced here (the earlier audit left that
question with the maintainer). **If the maintainer chooses no**, this
ticket is S: the help text (`src/cli/mod.rs`) says that `check` does not
reason, the close-out (ticket 24) says the same in README ~:538-543, and
nothing else changes.

**Decision 10-D (local): recommended "`is_known_code` accepts the
`turbowl/` prefix, and `CODES` lists `reasoning-skipped`, `turbowl/more`
and `turbowl/internal`".** TurbOWL v0.2.3 exports no list of its 17 rule
codes, so a copied list would go stale on the next TurbOWL release. If the
maintainer wants `codes` and `explain` to list each rule, then the 17
codes are listed and a test ties the list to `at_fault`
(`src/reasoning/diagnostics.rs` ~:151-166).

Nothing is needed from TurbOWL beyond the pinned v0.2.3 (`Cargo.toml`
~:50); turbowl#22 is not a prerequisite (without it a CLI run can pass its
10 s limit by one round).

**Blocked by:** 11 (lock: `analyse_in`). **Status:** done. **Size:** M
(about 120 lines).

Files: **`src/batch.rs`** (~:274, ~:293-297, ~:648-654, new `Input::reasoning` after ~:690), `src/reasoning/mod.rs`, `src/reasoning/worker.rs` (the helper), **`src/server.rs`** (`reason` ~:1962-1990), **`src/cli/output.rs`** (~:365-546), **`src/cli/check.rs`** (~:122-133), **`test/cli.test.mjs`**, **`tests/diagnostics_agree.rs`**, `test/cli-codes.test.mjs`.

- [ ] Red first: `test/cli.test.mjs`, "check: reasoning findings are reported when reasoning.diagnostics is on" beside "check: one file is checked with the workspace's prefixes and shapes as context": `turtle-lsp.json` `{"reasoning":{"rules":"default","diagnostics":true}}`, `ex:Cat owl:disjointWith ex:Dog . ex:tom a ex:Cat, ex:Dog .`: `error[turbowl/cax-dw]` on `ex:tom`, exit 1; `check --select turbowl/cax-dw` is accepted. Fails on the base (no output, exit 0; "unknown diagnostic code").
- [ ] A run cut by `reasoning.maxTriples: 1` reports `reasoning-skipped` once, as a warning that `--min-severity error` does not hide (exit 0; exit 1 with `--max-warnings 0`), the same as `shacl-skipped`; with reasoning off, `check` output and time are as on the base.
- [ ] Class test: `tests/diagnostics_agree.rs`, `an_open_document_has_the_reasoning_findings_check_reports`: the same text and `Settings::from_layers` in `Embedded` (ticked until `due_in_ms()` is `None`) and in `batch::analyse` give equal lists.
- [ ] `test/cli-codes.test.mjs`: `codes` lists `reasoning-skipped`; `every_known_code_has_a_description_and_the_table_has_no_repeats` passes.
- [ ] Budget: `node bench/perf.mjs --only check-cli` (row `check-workspace`; reasoning off) does not move outside the spread.
- [ ] fmt, clippy, lib unit tests, `cargo test --test diagnostics_agree`, `test/cli.test.mjs`, `test/cli-codes.test.mjs`, `test/reasoning.test.mjs`, `node web/build.mjs` and `web/test/engine.test.mjs` (the browser engine builds `batch`).
