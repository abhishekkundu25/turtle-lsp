# Repo-wide audit: essential fixes

Static audit of `main` at `e45b2821` (version 0.21.3), 2 December 2026.

- **Audit:** 10 Astra 6.2 agents (high effort), one per area, read-only: 159 findings ([reports/](reports/)).
- **Triage:** 10 Gemini 4 Neon agents checked every finding against the code and sorted it: **40 MUST FIX, 89 SHOULD FIX, 30 SKIP** ([triage/](triage/)). Neon verified 157 of the 159 as real ("yes"); it lowered many severities.
- **This file:** the essential fixes, in the order to do them, grouped by theme, with the lead's adjustments. Nothing here was run: every item needs a failing test before its fix, as `AGENTS.md` asks.

Locations are `file:line` at `e45b2821`. IDs point into the reports (A1–A10) and the triage files (T1–T10).

## The short version

| Priority | What | Items |
|---|---|---|
| **P0** | A crash from untrusted input, lost user work, `check` passing on invalid data, wrong validation answers | 12 |
| **P1** | Wrong results and edits that break files; work that ignores cancel and limits | 19 |
| **P2** | Large speed gains on per-keystroke and per-scroll paths | 8 |
| | Total essential | 39 (of 40 MUST; A3-10 moved to SHOULD) |

Most of the 40 are small (effort S). The browser data-loss group and the SHACL dataset focus nodes are the largest (M).

## P0: fix first

### Crash

- **A5-1 — JSON-LD context recursion can overflow the stack and kill the server or CLI.** `define`/`expand` recurse without a depth limit (`src/jsonld/context.rs:1833`, `:1857`). A chain of term definitions of about 150 KB, in a local file or a **remote** context, overflows the thread stack. A stack overflow aborts the process; `catch_unwind` cannot catch it. Fix: carry a depth count and fail the definition past a limit (the module already has `MAX_DEPTH`/`MAX_CONTEXT_STEPS` for other paths). **S.**

### Lost user work (browser Editor, `web/app/`)

- **A10-1 — A read-only tab can overwrite files on disk.** It keeps the directory handle, so Save, Search and Replace, and Compare with Saved can write. Fix: drop write access with the ownership. **M.**
- **A10-2 — Save overwrites external changes without a check.** In-place Save writes the buffer without comparing the disk file with the version the tab loaded (`f.disk`). Fix: compare before writing; on a difference, show a conflict instead. **M.**
- **A10-3 — A workspace handover can lose unsaved edits.** The leaving tab flushes before it locks editing, ignores a failed flush, clears the dirty paths and confirms the handover anyway. Fix: lock, flush, confirm only on success. **M.**

### `check` passes when it should fail (CI relies on its exit code)

- **A7-4 — A warning can hide an error.** The last diagnostic dedup drops a `sh:Violation` when a `sh:Warning`/`sh:Info` has the same range and message, which is common because default messages do not name the shape. `check` then exits 0 on invalid data. Fix: keep the most severe of equal diagnostics. **S.**
- **A9-3 — An unreadable folder gives a passing result.** `scan_roots_capped` drops `read_dir`/metadata errors, so `check` and `format` exit 0 after a partial scan and `query` answers on partial data. Fix: report the error and fail the run. **S.**

### Wrong SHACL answers

- **A7-2 — A dataset can add a violation that is never reported.** A dataset overlay uses only the nodes its own triples mention as focus nodes, so a violation on a shared node reached through a multi-step path, `sh:node`, `sh:sparql`, dataset shapes or `rdfs:subClassOf` is skipped. Fix: widen the focus set to nodes that can reach the dataset's triples, or validate the affected shared nodes. **M.**
- **A7-5 — A failed nested check counts as "conforms".** `?failure`, a SPARQL error or timeout, a bad path or the depth cut make `conforms()` return `true`, and that is cached: false `sh:not` violations follow. Fix: a three-valued result (conforms, violates, unknown) that `sh:not`/`sh:or`/qualified shapes treat as unknown and do not cache. **M.**

### Edits that destroy data

- **A3-3 — A quick fix from an old diagnostic can delete a valid triple.** `quickfix::for_diagnostic` trusts the range in the client's diagnostic and clamps it to the current text, so after an edit, "remove unused prefix" can delete what replaced the line. Fix: re-match the diagnostic against the current analysis before building the edit. **M.**
- **A2-3 — Completion inside a SPARQL query in a Turtle string can break the file.** The mapper escapes only `\n` (`src/features/embedded.rs:482`), so a quote or backslash in the inserted text ends the Turtle string. Fix: encode replacement text for the outer literal's delimiter, for the main edit and prefix edits. **S.**
- **A9-1 — `check --fix` can overwrite a clean file with another file's bytes.** It keys files by a lossy display name; two non-UTF-8 Unix file names can collide. *Rare trigger, but it loses a file, and the fix is small:* key by `PathBuf`. **S.**

### Regression from #168

- **A6-5 — Repeat marking slows down after one large subject.** In `Graph::mark_repeats`, the whole-graph branch reuses one hash set with `clear()` (`src/rdf/graph.rs:492`); after a subject with many triples, every later subject with two or more triples pays the large capacity again, on every query and SHACL graph build. The overlay branch already replaces the set past 256 entries. Fix: the same here. **S.**

## P1: wrong results, broken edits, work without limits

### Wrong or broken output

- **A6-1 — RDF 1.2 triple terms in a query do not match the same term in the data** (`src/rdf/dataset.rs:65`): constant lookups and `VALUES`/`TRIPLE()` joins miss. **M.**
- **A2-1 — Completion writes the catalogue's main namespace, not the one the term uses** (`https://schema.org/` becomes `http://schema.org/`), so the inserted IRI differs, also from what a shape allows. **S.**
- **A2-2 — JSON-LD prefix import can add a second `@context` key** with the name of an existing non-prefix term. **S.**
- **A3-2 — Renaming a shared `prefixes.ttl` prefix misses SPARQL files and files that redeclare the prefix later**, and can change the wrong declaration. **M.**
- **A5-5 — JSON-LD IRI rename writes the new name even after its own check fails** (`src/jsonld/rename.rs:258`), so it can write a wrong IRI. **S.**
- **A10-4 — VS Code for the Web can apply an RDF/XML rename at the wrong place** when a `didChange` arrives in the same batch. **S.**
- **A1-1 — N-Triples and N-Quads remove `/.` segments from absolute IRIs** through base resolution (`src/syntax/parser.rs:1867`), merging distinct IRIs. **S.**
- **A3-4 — An escaped JSON-LD prefix gives wrong ranges and can panic in inlay hints** (`src/features/inlay.rs:50`). **M.**
- **A3-7 — Organise prefixes deletes prefixes a broken statement still uses** (it breaks organise-on-save while you repair a line). **S.**
- **RDF/XML accepts invalid input without an error and makes wrong triples** — **A4-5** (`rdf:datatype` with `rdf:resource`), **A4-6** (property attributes on a node element, the common `<owl:Class rdf:resource="…"/>` mistake), **A4-7** (non-QName names like `<ex:>` or `<p:a:b>`). Each is a few lines in `src/rdfxml/grammar.rs` / `xml.rs`. **S each.**

### Stale results in the editor

- **A8-2 — Closing an edited file without saving leaves its SHACL errors on other files** (default `shacl.onType`): knowledge reverts to disk, but SHACL is not run again. **S.**
- **A8-11 — Typing during a workspace-diagnostics pass leaves "ghost" diagnostics** for deleted files until a full pass finishes. **M.**

### Work that ignores cancel and limits

- **A7-1 — `sh:lessThan` runs an N × M loop** with no step charge, cancel check or result cap. **S.**
- **A7-3 — A cyclic or shared `sh:path` expands exponentially before any budget**, also in the lint on the editor's main thread (it can freeze the editor). **S.**
- **A7-11 — Placing each violation rescans the whole row:** O(V²), up to hundreds of millions of steps at the 25,000-result cap, with no cancel check. **S.**
- **A6-3 — `COUNT(DISTINCT …)` and other DISTINCT aggregates are not counted against `query.maxBufferedRows`** (vendor/spareval `eval.rs:1752`, `:2442`): a query can use memory past the limit. **S** (a vendor patch; record it in `vendor/spareval/PATCH.md`).
- **A6-9 — Some `MINUS` loops do not check cancel or the time limit** (vendor/spareval `eval.rs:1370`). **S** (vendor patch).

## P2: large speed gains

All on per-keystroke or per-scroll paths, at the sizes the project targets.

- **A4-2 — RDF/XML builds and interns every name's IRI on every parse** (`src/rdfxml/grammar.rs:861`): about 300,000 string builds and interner locks per parse of a 20 MB file like PATO, estimated 25–40% of its parse time, on every keystroke (RDF/XML is not spliced). Fix: cache by namespace binding and local name per parse. **S.**
- **A1-9 — TriG stops splicing after statement 64 of a graph block** (`src/syntax/splice.rs:937`): a check runs before its loop, so every later edit is a full parse. **S.**
- **A3-13 — Semantic tokens for a range scan the whole file two times on every scroll** (100,000-triple files). **M.**
- **A10-11 — The browser counts lines from the start of the file twice per keystroke**, in the page and in the worker; Replace All can freeze the tab. **M.**
- **A2-12 — Every Turtle completion scans all triples for embedded queries** before it checks that the cursor is in a string. **S.**
- **A2-14 — Unqualified completion shortens every described IRI with every prefix before filtering** (millions of checks at 100,000 terms). **M.**
- **A2-15 — JSON-LD completion builds all namespace candidates before keeping 200.** **M.**
- **A8-14 — Each `codeLens/resolve` refreshes the SPARQL file list on the main loop** (with reference lenses on by default): O(lenses × SPARQL files) `stat` calls, or a full walk without watchers. **S.**

## Moved down by the lead

- **A3-10 (hover shows an empty namespace for a JSON-LD prefix):** a wrong hover, not wrong data. SHOULD.
- **A1-3 = A3-1 (rename uses the prefixes at the end of the file):** real, but needs one prefix declared twice in a file. SHOULD; fix with the A3-2 work (one position-aware prefix scope).

## What the findings have in common

These patterns produced most of the 40. Fixing the pattern prevents the next bug of the same kind.

1. **Edits planned against an older document.** A3-3, A10-4, A8-2, A8-11, A10-1/2/3. An edit, a quick fix or a save does not check that the text or the disk file is still the one it was planned for. A version or content check before applying would stop this class.
2. **Prefix scope worked out separately in each feature.** A1-3/A3-1, A3-2, A3-9, A5-5, A5-13, A2-1, A2-2. Rename, go-to-definition, completion and JSON-LD each resolve prefixes their own way. One position-aware "prefixes in scope here" API, used everywhere, would remove the group.
3. **Text written into another syntax without encoding.** A2-3, A2-4, A3-4, A5-2, A5-3. Inserting into a Turtle string, a JSON key or an escaped name needs one shared encoder per host syntax.
4. **Budgets and cancellation applied in some loops, not all.** A7-1, A7-3, A7-11, A6-3, A6-9, A6-4. The rule "every loop over user data charges the budget and polls cancel" is not enforced; a helper that loops and charges, used by default, would make the safe way the easy way.
5. **Whole-file work for a small request.** A2-12, A2-14, A2-15, A3-13, A10-11, A8-14, A4-2. Filter and bound first (the code already has `Best`/`Fits` and range indexes), then build items.
6. **Readers that accept invalid input in silence.** A4-5/6/7, A1-5, A4-8. The tolerant readers keep going after errors, which is right for an editor, but they must still say that the input is invalid.
7. **Exit codes in CI.** A7-4, A9-3: a run that could not do its job, or found an error, must not exit 0.

## SHOULD FIX (89) — in short

Real, but rarer or smaller; most are S. The triage files list each with its one-line reason. Notable ones:

- **SHACL:** A7-7 (SPARQL targets drop some terms), A7-8 (a bad regex disables a check silently), A7-15/16/18 (deactivated or cross-file shapes in completion and lints).
- **Server:** A8-1 (startup race with `prefixes.ttl`), A8-4 (watchers miss `.TTL`/`.OWL` on Linux), A8-5 (an unreadable file keeps its old triples), A8-13 (startup requests wait for the whole index).
- **Query:** A6-4 (a cancelled query still builds the graph), A6-7 (`EXISTS` in an aggregate passes the join-width limit), A6-13/14 (row-length choice in `Index::quads`; parser cloned per prefix).
- **CLI:** A9-9 and A9-10 (quadratic steps in `check` and `check --fix` on large workspaces), A9-5 (redirected JSON-LD imports), A9-14 (non-UTF-8 arguments panic).
- **Browser and VS Code:** A10-5/6 (store and conflict handling), A10-8 (Replace All stops at the display cap), A10-13 (a late Pages deploy can win), A10-15 (VS Code for the Web ignores added folders), A10-16 (`build.lua` misses the Windows ARM build).
- **Completion and features:** A2-4, A2-5, A2-13, A3-5, A3-8, A3-9, A3-14–17.

## Skipped (30)

By design, too rare, or too small. Examples: A4-1 (DTD attribute defaults, matches `oxrdfxml`), A1-11 (the global IRI interner never frees, by design), A7-14 (decimal precision past 15 digits, documented), A8-3 (two non-VS-Code processes with same-named query files), A6-10 (interruptible sort in the vendored evaluator). Each has its reason in its triage file.

## Suggested order of PRs

Each with a failing test first, light local checks, CI for the rest.

1. **Crash and regression (S):** A5-1, A6-5.
2. **CI exit codes (S):** A7-4, A9-3, A9-1.
3. **Browser data loss (M):** A10-1, A10-2, A10-3 (one PR, one owner of the save/handover state).
4. **SHACL correctness (M):** A7-2, A7-5, then the budget items A7-1, A7-3, A7-11.
5. **Stale edits (M):** A3-3, A10-4, A8-2, A8-11 — with the "check the version before applying" rule.
6. **Prefix scope (M):** one position-aware scope API, then A3-2, A1-3/A3-1, A5-5, A2-1, A2-2.
7. **Encoding into host syntax (S):** A2-3 (and A2-4, A3-4).
8. **Readers (S):** A1-1, A4-5, A4-6, A4-7.
9. **Query engine (S, vendor patches):** A6-1, A6-3, A6-9.
10. **Performance (S–M):** A4-2 and A1-9 first (largest gain, smallest change), then A3-13, A10-11, A2-12, A2-14, A2-15, A8-14 — each with a before/after measurement.
