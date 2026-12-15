# Root-Cause Fix Plan — `turtle-lsp`

**Baseline:** `main` at `60018c14` (`$SP/plan-main`), keeping all module rules in `AGENTS.md`, `ARCHITECTURE.md`, and `src/lib.rs::boundaries`.
**Merged inputs:** `BUGS-neon.md` (18 clusters + 20 singletons), `BUGS-astra.md` (57 clusters + 11 singletons), `PERF.md` (8 clusters, 43 rows + issue #217), and `OTHER.md` (17 clusters: deduplication, architecture, clients, installers, browser, tests, docs).
**Open PRs already in review (not re-planned; dependencies noted):** `#216`, `#219`, `#220`, `#221`, `#227` (`abhishekkundu25/turtle-lsp`) and `abhishekkundu25/turbowl#22`.

---

## Executive Summary

**Thesis.** Across 394 rows in `ALL-BUGS.tsv`, 43 performance rows (+ ~30 non-bug scaling notes + issue `#217`), and 17 deduplication/client/architecture clusters, the defects trace back to **12 missing or leaky foundations** — shared types, invariants, state machines, and single-source tables. Fixing those **12 Foundations (`F1`–`F12`)** closes **343 of 355 open distinct bugs (96.6%)**, **100% of open Critical (8/8)**, **100% of open High (39/39)**, **100% of performance bugs (42/42 distinct)**, and **16 of 17 `OTHER.md` clusters**, leaving only **12 true local singletons** (0 critical, 0 high) plus one structural hygiene/CI pass. All **8 open critical bugs** *(note: `ALL-BUGS.tsv` holds 11 raw critical rows = 2 in PR `#227` + 1 duplicate `B1/S8/X1` + **8** distinct open criticals)* are eliminated in the **first 5 PRs**.

- **Top 5 Foundations by severity (`F4`, `F2`, `F1`, `F5`, `F3`)**: **154 distinct bugs** (`8C / 20H / 94M / 32L`) — **100% of Critical**, **51% of High**.
- **Top 10 Foundations (`F1`–`F6`, `F8`–`F11`)**: **320 distinct bugs** (`8C / 39H / 201M / 72L`) — **90.1% of all open bugs**, **100% of Critical & High**.
- **Coverage balance:** `343 (F1–F12) + 12 (Singletons) + 3 (PR #227) + 34 (Merged duplicates) + 2 (Non-bug TSV headings) = 394 rows` (**0 unplaced, 0 double-counted**).

### The 12 Foundations

| ID | Foundation | Core Primitive & Module (`pub(crate)`) | Distinct Bugs (`C/H/M/L`) | +Dups | Perf / Other Absorbed | Size / Risk |
|---|---|---|---:|---:|---|---|
| **F1** | One File-Text, Line-End, Position & Atomic Write Boundary | `syntax::{strip_bom, lines}`, `workspace::disk::read_file_stamped`, owned non-fsync `cli::files::write_back`, checkpointed `analysis::LineStarts` | **19** (`2/1/8/8`) | +2 | `P4`, `P8` (100× CLI write), `O3`, `O4` | M / Med |
| **F2** | Canonical Document Identity, Single Active Layer, Dependency Graph & File-Kind Table | `workspace::uri::DocKey`, single layer (open/stdin > disk > external), `workspace::deps` → `Effects` + reparse barrier + `stale_open`, `kinds::ROWS` → `data/file-kinds.json` | **30** (`2/4/20/4`) | +2 | `P3` (`b2-T5-9`), `P6`, `O1`, `O11` | L / High |
| **F3** | Hardened LSP Wire, `worker::Latest`, `ClientCaps`, Settings Layers & Typed Change Channels | `server::wire` frame boundary, `worker::Latest<J, O>`, 3-state `server::layers` + `Layer::File`, `ClientCaps`, typed `knowledge::Changes`, versioned async diags, async hover | **27** (`1/2/19/5`) | +3 | `P6`, `P8` (hover stall), `O2`, `O7`, `O12` | L / Med |
| **F4** | Browser Persistence State Machine, Shared `WorkerHost`, Client Lifecycle & Graph UI | `{disk, backup, live, dirty}` 3-way store (`web/app/`), shared `WorkerHost` (`lsp-host.js`), `(owner, gen)` tokens (VS Code/JetBrains/Neovim/Web), cycle-safe O(N log D) `web/app/graph/` | **34** (`2/9/21/2`) | +0 | `P3` (`b2-T10-22`), `P6`, `P8` (EDT), `O13`, `O14`, `O15`, `O17` | L / Med |
| **F5** | Parser-Driven Completion Cursor & Unified XML/JSON-LD Member Infrastructure | `rdfxml::xml::Scanner`/`cursor` (deleting 5 scanners), `jsonld::json::path_to`, `ofn::expected` phase machine, lexer-checkpoint slots + lexical gate | **44** (`1/4/26/13`) | +9 | `O5`, `O9` (JSON-LD `path_to`) | L / Med–High |
| **F6** | Graph-Verified Edit Pipeline, Neutral Rename Helpers & Filtered Batch Transaction | `EditTransaction` (sorted range map, single-pass splice, CLI filters), `RenamePlan` + JSON-LD `SourceIndex` + post-edit `G[old↦new]` check, `syntax::text_edit` guards, `SparqlFixer` | **55** (`0/14/35/6`) | +6 | `P1` (`A2-15`), `P3` (`S4-1`, `b2-T3-10`, `b2-T7-14`), `P4`, `P6`, `O11`, `O12` | L / High |
| **F7** | Bidirectional Prefix Scope Engine, Contiguous Directive Runs & Indexed `Shortener` | O(1) namespace-indexed `syntax::names::Shortener`, `features::prefixes::{Sweep, QuerySweep}` & run iterator, `ofn::PrefixTable`, reverse IRI lookup, JS `Map` | **13** (`0/0/9/4`) | +1 | `P2` (all 5 + 8 notes), `P1` (`S1-5`, `b2-T3-11`), `O6` | M / Low–Med |
| **F8** | Canonical `TermKind`, Typed `Knowledge` Index, Role Separation & Ordered-Set Dedup | `Knowledge::term_kind` (deleting 4 `ends_with` copies), `vocab.tsv` `Datatype`, ordered `Vec`+`FxHashSet` (`P1`), grammatical `Role` vs assertion, bounded `symbols` & final-span `inlay` | **20** (`0/2/9/9`) | +0 | `P1` (linear scans), `P3` (`A4-20`, `ordered`), `O8` | M / Low–Med |
| **F9** | Explicit-Failure, Sound & Reused SHACL Engine, Unified Model/Vocab & Honest Status | `shacl::{vocab, model}` explicit failures, `CompiledShapes` overlay reuse, sound recursion + per-root memo + super-linear metering, tokenized `shacl::sparql`, exact `shacl::literal`, `diagnose`/CLI reasoning + Toolbox status | **43** (`0/1/28/14`) | +2 | `P5` (all 5), `P1` (`A4-12`), `P3` (`T2-13`, `b2-T4-6`, `b2-T5-7`), `O10`, `O12` | L / Med |
| **F10** | Fault-Tolerant, Budgeted Frontends: JSON-LD, RDF/XML, OWL & SPARQL | `jsonld` fault isolation, frozen scoped base, expanded-IRI byte budget, `Cow`/arena (**#217**); `rdfxml`/`ofn`/`owx` limits & recovery; `vendor/spargebra` patches + `sparql::prepare_spargebra` | **31** (`0/2/20/9`) | +5 | `P7` (all 3 + **#217**), `P6` (SPARQL), `O9` | L / Med–High |
| **F11** | Representation-Aware Import Fetch, Scanner-Backed Catalog & Indexed Import Worker | `fetch` 2xx/scheme/RFC 8288 `Link`/`(URL, Accept)` cache, `imports::load` `ContextLoader`+`prefixes.ttl`+`final_url`, `Scanner`-backed `catalog`, indexed `imports::worker` | **17** (`0/0/15/2`) | +1 | `P1` (`A5-13`), `P6` (`b2-T7-6`, `Catalog::scan`), `O5`, `O11` | M / Med |
| **F12** | Verified Staged Binary Installation, Release Matrix & Platform Discovery | Release-target fixture (`.github/workflows/release.yml`), `build.lua` pre-swap probe + Cargo JSON + `tar.exe` + signal check, `install.sh` `printf`/CRLF, JetBrains `ServerLocator` provenance + `.exe` | **10** (`0/0/10/0`) | +0 | `O16` | M / Low |
| — | **Total across `F1`–`F12`** | | **343** (`8/39/220/76`) | +31 | All 42 distinct perf bugs + #217 + P8 + O1–O17 | |

### PR Order at a Glance (All 8 Open Criticals Closed in PRs 1–5)

| Wave | PRs | Focus & Foundations | Bugs Closed (`C/H/M/L`) | Critical / High Highlights | Open-PR Dependencies |
|---|---|---|---|---|---|
| **Wave 1: Stop Data Loss & Crashes** | **PR 1–PR 5** | `F1a` (`write_back` + BOM), `F4a` (Browser persistence), `F2a` (`DocKey` + active layer), `F3a` (LSP wire), `F5a` (JSON-LD `path_to` + completion) | **35** (`8/7/14/6`) | **All 8 open Criticals**: `A5-1`, `b2-T3-5`, `b2-T10-7`, `b2-T10-8`, `b2-T6-7`, `b2-T1-11`, `X-1`, `T2-01` + **7 High** (`b2-T10-4,9,10,11`, `A5-10`, `A2-12`, `T2-10`) + **100× CLI write speedup** | PR `#227` (PR 1), PR `#216` (PR 5) |
| **Wave 2: Core Text, Workspace, Protocol & Client Lifecycles** | **PR 6–PR 12** | `F1b` (Lines/`LineStarts`), `F2b` (Deps/`Effects`), `F2c` (`kinds.rs` matrix), `F3b` (`worker::Latest`/`layers`/`ClientCaps`), `F3c` (Typed channels/hover/mirror), `F4b` (`WorkerHost`/Browser/Graph), `F4c` (VS Code/Neovim/JetBrains) | **87** (`0/11/60/16`) | `S9-3`, `S9-8`, `b2-T1-12`, `b2-T8-10`, `A1-14`, `b2-T8-1`, `b2-T10-3,12,13`, `b2-T8-8`, `b2-T9-17` + `test/lsp-client.mjs` framer | PR `#219`, `turbowl#22` (PR 9–10) |
| **Wave 3: Completion, Prefix Engine & Verified Edits** | **PR 13–PR 18** | `F5b` (XML/OFN completion), `F5c` (Turtle/SPARQL completion), `F7` (Prefix/`Shortener`), `F6a` (`EditTransaction`/fixes), `F6b` (Cross-syntax verified rename), `F6c` (JSON-LD `SourceIndex`/rename) | **100** (`0/16/64/20`) | `A2-07`, `T2-19`, `S10b-1,2`, `A2-15`, `A4-13`, `b2-T3-1`, `A4-06`, `S4-1` (22 s stall), `A2-18`, `S3-01`, `A2-02,03`, `b2-T1-1,8,14` | PR `#220` (PR 14), PR `#221` (PR 13), PR `#216` (PR 16–18), PR `#227` (PR 15–16) |
| **Wave 4: Knowledge, SHACL, Frontends, Imports, Installers & Hygiene** | **PR 19–PR 27** | `F8` (`TermKind`/`P1`/symbols), `F9a` (SHACL engine/status), `F9b` (SHACL-SPARQL/XSD), `F10a` (JSON-LD + `#217`), `F10b` (RDF/XML & OWL), `F10c` (`spargebra`/SPARQL), `F11` (Imports), `F12` (Installers), `PR 27` (12 Singletons + `boundaries`/CI) | **133** (`0/5/88/40`) | `A3-4`, `A4-20` (11 MB outline), `b2-T10-1`, `A2-14` (158 MB RSS), `A2-16` + **Issue `#217`** | PR `#216` (PR 19–20), PR `#219` (PR 22 baseline), PR `#220` (PR 24), `turbowl#22` (PR 20) |

---

## 1. Reconciliation of Bug Clusterings (Neon vs Astra)

Comparing `BUGS-neon.md` (18 clusters, 20 singletons, 32 duplicates) and `BUGS-astra.md` (57 clusters, 11 singletons, 33 duplicates) against `$SP/plan-main` yields **10 concrete reconciliation decisions**:

1. **Duplicate `A1/S2/S2-9` → `A1/S2/S2-3` (Astra confirmed in code).** Verified in `vendor/spargebra/src/parser.rs:2603-2609` and `src/sparql/validate.rs:167-178`: `keyword_text` consumes `literal.len()` before failing, advancing `peg`'s furthest error past `start` and drowning out both missing operands (`ENCODE_FOR_URI`) and `BIND` semantic checks. Fixing `keyword_text` to fail at its start deletes `locate`'s length-subtraction workaround and closes both.
2. **Duplicate `B1/S3/S3-K1` → `A1/A2/A2-06` (Neon confirmed in code).** Verified in `src/jsonld/expand.rs:1166-1171`: both stem from `Property { key: ispan, .. }` placing the synthetic `@index` predicate span on the map key instead of the `@index` definition (`S3-K1` explicitly cites `#228 A2-06, wider`).
3. **Duplicate `A1/S4/S4-7` → `B1/S4/S4b-4` (Astra confirmed in code).** Verified in `src/features/completion/rdfxml.rs:579-616`: `iris()` reads `k.described_terms()`, which includes the IRI parsed from the cursor's own empty (`""` → base) or half-typed attribute. Filtering cursor-only self-uses closes both (and `A1/S6/S6-4` in OWL/XML).
   *Result: 34 merged duplicates (31 agreed + 3 verified above), 358 distinct bugs (3 in PR `#227` + 355 open), 2 non-bug Markdown heading rows (`A1/S8/Checked`, `A1/S8/Still`) = 394 rows.*
4. **File kinds & eligibility (`W4`/`O1` over Neon's split across `C3`/`C7`/`C8`/`C12`).** Verified in `src/workspace/kinds.rs:71-91`: all 9 file-kind/case/eligibility bugs (`B1-S9-1`, `B1-S9-8`, `b2-T5-4`, `b2-T6-13`, `b2-T8-10`, `b2-T8-18`, `b2-T9-2`, `b2-T9-3`, `b2-T10-15`) are drift from `ROWS` and belong in **F2**.
5. **Completion across all syntaxes is one structural defect (`F5`).** Astra's `C1`, `C2`, `C3` and the completion half of `J3` are merged into **F5** (plus `O5`'s unification of 5 XML scanners) because every syntax fails for the same reason: completion re-parses text with a second ad-hoc scanner instead of querying the parser's state.
6. **Prefix shortening & `Sweep` (`R5`/`F7`/`P2`/`O6` over Neon's split across `C6`/`C9`/`C10`/`C16`).** Verified in `src/syntax/names.rs:116-137` and `src/features/prefixes.rs`: linear `Shortener::split`, per-ref `Scope::in_query`, `ofn` prefix maps, and contiguous directive runs are one bidirectional prefix engine (**F7**).
7. **Ordered-set membership (`F9`/`P1` into `F8`) & SHACL shape projection (`S6`/`P2`/`O10` into `F9`).** Linear `Vec::contains` loops (`A5-8`, `T2-15`, `b2-T4-5`, `A1-15`, `b2-T6-15`) share one ordered-set pattern with `Knowledge::term_kind` (**F8**). All SHACL completion/lint/embedded-SPARQL bugs (`T2-08`, `T2-09`, `T2-13`, `A1-08`, `b2-T4-6`, `S7-3`, `A4-02`, `S7-7`, `b2-T5-7`) share `shacl::model` + by-subject projection (**F9**); `S7-15` (`vocab.tsv` `Datatype` kind) lives in **F8** and is consumed by **F9**.
8. **Text/Line-End/Position + File I/O (`W10`/`I1`/`W6`/`F1`/`O3`/`O4`/`P4`/`P8` → `F1`).** BOM stripping, pre-read `Stamp`, owned atomic `write_back`, universal `syntax::lines`, and checkpointed `LineStarts` form one bottom-most text/file layer (**F1**).
9. **Server vs Client concurrency boundary (`F3` vs `F4`).** Astra's `W9` mixes Rust server `run_query` with JS/TS/Java client panels. Splitting Rust server concurrency (`worker::Latest`, `server::wire`, `server::layers`, `ClientCaps`, typed `knowledge::Changes` → **F3**) from client/browser persistence & lifecycle (**F4**) keeps PRs aligned to single toolchains while enforcing the same `(owner, gen)` invariant on both sides.
10. **Singletons discipline (`principle-subtract-before-you-add`).** Astra's 57 clusters over-split local fixes; Neon's 20 singletons left 8 bugs outside foundations whose primitives already close them (`S1-3`, `S2-4`, `b2-T4-7` → **F1**; `B1-S9-2` → **F3**; `S10-4` → **F4**; `S8-6`, `S8-10`, `A1-07` → **F7**; `A4-14`, `A4-16`, `A4-17`, `S8-7`, `S8-9`, `b2-T4-9` → **F8**). Exactly **12 true local singletons** remain (Section 3A).

---

## 2. The 12 Foundations (`F1`–`F12`)

Every Rust primitive below is `pub(crate)` unless an external consumer (`tests/`, `examples/`, `web/engine`, `src/main.rs`) names it (in which case its path joins `src/lib.rs`'s doctest). Every placement respects `src/lib.rs::boundaries` (`syntax` names only `syntax`; libraries name no LSP/JSON crates; nothing below `server` names `crate::server`).

---

### F1 — One File-Text, Line-End, Position & Atomic Write-Back Boundary
- **Principles:** `principle-fix-root-causes`, `principle-foundational-thinking`, `principle-subtract-before-you-add`, `principle-laziness-protocol`
- **Defect removed:** Disk readers/writers duplicate BOM stripping, stamp capture, and temp-file cleanup with TOCTOU overwrite races and 100× `F_FULLFSYNC` stalls, while 10+ line-break/position walkers assume `\n`-only or scan linearly from byte 0.
- **Design & module placement:**
  1. `src/syntax/mod.rs` & `src/syntax/lines.rs`: `pub(crate) fn strip_bom(s: &str) -> (&str, bool)` and `lines::{Eol, detect_eol, is_line_end, line_bounds, line_removal_span, has_blank_line}` (inside `syntax`, reachable by every module). Route `extensions/run_query.rs`, `settings.rs`, `ofn/expected.rs`, `syntax/{parser,sniff}.rs`, `layout/{doc,printer}.rs`, `features/{quickfix,refactor,symbols}.rs`, `sparql/features/{actions,completion,outline}.rs`, `query/mod.rs`, and `imports/ntriples.rs` through them; delay trailing printer spaces until visible text (`layout/printer.rs`); fold only own-line comments and compare closing tokens against token *end* lines (`symbols.rs`, `outline.rs`).
  2. `src/workspace/disk.rs` & `src/cli/files.rs`: one `read_file_stamped(path, max_bytes) -> Result<ReadFile>` capturing `Stamp` *before* reading bytes. In `write_back`, wrap exclusive `create_new` in an RAII `StagingFile` guard (created only *after* creation succeeds, so a pre-existing temp file is never unlinked), re-verify `Stamp` before atomic rename (or conflict-safe exchange/abort), drop per-file `f.sync_all()` (`F_FULLFSYNC` — **P8**, cutting 2k-file writes from 9.45 s to ~0.1 s), and parallelize `write_back` with `rayon`.
  3. `src/analysis.rs`, `src/workspace.rs`, `web/app/{lsp-host,text,app}.js`: validate monotonic `didChange` versions before committing; use `saturating_add` + line-end clamping in `utf16_to_bytes`; add ASCII fast-path / UTF-16 checkpoints to `LineStarts::offset` and skip suffix shift in `LineStarts::replace` when `grown == 0`; mirror negotiated encoding + line clamping in `lsp-host.js` and LF-normalized selection offsets in Toolbox (`app.js`).
- **Deletes:** `FileStamp`/`read_text` copies in `cli/files.rs`, `std::fs::read_to_string` in `run_query.rs`/`cli/query.rs`, raw `b'\n'`-only scanners in 8 files, duplicate UTF-16 walks in `analysis.rs` and `web/app/editor-lsp.js`, per-file `f.sync_all()`, and path-only temp-file cleanup.
- **IDs closed — 19 distinct (+2 dups = 21 rows): 2C / 1H / 8M / 8L** | *Perf:* `P4` (`b2-T4-1`, `b2-T4-2`, `b2-T4-4`), `P8` (`write_back` `F_FULLFSYNC`) | *Other:* `O3`, `O4`
  - **C:** `A1/A5/A5-1`, `B2/T3/b2-T3-5`
  - **H:** `A1/S9/S9-3`
  - **M:** `A1/S1/S1-2` *(+dup `A1/A1/A1-02`)*, `A1/S2/S2-7`, `B2/T4/b2-T4-1` **perf**, `B2/T4/b2-T4-2` **perf**, `B2/T4/b2-T4-8`, `B2/T6/b2-T6-8`, `B2/T10/b2-T10-6`, `B2/T10/b2-T10-14`
  - **L:** `A1/S1/S1-3` *(+dup `B1/S2/S2b-7`)*, `A1/S2/S2-4`, `A1/S5/S5-5`, `A1/S9/S9-2`, `A1/A1/A1-09`, `A1/A1/A1-10`, `B2/T4/b2-T4-4` **perf**, `B2/T4/b2-T4-7`
- **Property test / oracle:** (1) Pre-existing temp file + concurrent save during `write_back` leaves both intact and reports conflict; (2) metamorphic LF/CRLF/CR-only + leading-BOM equivalence across all 9 syntaxes, settings, and closed queries; (3) `LineStarts` randomized UTF-16/CRLF/astral/overflow oracle against `line-index` + `timing_` linear scaling on long lines and equal-length batches; (4) `bench/perf.mjs` `cli-format-write` within ~3× of `format --check`.
- **Size / Risk / Prerequisites:** **Size M, Risk Medium**. Rebase `PR 1` on open **PR `#227`** (CLI BOM).

---

### F2 — Canonical Document Identity, Single Active Layer, Dependency Graph & File-Kind Table
- **Principles:** `principle-foundational-thinking`, `principle-model-the-domain`, `principle-encode-lessons-in-structure`
- **Defect removed:** Open buffer URIs, canonical filesystem paths, and external-import layers collide or leak across `workspace`, `knowledge`, `reasoning`, `shacl_validate`, and `batch`, while cross-file dependencies (`prefixes.ttl`, JSON-LD contexts, catalogs) and 7 hand-copied extension/case tables drift out of sync.
- **Design & module placement:**
  1. `src/workspace/uri.rs` & `src/workspace.rs`: separate `DocKey` (exact open buffer URI retaining query/fragment instead of path round-trip in `normalize_uri`) from `PhysicalPath` (canonical path on disk, resolving symlinks for CLI stdin in `cli/files.rs`). Enforce **one active layer per canonical file** (open buffer / stdin > disk > external import) across RDF *and* SPARQL `DocKind`, masking disk RDF and external copies while open and restoring cleanly on close; sort `shacl_validate` datasets by canonical URI rather than `Source::Open` before `Source::Disk`.
  2. `src/workspace/{prefixes,contexts,disk}.rs` & `src/server.rs`: track saved-disk vs live-open `prefixes.ttl` snapshots separately (taking stamp before read, parsing with `prefixes.ttl`'s URI as base, exposing unsaved new `prefixes.ttl` to open docs, diffing before invalidating only descendant SPARQL files); fast-return `context_changed` on empty uses; expand *all* directory deletions by indexed descendants regardless of suffix (clearing `prefix_dirs`, `prefix_files`, `context_users`, catalogs); make *every* `Workspace` mutator (`set_context_loader`, `set_network`, `add_reparsed`, `merge_initial_index`, folder deletes) return `Effects`; track `reparse_in_flight` + dirty open contexts as a consistency barrier before cross-file `rename`/`references`/`definition`; track `stale_open` in `Workspace` so `Workspace::knowledge()` is O(1) on clean batch runs (`b2-T5-9`).
  3. `src/workspace/kinds.rs` + `data/file-kinds.json`: keep `kinds::ROWS` as the sole table; project it into case-aware `server::WATCHED_FILES`, `syntax::path_ext`, one closed-SPARQL eligibility check (`scan_reaches`) shared by `workspace_diagnostics` and `didClose`, VS Code Web `.json` context sync (`editors/vscode/src/web/files.ts`), VS Code `ofn` graph menus, Neovim case-insensitive extensions + `BufReadPre` modeline exemption, and Browser Toolbox/Editor classification.
- **Deletes:** Lossy `normalize_uri` for buffer keys, `Source::Open`-before-`Disk` sort, `is_watched_file` dir-delete skip, shared open/disk `prefixes.ttl` cache corruption, per-file clean-batch scans, and 6 duplicate extension/case tables.
- **IDs closed — 30 distinct (+2 dups = 32 rows): 2C / 4H / 20M / 4L** | *Perf:* `P3` (`b2-T5-9`), `P6` (`context_changed`, `invalidate_open_prefixes`) | *Other:* `O1`, `O11` (`Workspace -> Effects`)
  - **C:** `B2/T6/b2-T6-7`, `B2/T1/b2-T1-11`
  - **H:** `A1/A5/A5-10`, `A1/S9/S9-8` *(+dup `A1/A5/A5-7`)*, `B2/T1/b2-T1-12`, `B2/T8/b2-T8-10`
  - **M:** `A1/S9/S9-1`, `A1/A5/A5-12`, `B2/T5/b2-T5-8`, `A1/S9/S9-5`, `A1/S9/S9-6`, `A1/S9/S9-7`, `A1/S9/S9-9`, `A1/A5/A5-2`, `A1/A5/A5-6`, `B1/S9/B1-S9-6`, `B1/S9/B1-S9-7`, `B2/T6/b2-T6-12`, `B2/T7/b2-T7-11`, `B2/T5/b2-T5-9` **perf**, `B1/S9/B1-S9-1`, `B2/T5/b2-T5-4`, `B2/T6/b2-T6-13` *(+dup `B2/T5/b2-T5-5`)*, `B2/T9/b2-T9-2`, `B2/T9/b2-T9-3`, `B2/T10/b2-T10-15`
  - **L:** `B1/S3/X-2`, `B1/S9/B1-S9-5`, `B1/S9/B1-S9-8`, `B2/T8/b2-T8-18`
- **Property test / oracle:** (1) Multi-layer identity test (two `?rev=` URIs, language-ID override to SPARQL, symlinked stdin, local `owl:imports` alias); (2) differential multi-file `oracle::check` replaying creates/edits/saves/dir-deletes (including `.ttl`-named dirs, `prefixes.ttl`, contexts, catalogs) during initial index against a fresh workspace; (3) table-driven parity test from `data/file-kinds.json` across Rust, `WATCHED_FILES`, VS Code, Neovim, JetBrains, and Browser in lower/UPPER/mixed case.
- **Size / Risk / Prerequisites:** **Size L, Risk High** (split into 3 PRs: `PR 3` identity/layer, `PR 7` deps/Effects/barrier, `PR 8` file-kind table). Decide virtual `?rev=` indexing policy first (Section 6).

---

### F3 — Hardened LSP Wire, `worker::Latest`, `ClientCaps`, Settings Layers & Typed Change Channels
- **Principles:** `principle-boundary-discipline`, `principle-model-the-domain`, `principle-foundational-thinking`
- **Defect removed:** One bad JSON-RPC payload or pre-`initialized` notification kills the stdio server, hand-rolled worker/cancel/config loops race and overwrite newer results, capabilities are assumed rather than negotiated, and one coarse `described_generation` counter starves or misses cross-file refreshes.
- **Design & module placement:**
  1. `src/server/wire.rs` & `src/server.rs`: own LSP frame reading so lone UTF-16 surrogates decode leniently (U+FFFD) or return `-32700` without crashing; loop ignorable notifications (handling `exit`) in `initialize_finish`; monitor `params.process_id` on stdio; wrap `publish_dirty`, `ensure_indexed`, and response matching inside the panic guard.
  2. `src/worker.rs`, `src/server/{workspace_diagnostics,published,shacl,reasoning,hovers}.rs`, `src/extensions/{run_query,graph}.rs`: add generic `worker::Latest<Job, Outcome>` (single-slot queue, generation, cancel `AtomicBool`, `Spawn`, `spawn_guarded`, `Feed`) replacing 3 hand-rolled worker loops; export `panic_text` & `cancelled_response`; correlate `$/cancelRequest` in message arrival order (deleting batch-wide cancel set); stage `run_query` Markdown privately and publish atomically only on main-loop acceptance, roll back on spawn failure, and drain pending runs on `shutdown`; move `workspace_diagnostics` `impl Server` half and `published` state into proper state groups; replace synchronous 200 ms hover `recv_timeout` (`reasoning/state.rs:348`) with fast `try_recv` + async `hover-wait` (**P8**); skip SHACL/reasoning on SPARQL edits and unchanged open/close (**P6**); share `Mirror::sync` with `extensions::graph` (`#71`).
  3. `src/server/layers.rs`, `src/settings.rs`, `editors/vscode/src/client.ts`: model each layer as `Absent | Cleared | Present` with monotonic request IDs (push supersedes pull, `null` clears); use one `apply_limit_option` (`Option<u64>`, `0 = unlimited` for `shacl.maxTriples` & `reasoning.maxTriples`); **delete** the JS settings parser in `editors/vscode/src/client.ts` and pass `turtle-lsp.json` into WASM as `Layer::File`; set session-wide `package.json` settings to `scope: "window"`.
  4. `src/server/registrations.rs` & `src/ide/`: capture negotiated `ClientCaps` (`DocumentSymbol` hierarchy, `codeActionLiteralSupport`, `dataSupport`, `MarkupKind`, watcher registration success keeping SPARQL rescans active until confirmed; VS Code web `Run query` enabled when Query Results object panel is enabled).
  5. `src/knowledge/update.rs` & `src/server/refresh.rs`: split `Knowledge` changes into typed channels (`lint_gen` adding SHACL paths, SKOS links, prefix majority shifts; `display_gen` for labels & `used_as_predicate`; `lens_gen` for SPARQL uses), arm debounce only on generation transitions (fixing starvation `b2-T6-14`), and tag cached SHACL/reasoning/pull diagnostics with `(doc_version / disk_rev)`, remapping/dropping stale ranges on edit.
- **Deletes:** Unchecked `Message::read` fatal exit, 3 duplicate worker loops, 3 cancel-response builders, batch-wide cancel set, JS `settingsFile`/`layered` re-implementation, 200 ms main-loop hover `recv_timeout`, `extensions/graph.rs::rebuild`, and single `described_generation` gate.
- **IDs closed — 27 distinct (+3 dups = 30 rows): 1C / 2H / 19M / 5L** | *Perf:* `P6` (SPARQL SHACL/reasoning gate), `P8` (200 ms hover stall), `#71` (`Mirror::sync`) | *Other:* `O2`, `O7`, `O12` (panic guards)
  - **C:** `B1/S3/X-1` *(+dup `B1/S8/X1`)*
  - **H:** `A1/A1/A1-14`, `B2/T8/b2-T8-1`
  - **M:** `B2/T6/b2-T6-11`, `B2/T6/b2-T6-16`, `A1/A1/A1-17`, `B2/T6/b2-T6-9`, `B2/T6/b2-T6-10`, `A1/S10/S10-3` *(+dup `A1/A5/A5-3`)*, `B2/T8/b2-T8-6`, `B2/T8/b2-T8-9`, `B2/T8/b2-T8-11`, `B2/T6/b2-T6-1`, `B2/T6/b2-T6-3`, `B2/T6/b2-T6-4`, `B2/T6/b2-T6-5`, `A1/A5/A5-4`, `A1/A5/A5-11`, `B2/T5/b2-T5-1`, `B2/T5/b2-T5-3`, `B2/T6/b2-T6-2`, `B2/T6/b2-T6-14`
  - **L:** `B1/S10/S10b-7`, `B1/S9/B1-S9-2`, `B2/T6/b2-T6-6`, `B1/S10/S10b-5` *(+dup `B1/S7/B1-S7-10`)*, `B2/T4/b2-T4-K1`
- **Property test / oracle:** (1) Adversarial JSON-RPC fuzz matrix (lone surrogates, pre-`initialized` notifications, reused ID + cancel, spawn error, stripped capabilities, reversed config push/pull/`null`); (2) deterministic `Spawn::Inline` state-machine test for `worker::Latest`; (3) cross-file refresh & bounds oracle under continuous unrelated requests + hover-during-proof-search `< 20 ms` `documentSymbol` check.
- **Size / Risk / Prerequisites:** **Size L, Risk Medium** (split into 3 PRs: `PR 4` wire, `PR 9` `worker::Latest`/layers/`ClientCaps`, `PR 10` typed channels/hover/mirror). Rebase `PR 9–10` on open **PR `#219`** (`extensions::Runs`, graph cancel) and **`turbowl#22`**.

---

### F4 — Browser Persistence State Machine, Shared `WorkerHost`, Client Lifecycle & Graph UI
- **Principles:** `principle-model-the-domain`, `principle-foundational-thinking`
- **Defect removed:** Browser persistence silently clobbers dirty buffers and loses failed IndexedDB saves, while VS Code, JetBrains, Neovim, and Browser UIs rely on scattered booleans/counters and unguarded graph traversals that let stale async replies overwrite or crash live views.
- **Design & module placement:**
  1. `web/app/{editor,workspace-store,files,search}.js`: track `{diskText, backupText, liveText, dirty}` per file so folder reopen performs a 3-way conflict check instead of overwriting dirty buffers; flush IndexedDB on `Save All`, surface write errors, and guard `beforeunload` on browser-backed dirty state; match `rootOf` by longest path prefix; separate `depthSkipped` from `budgetExhausted` in `walkHandle` and check budget before every `readEntries` batch in `walkDropped`; decouple `Replace All` from the 2,000/10,000 UI preview cap; emit valid NT/NQ headers and `@base` in `fetchImport`; group paths by parent directory once per tree render.
  2. `web/app/lsp-host.js` (shared by `web/app/lsp-worker.js` and `editors/vscode/src/web/handler.ts`): extract one `WorkerHost` with unified trap recovery (routing `Fix All` through it), one persistent startup promise across retries, and closed-URI diagnostic eviction; refresh visible browser outline on edit/focus; prune removed Toolbox rows before selection.
  3. `editors/vscode/src/`, `editors/jetbrains/.../QueryResults.java`, `plugin/turtle_lsp.lua`, `lsp/turtle_lsp.lua`: attach `(ownerId, runGen)` tokens across Query Results (disposal, Copy/Export, browser tickets, JetBrains EDT serialization + background Gson/export offload — **P8**), VS Code Graph webview `(pageId, reqId)` + full snapshot replacement + post-sync refresh, activation open-listener registration before await, generation-bound `workspaceFileSync` (reconciling deletions + watcher cap warnings), dynamic desktop/web workspace-root & URI-scheme restart, and Neovim `reuse_client` rootless isolation, `BufFilePost` Save As root switch, XML re-enable scan, and async callback guard.
  4. `web/app/graph/{model,tree,rings}.js` & `src/extensions/graph.rs`: deduplicate self-loops, track branch-local ancestor `Set` to render 2-class cycles safely, materialize target pages in `reveal`, sweep `diagnosticMarks` in O(N log D) (**P3**), derive stable blank/literal node IDs in `extensions::graph::Key::id`, and extract one VS Code webview HTML shell (`editors/vscode/src/webview.ts`).
- **Deletes:** Duplicate worker loops in `handler.ts`/`lsp-worker.js`, preview-coupled `Replace All`, startup-frozen scheme lists, O(nodes × diags) graph loop, duplicate webview HTML shells, and EDT Gson serialization.
- **IDs closed — 34 distinct (+0 dups = 34 rows): 2C / 9H / 21M / 2L** | *Perf:* `P3` (`b2-T10-22`), `P6` (`b2-T10-20`, `b2-T10-21`), `P8` (JetBrains EDT) | *Other:* `O13`, `O14`, `O15`, `O17`
  - **C:** `B2/T10/b2-T10-7`, `B2/T10/b2-T10-8`
  - **H:** `B2/T10/b2-T10-3`, `B2/T10/b2-T10-4`, `B2/T10/b2-T10-9`, `B2/T10/b2-T10-10`, `B2/T10/b2-T10-11`, `B2/T10/b2-T10-12`, `B2/T10/b2-T10-13`, `B2/T8/b2-T8-8`, `B2/T9/b2-T9-17`
  - **M:** `B2/T10/b2-T10-2`, `B2/T10/b2-T10-5`, `B2/T10/b2-T10-16`, `B2/T10/b2-T10-17`, `B2/T10/b2-T10-18`, `B2/T10/b2-T10-19`, `B2/T10/b2-T10-20`, `B2/T10/b2-T10-22` **perf**, `B2/T8/b2-T8-3`, `B2/T8/b2-T8-4`, `B2/T8/b2-T8-5`, `B2/T8/b2-T8-7`, `B2/T8/b2-T8-12`, `B2/T8/b2-T8-13`, `B2/T8/b2-T8-14`, `B2/T8/b2-T8-15`, `B2/T8/b2-T8-16`, `B2/T9/b2-T9-1`, `B2/T9/b2-T9-7`, `B2/T9/b2-T9-8`, `B2/T9/b2-T9-15`
  - **L:** `B2/T10/b2-T10-21`, `A1/S10/S10-4`
- **Property test / oracle:** Browser Playwright/Node fault-injection suite (reopen dirty folder, fail IndexedDB write, WASM trap in startup/`Fix All`, 2,500-match Replace All, 2-class cycle expansion, O(N log D) `diagnosticMarks` counter); VS Code/Neovim/JetBrains async lifecycle & root-switch tests.
- **Size / Risk / Prerequisites:** **Size L, Risk Medium** (split into 3 PRs by toolchain: `PR 2` browser persistence, `PR 11` `WorkerHost`/browser/graph, `PR 12` VS Code/Neovim/JetBrains). Decide Neovim rootless policy (`b2-T9-1`) and nested linked-root policy (`b2-T10-11`).

---

### F5 — Parser-Driven Completion Cursor & Unified XML/JSON-LD Member Infrastructure
- **Principles:** `principle-model-the-domain`, `principle-subtract-before-you-add`, `principle-encode-lessons-in-structure`
- **Defect removed:** Completion in every syntax acts as a second hand-written grammar (5 separate XML tag scanners, 3 JSON brace scans, ad-hoc Turtle/SPARQL/OFN token walks), causing deleted values, illegal syntax offers, raw-escape mismatches, and broken edits on accept.
- **Design & module placement:**
  1. **Parsed JSON-LD member & context view (`src/jsonld/json.rs`, `src/jsonld/context_edit.rs`, `src/features/completion/jsonld.rs`, `src/features/curation.rs`):** Expose `json::path_to(doc, offset)` carrying recovered key/separator/value spans, decoded sibling keys, scalar value role, opaque `@json` ranges, and the *last* effective decoded `@context` after resets. Stop bare-key scans at `:` (`T2-01`), exclude existing sibling keys and `@value`-object predicates, handle missing commas and JSON escapes, localize shadowed child `@context` edits, carry expanded `@value` span so label trim never hits `@index` (`b2-T3-4`), and deduplicate missing-prefix fixes by `(site, binding)` (`b2-T3-8`).
  2. **Single XML scanner & cursor (`src/rdfxml/xml.rs`, `src/rdfxml/xml/cursor.rs`, `src/rdfxml/expected.rs`, `src/owx/expected.rs`, `src/features/completion/{rdfxml,owx}.rs`):** Add `Scanner::next_until(offset)`, one `TagAttrs` iterator (enforcing `offset > ws_start` for `attr_name_at`), decoded run boundaries (withholding whole-value replacement when CDATA/comment/PI splits `<IRI>`), effective base resolution (`#Pu` relative IRI matching), child/object/triple cardinality checks (`A2-07`, `A2-09`, `T2-16`), reserved-name & `rdf:li` parity with `rdfxml::grammar`, `<Prefix>` anchor outside entity expansions and trailing comments, and one shared `end_tag_item` + ranking pass. *(Reuses `rdfxml::xml::Scanner` in `imports::catalog` in `F11`.)*
  3. **OFN phase machine (`src/ofn/expected.rs`, `src/features/completion/ofn.rs`):** Share `ofn::grammar` ontology phases (`Prefix`/`Ontology`/`Import`/`Annotation`/axioms/closed), suppress keywords/pnames after bare `<`, and inspect next non-comment token before inserting `(`.
  4. **Turtle/TriG/SPARQL lexer-checkpoint slots (`src/features/completion.rs`, `src/sparql/features/completion.rs`):** Apply lexical exclusion gate first (suppress inside comments, open strings, directives); derive slots for TriG graph interiors, SPARQL-style directives, collections, `<< … >>` reifiers, `Slot::Datatype`, property paths, and adjacent `>` IRI + variable boundaries from lexer checkpoints (building on PR `#220`); cover full literal + suffix on SHACL enum replace; inspect next non-comment token before SPARQL multiword keywords.
  5. **Shared cursor-only self-use filter:** Drop terms whose sole description is the reference at the cursor once across all syntaxes (`S6-4`, `S4b-4`/`S4-7`).
- **Deletes:** 4 hand-written XML tag/attribute/escape copies (`expected.rs`, `cursor.rs`, `owx/expected.rs`), 3 JSON token-brace scans (`completion/jsonld.rs`, `context_edit.rs`, `navigation/jsonld.rs`), `curation::string_token` top-level search, and duplicated reserved-name / slot heuristics.
- **IDs closed — 44 distinct (+9 dups = 53 rows): 1C / 4H / 26M / 13L** | *Other:* `O5`, `O9` (JSON-LD `path_to`)
  - **C:** `B2/T2/T2-01`
  - **H:** `A1/A2/A2-07`, `A1/A2/A2-12`, `B2/T2/T2-10`, `B2/T2/T2-19`
  - **M:** `A1/S3/S3-09`, `A1/A2/A2-11`, `B2/T2/T2-07`, `B2/T2/T2-11`, `B2/T3/b2-T3-4`, `B2/T3/b2-T3-8`, `A1/A2/A2-09`, `A1/S6/S6-1` *(+dup `A1/A2/A2-08`)*, `A1/A3/A3-1` *(+dups `A1/S6/S6-3`, `B1/S6/S6-K2`, `B2/T2/T2-05`)*, `A1/A3/A3-11`, `A1/S4/S4-6`, `A1/S6/S6-2`, `B1/S4/S4b-3`, `B2/T2/T2-04`, `B2/T2/T2-16`, `A1/A3/A3-12` *(+dup `A1/S5/S5-4`)*, `A1/A3/A3-3` *(+dup `A1/S5/S5-2`)*, `B2/T2/T2-17`, `A1/A4/A4-08` *(+dups `A1/S8/S8-4`, `B2/T2/T2-02`)*, `B2/T2/T2-12`, `B2/T2/T2-06`, `B1/S8/B4`, `A1/S8/S8-1`, `B2/T2/T2-03`, `A1/A1/A1-06`, `B1/S2/S2b-4`
  - **L:** `A1/S3/S3-14`, `A1/S3/S3-15`, `B1/S3/S3-N4`, `B1/S6/S6-N4`, `B1/S6/S6-K1`, `B1/S4/S4b-5`, `A1/S6/S6-4`, `B1/S4/S4b-4` *(+dup `A1/S4/S4-7`)*, `B1/S5/S5b-2`, `A1/S8/S8-5`, `B1/S8/B5`, `B2/T2/T2-18`, `B1/S2/S2b-5`
- **Property test / oracle:** Cross-syntax bidirectional completion chaos oracle (extending `tests/chaos.rs`, removing the incomplete-attribute exemption at `:795-891`): at every byte offset of valid & partially typed documents across all 9 syntaxes, accepting any offered item + `additionalTextEdits` preserves sibling values byte-for-byte, adds zero new syntax errors, and parses to the offered IRI/keyword.
- **Size / Risk / Prerequisites:** **Size L, Risk Medium–High** (split into 3 PRs: `PR 5` JSON-LD `path_to` + `T2-01`, `PR 13` XML/OFN completion, `PR 14` Turtle/TriG/SPARQL completion). Rebase `PR 5` on **PR `#216`**, `PR 13` on **PR `#221`**, `PR 14` on **PR `#220`**.

---

### F6 — Graph-Verified Edit Pipeline, Neutral Rename Helpers & Filtered Batch Fix Transaction
- **Principles:** `principle-encode-lessons-in-structure`, `principle-subtract-before-you-add`, `principle-test-behavior-not-implementation`
- **Defect removed:** Batch fixes, quick fixes, and Turtle/JSON-LD/SPARQL renames emit ad-hoc text edits without semantic use completeness, live-finding verification, or post-edit graph equivalence checks, while broken-file guards and edit-clash checks run in O(n²).
- **Design & module placement:**
  1. **Filtered, ordered `EditTransaction` (`src/features/edits.rs` + `src/batch.rs` + `src/features/navigation/jsonld.rs`):** Per-document sorted range map (`BTreeMap<usize, usize>` / `FxHashMap<Range, String>`) that rejects conflicting edits, allows deterministic co-located insertions in 1 round (eliminating the 20-round silent cap `S10-2`), applies all edits in a single forward allocation pass (`b2-T3-12`), tracks diagnostic fingerprints to abort non-convergent rules (`S10b-1`), filters fixes by CLI `--select`/`--ignore`/`--min-severity` before planning (`S10b-2`), classifies `jsonld-undefined-prefix` as `--unsafe-fixes` (`S10b-8`), and uses one per-query `SparqlFixer` (`b2-T3-10`) + per-request `imports::fetch_actions` span map (`b2-T7-14`).
  2. **Live-verified quick fixes (`src/features/{quickfix,refactor}.rs`, `src/sparql/features/actions.rs`):** Re-verify every diagnostic-backed fix (label whitespace, spelling, vocabulary term, `Extract prefix`) against live findings, active namespace/context expansion, and sibling decoded keys (`b2-T3-1`, `b2-T3-2`, `b2-T3-3`, `A4-13`, `A1-13`, `b2-T3-7`); check `Syntax::of_content` before removing the last prefix of `.owl`/`.rdf` (`b2-T3-6`).
  3. **Neutral linear broken-file guards & unified `RenamePlan` (`src/syntax/text_edit.rs`, `src/rdfxml/rename.rs`, `src/features/navigation/{mod,owl,jsonld}.rs`, `src/sparql/features/rename.rs`, `src/ide/navigation.rs`):** Move generic `Refusal`/`alone`/`apply`/single-pass `line` (fixing `A2-18`) and split-memoized `quoted_prefix_and_alone` (fixing 22 s stall `S4-1`) into `syntax::text_edit` (preserving `rdfxml -> syntax` boundary); replace raw-text `spells()`/`attlist_default`/`unescaped()` with linear `ofn::lexer` / `rdfxml::xml::Scanner` passes; resolve `owx` `base_at` in one forward pass (`S6-5` + `#155` item 1) and pass the resolved target/uses from `ide::navigation` into `rename` (eliminating 3 redundant RDF/XML parses — **P6**); collect *every* semantic use (error-recovered Turtle tokens, implied `a`/datatypes, embedded SHACL-SPARQL via `StringMap`, SPARQL `SELECT *` excluding private `MINUS` vars, shared-prefix collision checks across zero-use consumers); preserve relative IRIs & original prefixes; align `oxiri` dot-segment normalization (`A1-12`); unify `prepareRename`/references/highlights target resolution; **re-parse every edited document and require zero new errors and exact graph isomorphism `G[old ↦ new]`**.
  4. **JSON-LD `SourceIndex` & context-verified rename (`src/jsonld/{source,expand,rename}.rs`):** Record `DefId`, defining doc/loader/base, decoded key, binding deps, datatype coercions, all `@none` map kinds, `@index` predicate at definition (leaving map key literal — `A2-06`/`S3-K1`), unused definitions, and identical protected scoped-context copies; deduplicate `(span, iri, role)` (`S3-N3`); verify renamed forms in the *definition's* context (rejecting `_`, key/prefix capture, type-scoped reorder) and re-expand the affected closure to prove graph & unrelated-binding equivalence.
- **Deletes:** Pairwise `taken.iter().any` + `replace_range` loops, `Changes::push` linear scan, raw-text `spells()`/`attlist_default`/`unescaped()`, per-refusal `line()` scans, `NoNetwork` context re-expansion, stale byte-only fix matches, and 3 redundant RDF/XML rename parses.
- **IDs closed — 55 distinct (+6 dups = 61 rows): 0C / 14H / 35M / 6L** | *Perf:* `P1` (`A2-15`/`S3-08`), `P3` (`S4-1`, `b2-T3-10`, `b2-T7-14`), `P4` (`A2-18`, `S10-2`, `S10b-1`, `b2-T3-12`), `P6` (RDF/XML & `owx::base_at`) | *Other:* `O11` (rename seam), `O12` (`S10b-8`)
  - **H:** `B1/S10/S10b-1` **perf**, `B1/S10/S10b-2`, `A1/A2/A2-15` **perf** *(+dup `A1/S3/S3-08`)*, `A1/A4/A4-13`, `B2/T3/b2-T3-1`, `A1/A4/A4-06`, `A1/S4/S4-1` **perf**, `A1/A2/A2-18` **perf**, `A1/S3/S3-01`, `A1/A2/A2-02` *(+dup `A1/S3/S3-05`)*, `A1/A2/A2-03` *(+dup `A1/S3/S3-04`)*, `B2/T1/b2-T1-1`, `B2/T1/b2-T1-8`, `B2/T1/b2-T1-14`
  - **M:** `A1/S10/S10-2` **perf**, `B1/S10/S10b-8`, `B2/T3/b2-T3-12` **perf**, `B2/T3/b2-T3-2`, `B2/T3/b2-T3-3`, `B2/T3/b2-T3-6`, `B2/T3/b2-T3-7`, `A1/A1/A1-13`, `B2/T3/b2-T3-10` **perf**, `B2/T7/b2-T7-14` **perf**, `A1/S8/S8-2`, `A1/A4/A4-07`, `B1/S8/B1`, `A1/S6/S6-5`, `B1/S8/B2`, `B1/S8/B3`, `A1/A1/A1-04`, `A1/A1/A1-05`, `A1/A1/A1-12`, `B2/T1/b2-T1-5`, `A1/A2/A2-13`, `A1/A3/A3-2`, `A1/A3/A3-14`, `B1/S5/S5b-3`, `B2/T1/b2-T1-10`, `A1/S3/S3-03`, `A1/S3/S3-06` *(+dups `A1/A2/A2-05`, `B1/S3/S3-K3`)*, `A1/A2/A2-01`, `A1/A2/A2-04`, `A1/A2/A2-06` *(+dup `B1/S3/S3-K1`)*, `B1/S3/S3-N1`, `B2/T1/b2-T1-2`, `B2/T1/b2-T1-3`, `B2/T1/b2-T1-9`, `B2/T1/b2-T1-13`
  - **L:** `B1/S8/B7`, `B1/S8/B8`, `B2/T1/b2-T1-6`, `B1/S3/S3-N2`, `B1/S3/S3-N3`, `B2/T1/b2-T1-4`
- **Property test / oracle:** (1) Whole-workspace rename round-trip oracle across all 9 syntaxes (`rename(A→B)` yields exact `G[A↦B]`, `rename(B→A)` is identity, submitting `prepareRename` placeholder unchanged is a no-op, refused rename emits zero edits); (2) `check --fix` idempotence & filter oracle (pass 2 makes 0 edits, respects `--ignore`/`--select`/`--min-severity`, >20 same-offset inserts complete in 1 round); (3) `timing_` linear scaling on `S4-1`, `A2-18`, `A2-15`, `b2-T3-10`, `b2-T3-12`, `b2-T7-14`.
- **Size / Risk / Prerequisites:** **Size L, Risk High** (split into 3 PRs: `PR 16` `EditTransaction` + quick fixes, `PR 17` neutral guards + cross-syntax rename, `PR 18` JSON-LD `SourceIndex` + rename). Depends on `F2` (layer/reparse barrier), `F5` (`json::path_to`), `F7` (`Sweep`/`Shortener`), and open PRs `#216`, `#227`.

### F7 — Bidirectional Prefix Scope Engine, Contiguous Directive Runs & Indexed `Shortener`
- **Principles:** `principle-model-the-domain`, `principle-foundational-thinking`, `principle-laziness-protocol`
- **Defect removed:** Prefix shortening scans every prefix per IRI, SPARQL/Turtle/OWL loops rebuild or linearly search prefix scopes per occurrence (causing up to 7.7 s stalls), directive runs are rediscovered ad-hoc, and vocabulary fallbacks collide with shadowed local prefixes.
- **Design & module placement:**
  1. `src/syntax/names.rs`: index `Shortener` with an `FxHashMap<&'a str, (&'a str, &'a str)>` keyed by namespace ending at the last `#`, `/`, or `:` (winning by `shorten_order`) plus a tiny sorted fallback `Vec` only for non-delimiter prefixes (e.g. OBO `P0001_`) or strict prefix-of-namespace entries — O(1) shortening with identical `shorten_order` tie-breaking.
  2. `src/features/prefixes.rs`: export `QuerySweep` (generalizing `Sweep` to SPARQL prologues for `sparql::features::{diagnostics, actions, rename}` and `features::{navigation, refactor}`), one contiguous directive-run iterator (splitting at intervening statements and skipping comments inside `@base`/`VERSION` — powering `symbols.rs` folds/symbols, `refactor.rs::leading_block`, and `diagnostics::undeclared_prefixes`), binary-search `declaration_keyword` cached on `Fixer` (`S1-5`), `flagged_declarations` (deleting `quickfix.rs`'s copy), `prefix_occurrences` (shared by `references`/`highlights`), and `Scope::short` refusing vocabulary-prefix fallback when the active scope binds that prefix to another namespace (`A1-07`, replacing 5 copies across `query/render.rs`, `hover.rs`, `curation.rs`, `skos_structure.rs`, `hierarchy.rs`).
  3. `src/ofn/mod.rs` & `src/knowledge/read.rs`: add one `ofn::PrefixTable` (including project `prefixes.ttl` as importable completions in `.ofn` — `S5b-5`) replacing 5 duplicate first-declaration prefix maps; add sorted-IRI prefix-range lookup (handling OBO `_` prefixes `A3-10` and local names containing `:` `A3-13`); mirror `Shortener` with a `Map` in `editors/vscode/src/query-results-view.js` (**P2**).
- **Deletes:** Per-ref `Scope::in_query` rebuilds, linear `Shortener::split`, 5 duplicate `ofn` prefix maps, `quickfix.rs::Fixer::flagged`, 4 copies of IRI shortening, per-prefix `decls.iter().find` in `leading_block`, and per-cell `Object.entries(prefixes)` loops in JS.
- **IDs closed — 13 distinct (+1 dup = 14 rows): 0C / 0H / 9M / 4L** | *Perf:* `P2` (all 5 rows + 8 perf notes), `P1` (`S1-5`, `b2-T3-11`) | *Other:* `O6`
  - **M:** `A1/S2/S2-1` **perf**, `A1/A1/A1-11` **perf**, `A1/A3/A3-10` **perf**, `A1/A3/A3-13`, `B2/T1/b2-T1-7` **perf**, `B2/T2/T2-14` **perf**, `A1/S1/S1-5` **perf**, `B2/T3/b2-T3-11` **perf**, `A1/A1/A1-07`
  - **L:** `B2/T3/b2-T3-9`, `A1/S8/S8-6` *(+dup `A1/A4/A4-15`)*, `A1/S8/S8-10`, `B1/S5/S5b-5`
- **Property test / oracle:** (1) Randomized `Shortener::split == linear_shorten` equivalence across overlapping namespaces, OBO `_`, and colon locals; (2) `timing_` linearity tests on `S2-1`, `A1-11`, `A3-10`, `b2-T1-7`, `T2-14`, `S1-5`, `b2-T3-11` (`t(2N)/t(N) < 2.6`) + JS `Proxy` read counter on `tableOf`; (3) shadowed-prefix round-trip test proving distinct IRIs never render identically.
- **Size / Risk / Prerequisites:** **Size M, Risk Low–Medium** (`PR 15`). Rebase on **PR `#227`** (`organise` / `refactor.rs`). Confirm `B1/S5/S5b-5` (Section 6).

---

### F8 — Canonical `TermKind`, Typed `Knowledge` Index, Role Separation & Ordered-Set Dedup
- **Principles:** `principle-foundational-thinking`, `principle-model-the-domain`, `principle-subtract-before-you-add`
- **Defect removed:** Four features guess classes/properties via string-suffix heuristics (`ends_with("Class")`), hot loops deduplicate with O(n²) `Vec::contains`, outline repeats full type lists per statement (11 MB JSON from 24 KB input), and coarse `Role` flags discard quoted/datatype/graph/blank-node semantics.
- **Design & module placement:**
  1. `src/knowledge/read.rs` & `data/vocab-sources.tsv` / `src/vocab.rs`: expose one canonical `Knowledge::term_kind(iri)` built on PR `#216`'s `in_class_hierarchy`, exact RDF/RDFS/OWL/SHACL meta-classes, explicit `ObjectProperty`/`DatatypeProperty` overriding ambiguous `owl:FunctionalProperty` (`A3-4`), and a new `Datatype` (`D`) kind in `vocab.tsv` via `tools/check-vocab.sh` (`S7-15`). Route `extensions/graph.rs`, `features/{symbols,completion,hierarchy}.rs`, and `shacl_lint.rs` through it, deleting all 4 `ends_with` heuristics.
  2. **Ordered-set membership (`P1`) & O(1) presence:** Pair ordered `Vec`s with `FxHashSet`/`FxHashMap` in `Knowledge::collect`, `Knowledge::related_by_doc`, `completion/ranking.rs::superclasses` (enforcing `MAX_CLASSES` on direct types too), `query/render.rs::turtle`, `extensions/query.rs::request`, `curation.rs::Checks::multiple`, `batch.rs::Input::index_of`, and `server/workspace_diagnostics.rs`; keep `Knowledge` `DocId` lists sorted on mutation and add O(1) `has_instances` / `has_subs` (deleting full `Vec` allocations just to test `.is_empty()`).
  3. **Grammatical `Role` vs assertion status & final-span display (`src/syntax/parser.rs`, `src/analysis.rs`, `src/features/{symbols,inlay,semantic,curation,skos_structure}.rs`, `src/sparql/features/diagnostics.rs`):** Exclude unresolved Turtle triples from `Analysis` label/type/superclass indexes (`A1-16`); retain inner predicate/datatype/class role inside `Role::Quoted` without asserting (`b2-T4-9`), honour `classify_iri`'s `c.ty` for JSON-LD `@type` value objects (`b1-S1-2`), exclude `TermRole::Graph` from `undescribed-term` (`S2b-6`), key SKOS concepts by `(IRI | doc-local blank)` (`A4-17`), and unify local vs workspace label/comment predicates in `curation::Checks::missing` (`S8-7`). In `symbols.rs` & `inlay.rs`: cache `(SymbolKind, bounded detail)` per subject (e.g. first 3 types + `", … (+N)"` — `A4-20`), update `GraphBlock.statements` after `jsonld::to_rdf::sort_statements` (`S3-02`), group N-Quads outline by parsed identity (`A4-16`), place JSON-LD inlay hints after closing quote (`S8-9`), and filter inlay hints by final `placed` position (`A4-14`).
- **Deletes:** All 4 `ends_with("Class")`/`"Property"` heuristics, 8 `Vec::contains` loops, `!instances().is_empty()` allocations, per-statement outline type formatting, and duplicated local-vs-workspace label lists.
- **IDs closed — 20 distinct (+0 dups = 20 rows): 0C / 2H / 9M / 9L** | *Perf:* `P1` (`A5-8`, `T2-15`, `b2-T4-5`, `A1-15`, `b2-T6-15`, `curation`, `Input::index_of`, `ws_diags`), `P3` (`A4-20`, `Knowledge::ordered`) | *Other:* `O8`
  - **H:** `A1/A3/A3-4`, `A1/A4/A4-20` **perf**
  - **M:** `A1/S10/S10-6`, `A1/A1/A1-16`, `A1/A5/A5-8` **perf**, `B2/T2/T2-15` **perf**, `B2/T4/b2-T4-5` **perf**, `A1/A1/A1-15` **perf**, `B2/T6/b2-T6-15` **perf**, `A1/S3/S3-02`, `A1/A4/A4-17`
  - **L:** `B1/S8/B6`, `A1/S7/S7-15`, `A1/S8/S8-9`, `A1/A4/A4-14`, `A1/A4/A4-16`, `A1/S8/S8-7`, `B1/S1/b1-S1-2`, `B1/S2/S2b-6`, `B2/T4/b2-T4-9`
- **Property test / oracle:** (1) Cross-feature `TermKind` parity test (`ex:BusinessClass`, `ex:RentalProperty`, `owl:FunctionalProperty` + `owl:DatatypeProperty`, real datatypes vs classes return identical kinds across outline, workspace symbols, completion, hierarchy, graph, and SHACL lint); (2) `timing_` linearity tests for `A5-8`, `T2-15`, `b2-T4-5`, `A1-15`, `b2-T6-15`, and bounded payload test for `A4-20`.
- **Size / Risk / Prerequisites:** **Size M, Risk Low–Medium** (`PR 19`). Rebase on **PR `#216`**. Confirm `A4-20` detail cap format (Section 6).

---

### F9 — Explicit-Failure, Sound & Reused SHACL Engine, Unified Model/Vocab & Honest Status
- **Principles:** `principle-model-the-domain`, `principle-foundational-thinking`, `principle-encode-lessons-in-structure`
- **Defect removed:** SHACL silently discards malformed parameters/lists/paths, recompiles base shapes per dataset, caches cycle-assumed verdicts globally, bills linear work against a fixed step cap, scans SPARQL `$PATH`/`SELECT` as raw text, loses XSD precision, and lets CLI/Toolbox report conformance or clean status when reasoning/SHACL skipped or failed.
- **Design & module placement:**
  1. `src/shacl/vocab.rs` & `src/shacl/model.rs`: intern *all* SHACL Core component, severity, node-kind, and path IRIs once (deleting re-interned copies in `validate.rs`, `shacl_validate.rs`, `completion/ranking.rs`); emit explicit `Failure` records (never silent `None`) for non-list `sh:in`/`sh:languageIn`/`sh:or`/`sh:xone`/`sh:ignoredProperties`, cyclic/malformed paths, non-`u64` counts (`-0`, `1.0`, overflow), wrong-kind parameters, unsupported XSD regex subtraction, and non-`sh:select` `sh:target`s; skip Core components in custom `sh:ConstraintComponent` discovery (`S7-2`), preserve all repeated custom parameter values (`A4-01`), require shape typing and follow `rdfs:subClassOf*` of `sh:NodeShape`/`sh:PropertyShape` for implicit class targets (`S7-3`, `A4-02`).
  2. `src/shacl/validate.rs`, `validate/meter.rs`, `src/features/shacl_validate.rs`: introduce `CompiledShapes` reused across overlay datasets whenever `!overlay.added.shapes` + precompute `shared_has_shapes` once (`S7-11`, `S7-12`); cache parent `qualified` sibling sets once (`A4-12`); track an `assumed` cycle counter so cycle-assumed verdicts never leak into global cache (`S7-1`) while keeping a per-root `unknown_memo` so cyclic graphs stay linear (`B1-S7-1`); bill `spend(1)` only for super-linear/nested checks and isolate step exhaustion per root shape (`B1-S7-5`); reuse `subclasses` cache in `Run::instances`; index `Placer::described` once (`FxHashMap<Iri, usize>`) and place literal focus nodes on their incoming data-file triple (`S7-13`).
  3. **By-subject shape facts (`src/knowledge/facts.rs`, `src/features/{shacl_lint,completion/ranking}.rs`):** Exclude `sh:deactivated` shapes (`T2-08`), resolve `sh:property` sequence paths via the by-subject index (`T2-09`, `T2-13`), and index subjects with `sh:path` once per candidate doc for `ShapeKind::Node` `path_elsewhere` (`S7-7`, `b2-T5-7`).
  4. **Tokenized `shacl::sparql`, exact `shacl::literal` & rendering (`src/shacl/{sparql,literal}.rs`, `src/rdf/dataset.rs`, `src/features/embedded.rs`):** Tokenize `?PATH`/`$PATH` and `SELECT` subqueries with `sparql::lexer` (ignoring strings/comments — `S7-4`, `S7-6`); scope SHACL blank-node substitutions strictly to SHACL queries (`A1-01`); check `?failure` `xsd:boolean` datatype (`A4-04`); support computed `?target`/`?value` terms absent from graph (`A4-10`, `B1-S7-7`); inherit `sh:message` constraint → validator → component → shape (`S7-5`, `B1-S7-6`); resolve `embedded.rs` prefixes via by-subject index once per source with Turtle scope as fallback before explicit SHACL prefixes (`A1-08`, `b2-T4-6`); use wide checked `i128` date/full-fraction/`24:00:00`/strict-duration math in `shacl::literal` (`S7-16`, `A4-18`, `A4-19`, `B1-S7-9`); render SHACL result literals via `syntax::strings` and IRIs via effective Turtle/JSON-LD prefixes (`S7-10`, `B1-S7-4`, `B1-S7-8`).
  5. **Honest completion status (`src/diagnose.rs`, `src/batch.rs`, `src/cli/output.rs`, `web/app/app.js`):** Build `DiagnosticInputs` in one constructor (filtering context `shacl-skipped` through `settings` — `b2-T5-2`); run `reasoning::run_inline` in `batch` when enabled and register `turbowl/*` + `reasoning-skipped` in `CODES` (`S10b-3`); give editor truncation summaries the max hidden severity (`b2-T5-6`); show "Incomplete" (never "Conforms") in Toolbox SHACL tab on `shacl-invalid-path`/`failure`/`skipped`/`timeout` (`b2-T10-1`).
- **Deletes:** Re-interned SHACL IRIs across 4 files, raw `$PATH`/`SELECT` text scanners, silent `None` drops in `Compiler`, per-dataset base `Shapes` recompilation, cubic `qualified` rebuild, Rust `{:?}` literal formatting, and `batch.rs` context-file `diagnose` bypass.
- **IDs closed — 43 distinct (+2 dups = 45 rows): 0C / 1H / 28M / 14L** | *Perf:* `P5` (all 5), `P1` (`A4-12`), `P3` (`T2-13`, `b2-T4-6`, `b2-T5-7`, `Placer`) | *Other:* `O10`, `O12` (`S10b-3`, `CODES`)
  - **H:** `B2/T10/b2-T10-1`
  - **M:** `A1/S7/S7-2` **perf**, `A1/S7/S7-3`, `A1/A4/A4-01`, `A1/A4/A4-02`, `A1/A4/A4-03`, `A1/A4/A4-11` *(+dup `A1/S7/S7-9`)*, `B1/S7/B1-S7-2`, `A1/S7/S7-8`, `A1/S7/S7-1`, `A1/A4/A4-12` **perf**, `B1/S7/B1-S7-1` **perf**, `B1/S7/B1-S7-5` **perf**, `B2/T2/T2-08`, `B2/T2/T2-09`, `B2/T2/T2-13` **perf**, `B2/T5/b2-T5-7` **perf**, `A1/S7/S7-4` *(+dup `A1/A4/A4-09`)*, `A1/S7/S7-13`, `A1/A1/A1-01`, `A1/A1/A1-08`, `A1/A4/A4-04`, `A1/A4/A4-10`, `B2/T4/b2-T4-6` **perf**, `A1/A4/A4-18`, `A1/A4/A4-19`, `B1/S10/S10b-3`, `B2/T5/b2-T5-2`, `B2/T5/b2-T5-6`
  - **L:** `B1/S7/B1-S7-3`, `A1/S7/S7-14`, `A1/S7/S7-11` **perf**, `A1/S7/S7-12` **perf**, `A1/S7/S7-7`, `A1/S7/S7-5`, `A1/S7/S7-6`, `B1/S7/B1-S7-6`, `B1/S7/B1-S7-7`, `A1/S7/S7-16`, `B1/S7/B1-S7-9`, `A1/S7/S7-10`, `B1/S7/B1-S7-4`, `B1/S7/B1-S7-8`
- **Property test / oracle:** W3C SHACL Core + SPARQL + XSD boundary suite; shape/triple permutation order-independence test; overlay-vs-full-graph equivalence; lint-vs-validator agreement; `tests/diagnostics_agree.rs` with reasoning & subset context files; `timing_` linear tests for `S7-11`, `S7-12`, `A4-12`, `B1-S7-1`, `B1-S7-5`, `T2-13`, `b2-T4-6`, `b2-T5-7`.
- **Size / Risk / Prerequisites:** **Size L, Risk Medium** (split into 2 PRs: `PR 20` model/validator/CompiledShapes/status, `PR 21` SHACL-SPARQL/embedded/XSD/rendering). Rebase on **PR `#216`** (`shacl_lint.rs`) and **`turbowl#22`**. Confirm CLI reasoning defaults (`S10b-3`, Section 6).

---

### F10 — Fault-Tolerant, Budgeted Frontends: JSON-LD, RDF/XML, OWL & SPARQL
- **Principles:** `principle-foundational-thinking`, `principle-fix-root-causes`, `principle-subtract-before-you-add`
- **Defect removed:** The four non-Turtle frontends abort whole contexts/ontologies on local errors, lack expanded-IRI memory and allocation budgets (causing 158 MB RSS from 160 KB input and missing the 10 ms x86 JSON-LD keystroke budget `#217`), conflate element depth with triple nesting, and duplicate SPARQL parser setup around vendored `spargebra` error/scope bugs.
- **Design & module placement:**
  1. **JSON-LD (`src/jsonld/{json,context,expand,to_rdf,lint}.rs`):** Isolate invalid/half-typed term definitions in `context::define` (`S3-11`); freeze base overlay once before validating scoped contexts (`S3-07`); charge expanded IRI bytes against a document budget before interning (`A2-14`); validate `@language` at origin (`A2-16`) and check conflicting `@index` per `(graph, node)` (`A2-17`); distinguish `NullTerm` vs `KeywordLike` and retain expanded IRI in `Dropped` (`S3-12`, `S3-13`); unify `classify_compact_iri` (6 copies → 1); **Issue `#217`**: after checking PR `#219`'s x86 `mimalloc` numbers, borrow unescaped JSON strings as `Cow<'a, str>` / flat arena in `json.rs` and intern directly in `expand.rs` (cutting ~60k–70k heap allocations per 30k-line parse; evaluate `@graph` splice only if x86 still > 10 ms).
  2. **RDF/XML (`src/rdfxml/{xml,grammar}.rs`):** Move `MAX_DEPTH` to `parseType="Triple"` nesting so deep `rdf:rest` lists parse (`S4b-1`); raise entity-expansion floor to a few MiB (`S4b-6`); stop fabricating bogus IRIs on unresolved/external entities (`S4-5`); preserve comments/PIs in `rdf:parseType="Literal"` (`S4b-2`); apply & clear inherited `its:dir` (`S4-2`); reject `rdf:Description` property attrs & bad `rdf:RDF` attrs (`S4-3`, `S4-4`); share inherited `xml:lang` as `Arc<str>` (`#136` item 4).
  3. **OWL Functional & OWL/XML (`src/ofn/{lexer,grammar,rdf}.rs`, `src/owx/reader.rs`):** Track missing `(` in `ofn::grammar::recover` (`S5-1`), consume stray pre-ontology items (`S5b-1`), advance bad header IRIs once & preserve IRI category (`S5-3`, `A3-9`), key `check_expansion` by `(prefix_iri, local)` (`A3-8`); taint OWL/XML literals on bad `xml:lang` only when language is consumed (`S6-N1`); in `ofn::rdf`, handle `rdf:langString` (`S6-N2`), map axioms in source order before declaration roles (`A3-5`), emit cap truncation notice past 10,000 errors (`A3-6`), cache resolved annotation IRIs by tree node (`A3-7`), and replace bilinear `Mapper::roles` `FxHashMap::clear` with `Vec<(u32, Role)>` (**P7**).
  4. **SPARQL & vendored `spargebra` (`vendor/spargebra/src/parser.rs`, `src/sparql/{spargebra_input,diagnostics,validate,format}.rs`, `src/query/mod.rs`):** Patch `keyword_text` to fail at its start (closing `S2-3` & `S2-9`, deleting `locate`'s length subtraction), preserve `GroupClause` `AS` alias (`S2-5`), isolate `used_bnodes` per query and across `FILTER EXISTS` (`S2b-1`, `S2b-2`) — updating `vendor/spargebra/PATCH.md` and running `tools/check-vendor.sh`; consolidate 3 parser setups into one `sparql::prepare_spargebra` (`S2-8`, `A1-03`, `S2-6`) and reuse `Document` in `query` and `sparql::format` (**P6**).
- **Deletes:** Whole-context abort on single bad term, 6 `classify_compact_iri` copies, ~60k per-parse JSON string allocs, global XML element-depth cap on lists, unkeyed `check_expansion` cache, bilinear `Mapper::roles` map, `locate` keyword-length hack, and 2 duplicate SPARQL parser setups.
- **IDs closed — 31 distinct (+5 dups = 36 rows): 0C / 2H / 20M / 9L** | *Perf:* `P7` (all 3 rows + **Issue `#217`** + `Mapper::roles`), `P6` (SPARQL query/format re-parse) | *Other:* `O9`
  - **H:** `A1/A2/A2-14` **perf**, `A1/A2/A2-16`
  - **M:** `A1/S3/S3-07` **perf**, `A1/A2/A2-17`, `A1/S4/S4-2`, `A1/S4/S4-3`, `A1/S4/S4-4` *(+dup `A1/A2/A2-10`)*, `A1/S4/S4-5`, `B1/S4/S4b-1`, `B1/S4/S4b-2`, `A1/S5/S5-1`, `B1/S5/S5b-1`, `A1/A3/A3-9`, `A1/A3/A3-8` *(+dup `A1/S5/S5-6`)*, `B1/S6/S6-N1`, `B1/S6/S6-N2` *(+dup `B1/S5/S5b-4`)*, `A1/A3/A3-5`, `A1/A3/A3-7` **perf**, `A1/S2/S2-3` *(+dup `A1/S2/S2-9`)*, `A1/S2/S2-5`, `B1/S2/S2b-2`, `A1/A1/A1-03`
  - **L:** `A1/S3/S3-11` *(+dup `B1/S3/S3-K2`)*, `A1/S3/S3-12`, `A1/S3/S3-13`, `B1/S4/S4b-6`, `A1/S5/S5-3`, `A1/A3/A3-6`, `B1/S2/S2b-1`, `A1/S2/S2-6`, `A1/S2/S2-8`
- **Property test / oracle:** W3C JSON-LD 1.1, RDF/XML 1.2, OWL 2, and SPARQL 1.1+1.2 suites; `tools/check-vendor.sh`; `tests/jsonld_budget.rs` & `bench/perf.mjs --only big-file-peak`; `timing_` linearity for `S3-07`, `A2-14`, `A3-7`, `Mapper::roles`; check/format/query parity oracle for SPARQL.
- **Size / Risk / Prerequisites:** **Size L, Risk Medium–High** (split into 3 independent PRs: `PR 22` JSON-LD + `#217`, `PR 23` RDF/XML & OWL, `PR 24` `spargebra` + SPARQL). Check PR `#219` x86 baseline before `#217` arena work; rebase `PR 24` on **PR `#220`**. Confirm `S4-2` departure from `oxrdfxml` (Section 6).

---

### F11 — Representation-Aware Import Fetch, Scanner-Backed Catalog & Indexed Import Worker
- **Principles:** `principle-boundary-discipline`, `principle-subtract-before-you-add`, `principle-model-the-domain`
- **Defect removed:** HTTP fetching, caching, XML catalog parsing, and import resolution bypass shared parsers/loaders and lose context (`Accept` cache separation, `final_url` base, `ContextLoader`, `prefixes.ttl`, `xml:base`/namespaces, queued retries/cancels, and transitive failure routes).
- **Design & module placement:**
  1. `src/fetch.rs`, `src/imports/load.rs`, `src/jsonld/loader.rs`: compare URL schemes case-insensitively (`b2-T7-8`); require 2xx before caching (`b2-T7-7`); parse all `Link` headers via RFC 8288 outside `<…>`/`"…"` (`b2-T7-4`, `b2-T7-5`); key cache by `(URL, Accept representation)` (`b2-T7-10`); share one cache sidecar reader/writer propagating `final_url` as base both for imports (`S9-4`) and opened cached JSON-LD files (`b2-T7-12`); pass `jsonld::ContextLoader` (with `fs_policy`/budget, marking missing context `Truncated` — `B1-S9-3`) and project `prefixes.ttl` (`b2-T7-9`) into `imports::load::parse`; validate fetched JSON-LD contexts with `json::valid` instead of `serde_json` (**P6**).
  2. `src/imports/catalog.rs`: replace the hand-written XML tag reader (`:127-203`) with `rdfxml::xml::Scanner` events — gaining `xml:base` stacks (`B1-S9-4`), prefixed XML namespaces (`b2-T7-1`), and entity limits; replace `Catalog::scan` with `workspace::disk::scan_roots_matching` and cache by mtime (**P6**).
  3. `src/imports/{mod,worker}.rs`: index resolved statuses by normalized IRI (`A5-13` O(1) lookup, formatting per-spelling diagnostics — `B1-S9-9`); accumulate retries in a set instead of `Option::or` (`b2-T7-2`); signal worker cancellation on empty `sync` (`b2-T7-6`); retain catalog-mapped HTTP target for URN Fetch quick fix (`b2-T7-3`); propagate transitive import failures to editable parent edges (`b2-T7-13`); key `Memo::files` by `(PathBuf, base)` and gate `Imports::sync` on an `imports_changed` bit (**P6**).
- **Deletes:** Ad-hoc XML catalog tag scanner, `Catalog::scan` duplicate walker, comma-splitting `Link` parser, literal `http://` checks, `serde_json` validation parse, and O(n²) status scan.
- **IDs closed — 17 distinct (+1 dup = 18 rows): 0C / 0H / 15M / 2L** | *Perf:* `P1` (`A5-13`), `P6` (`b2-T7-6`, `Catalog::scan`, `Memo::files`, `Imports::sync`) | *Other:* `O5` (catalog), `O11` (sidecar/scan)
  - **M:** `B1/S9/B1-S9-3`, `A1/S9/S9-4` *(+dup `A1/A5/A5-5`)*, `B2/T7/b2-T7-9`, `B2/T7/b2-T7-10`, `B2/T7/b2-T7-12`, `B2/T7/b2-T7-4`, `B2/T7/b2-T7-5`, `B2/T7/b2-T7-7`, `B2/T7/b2-T7-8`, `B2/T7/b2-T7-1`, `B2/T7/b2-T7-2`, `B2/T7/b2-T7-6`, `B2/T7/b2-T7-3`, `B2/T7/b2-T7-13`, `A1/A5/A5-13` **perf**
  - **L:** `B1/S9/B1-S9-4`, `B1/S9/B1-S9-9`
- **Property test / oracle:** Local loopback HTTP + catalog suite (`TURTLE_LSP_ALLOW_PRIVATE_HOSTS=1`, private `TURTLE_LSP_CACHE_DIR`): redirects, HTTP 300, uppercase schemes, multi-`Link` with commas, `Accept`-negotiated JSON-LD vs Turtle at one URL, namespaced/`xml:base` catalogs, transitive failure in CLI, concurrent retries/cancels, and `timing_` linear status resolution.
- **Size / Risk / Prerequisites:** **Size M, Risk Medium** (`PR 25`). Depends on `F5` (`rdfxml::xml::Scanner` exports) and `F2` (catalog folder deletion `Effects`). Ensure backward-compatible cache read/invalidation.

---

### F12 — Verified Staged Binary Installation, Release Matrix & Platform Discovery
- **Principles:** `principle-encode-lessons-in-structure`, `principle-build-the-lever`
- **Defect removed:** Six copies of OS/arch release selection and unguarded binary install/discovery paths break Windows ARM64, custom `CARGO_TARGET_DIR`, GNU `tar` on Windows, interrupted builds, `dash` `\c` paths, CRLF checksums, malformed Windows `PATH`, and user-file permissions.
- **Design & module placement:**
  1. `test/fixtures/release-targets.json` (derived from `.github/workflows/release.yml:138-145`): one release-target matrix tested against `build.lua`, `install.sh`, `install.ps1`, JetBrains `ServerLocator.java`, `build.gradle.kts`, and `test/nvim-release.mjs` (covering `win32`/`arm64` `b2-T9-4` and host `.exe` sandbox naming `b2-T9-16`).
  2. `build.lua` & `install.sh`: fail `exec` on any non-zero signal (`b2-T9-11`), read Cargo `--message-format=json` executable path (`b2-T9-5`), use `%SystemRoot%\System32\tar.exe` on Windows (`b2-T9-12`), probe `<staged> --version` *before* `fs_rename` (`b2-T9-6`); strip `\r` in `install.sh` checksum matching (`b2-T9-10`) and print paths with `printf '%s\n'` (`b2-T9-9`).
  3. `editors/jetbrains/.../ServerLocator.java`: return typed `(Path, Source::{Override, Bundled, Path})`, catch `InvalidPathException` per entry (`b2-T9-14`), `chmod` *only* `Bundled`, skip non-executable `Path` entries, and report invalid `Override` clearly (`b2-T9-13`).
- **Deletes:** Hardcoded `target/release` path and post-swap version probe in `build.lua`, unconditional `chmod` in `ServerLocator`, and hardcoded Unix executable name in JetBrains Gradle tests.
- **IDs closed — 10 distinct (+0 dups = 10 rows): 0C / 0H / 10M / 0L** | *Other:* `O16`
  - **M:** `B2/T9/b2-T9-4`, `B2/T9/b2-T9-5`, `B2/T9/b2-T9-6`, `B2/T9/b2-T9-9`, `B2/T9/b2-T9-10`, `B2/T9/b2-T9-11`, `B2/T9/b2-T9-12`, `B2/T9/b2-T9-13`, `B2/T9/b2-T9-14`, `B2/T9/b2-T9-16`
- **Property test / oracle:** Release-matrix parity test across all 6 selectors; `build.lua` fault-injection tests (signal kill, custom `CARGO_TARGET_DIR`, failing `--version` preserves previous binary); `dash` `\c` + CRLF checksum tests in `test/install.test.mjs`; JetBrains unit tests on Windows CI (`.github/workflows/ci.yml`).
- **Size / Risk / Prerequisites:** **Size M, Risk Low** (`PR 26`). Independent of Rust core PRs.

---

## 3. Built on the Foundations

### 3A. Bugs (Open PRs, 12 Singletons & Reconciled Duplicate Ledger)

**343 of 355 open distinct bugs** are owned by Foundations `F1`–`F12` in Section 2 (each bug listed once). The remaining 3 open-PR bugs, 12 local singletons, 34 duplicates, and 2 non-bug headings complete all 394 rows of `ALL-BUGS.tsv`.

#### Already Fixed in Open PRs (Do Not Re-Plan)
- **PR `#227`** (*3 canonical + 3 merged duplicates = 6 rows*):
  - `A1/A4/A4-05` (**C**) *(+dup `A1/S8/S8-3` M)* — Turtle "Organise prefixes" keeps file header comments.
  - `A1/S2/S2-2` (**C**) — SPARQL "Organise prefixes" refuses non-comment lines between directives.
  - `A1/S1/S1-1` (**H**) *(+dups `A1/S10/S10-1` H, `A1/A5/A5-9` H)* — CLI UTF-8 BOM handling (`cli/files.rs`, `check.rs`, `format.rs`, `query.rs`). *(Residual non-CLI BOM sites live in `F1`.)*
- **In-review prerequisites (0 `ALL-BUGS.tsv` rows closed directly; rebase listed PRs on top):**
  - **PR `#216`**: adds `Knowledge::in_class_hierarchy` and fixes JSON-LD `context_edit` after `null` → prerequisite for `F5`/`PR 5`, `F6`/`PR 16–18`, `F8`/`PR 19`, `F9`/`PR 20`.
  - **PR `#219`**: fixes 7 flaky tests, adds `extensions::Runs` + graph cancel, adds `mimalloc` to lib tests → prerequisite for `F3`/`PR 9–10` and `F10`/`PR 22` (`#217` baseline).
  - **PR `#220`**: fixes SPARQL `PREFIX:` lexer split, subquery completion checkpoints, `navigation::target_at` → prerequisite for `F5`/`PR 14`, `F10`/`PR 24`.
  - **PR `#221`**: scanner-based OWL/XML `<Prefix>` detection → prerequisite for `F5`/`PR 13`.
  - **`abhishekkundu25/turbowl#22`**: cancel inside a reasoning round → prerequisite for measuring cancel/latency in `F3`/`PR 10` and `F9`/`PR 20`.

#### The 12 True Singletons (`PR 27` — `0C / 0H / 6M / 6L`)
Local fixes where a shared abstraction would add indirection without removing another decision (`principle-subtract-before-you-add`):

| Bug ID | Sev | Where | Fix Direction & Behavior Test |
|---|---:|---|---|
| `A1/S1/S1-4` | M | `src/syntax/parser.rs:1730`, `src/features/format.rs` | Add `[` `]` arm to `P::reifier` and `Cst::reifier` for RDF 1.2 `~ []`; check parse + format idempotence. *(Medium-term: eliminate duplicate `Cst` parser — see Section 3C.)* |
| `B1/S1/b1-S1-1` | M | `src/syntax/lexer.rs:317` | Lex `@base`/`@prefix`/`@version` as `LangTag` when immediately after a `String` token in all 4 Turtle-family syntaxes. |
| `B2/T4/b2-T4-3` | M | `src/syntax/splice.rs:299,681` | Require previous non-comment token to be `{` before taking TriG `opens_block` splice shortcut; verify via `oracle::check`. |
| `B1/S2/S2b-3` | M | `src/sparql/lexer.rs:961` | Reset `too_complex` path run at `FILTER`/`BIND`/`VALUES`/`OPTIONAL`; >2,000 short paths separated by `FILTER` pass while one overlong path still stops. |
| `A1/S3/S3-10` | M | `src/jsonld/format.rs:26` | Return explicit `FormatStatus::Unchanged` (not `None`) on empty JSON-LD so `format`/`format --check` exits 0 instead of 2. |
| `B2/T8/b2-T8-2` | M | `editors/vscode/src/query-results-view.js:293` | Compare signed integer/decimal cells with scaled `BigInt` instead of IEEE `Number(a) - Number(b)`; test `9007199254740993` vs `9007199254740992` (covers VS Code & JetBrains). |
| `A1/S10/S10-5` | L | `src/cli/files.rs:339`, `src/cli/mod.rs` | Mark explicitly named skipped files `incomplete = true` (exit 2) to match CLI help, or align help text (Section 6). |
| `A1/S8/S8-8` | L | `src/features/hover.rs:333` | Escape Markdown punctuation in rendered label/comment text (also used by completion docs). |
| `B1/S6/S6-N3` | L | `src/owx/reader.rs:1108` | Emit an OWL API departure warning when dot-segment normalization changes an absolute IRI (confirm policy in Section 6). |
| `B1/S10/S10b-4` | L | `src/reasoning/diagnostics.rs:55` | Deduplicate symmetric / `eq-rep` reasoning findings by `(code, sorted fault terms)` and drop self-identical `eq-diff*`. |
| `B1/S10/S10b-6` | L | `src/reasoning/diagnostics.rs:200` | Place OFN/OWL/XML reasoning findings on the subject's `refs_of(iri)` span within each axiom (add column assertions to `test/reasoning.test.mjs`). |
| `B2/T8/b2-T8-17` | L | `editors/vscode/syntaxes/{turtle,sparql}.tmLanguage.json` | Allow `\uXXXX` and `\UXXXXXXXX` inside `<...>` IRI rules in both TextMate grammars; test in `grammar.test.mjs`. |

#### Reconciled Duplicate Ledger (34 Merged Duplicates + 2 Non-Bug Headings)
Every left-hand row is counted solely under its canonical right-hand row (equal or higher severity):

| Merged Duplicate | Canonical Owner | Foundation / PR | Merged Duplicate | Canonical Owner | Foundation / PR |
|---|---|---|---|---|---|
| `A1/S10/S10-1` (H) | `A1/S1/S1-1` (H) | PR `#227` | `A1/S3/S3-08` (M) | `A1/A2/A2-15` (H) | `F6` |
| `A1/A5/A5-9` (H) | `A1/S1/S1-1` (H) | PR `#227` | `A1/A2/A2-05` (M) | `A1/S3/S3-06` (M) | `F6` |
| `A1/S8/S8-3` (M) | `A1/A4/A4-05` (C) | PR `#227` | `B1/S3/S3-K3` (M) | `A1/S3/S3-06` (M) | `F6` |
| `A1/A1/A1-02` (M) | `A1/S1/S1-2` (M) | `F1` | `B1/S3/S3-K1` (L) | `A1/A2/A2-06` (M) | `F6` |
| `B1/S2/S2b-7` (L) | `A1/S1/S1-3` (L) | `F1` | `A1/A4/A4-15` (L) | `A1/S8/S8-6` (L) | `F7` |
| `A1/A5/A5-7` (H) | `A1/S9/S9-8` (H) | `F2` | `A1/S7/S7-9` (L) | `A1/A4/A4-11` (M) | `F9` |
| `B2/T5/b2-T5-5` (L) | `B2/T6/b2-T6-13` (M) | `F2` | `A1/A4/A4-09` (M) | `A1/S7/S7-4` (M) | `F9` |
| `B1/S8/X1` (C) | `B1/S3/X-1` (C) | `F3` | `B1/S3/S3-K2` (L) | `A1/S3/S3-11` (L) | `F10` |
| `A1/A5/A5-3` (M) | `A1/S10/S10-3` (M) | `F3` | `A1/A2/A2-10` (M) | `A1/S4/S4-4` (M) | `F10` |
| `B1/S7/B1-S7-10` (L) | `B1/S10/S10b-5` (L) | `F3` | `A1/S5/S5-6` (L) | `A1/A3/A3-8` (M) | `F10` |
| `A1/A2/A2-08` (M) | `A1/S6/S6-1` (M) | `F5` | `B1/S5/S5b-4` (L) | `B1/S6/S6-N2` (M) | `F10` |
| `A1/S6/S6-3` (L) | `A1/A3/A3-1` (M) | `F5` | `A1/S2/S2-9` (M) | `A1/S2/S2-3` (M) | `F10` |
| `B1/S6/S6-K2` (L) | `A1/A3/A3-1` (M) | `F5` | `A1/A5/A5-5` (M) | `A1/S9/S9-4` (M) | `F11` |
| `B2/T2/T2-05` (M) | `A1/A3/A3-1` (M) | `F5` | `A1/S8/S8-4` (L) | `A1/A4/A4-08` (M) | `F5` |
| `B2/T2/T2-02` (M) | `A1/A4/A4-08` (M) | `F5` | `A1/S5/S5-4` (L) | `A1/A3/A3-12` (M) | `F5` |
| `A1/S5/S5-2` (L) | `A1/A3/A3-3` (M) | `F5` | `A1/S4/S4-7` (L) | `B1/S4/S4b-4` (L) | `F5` |
| `A1/S3/S3-05` (M) | `A1/A2/A2-02` (H) | `F6` | `A1/S3/S3-04` (M) | `A1/A2/A2-03` (H) | `F6` |

*Non-bug TSV extraction artifacts (2 rows, empty severity/where/root_cause):* `A1/S8/Checked` and `A1/S8/Still` (`audit2/fable/S8.md:150,155` Markdown subheadings).

---

### 3B. Performance (`P1`–`P8`, Issue `#217` & Scaling Budgets)

All **42 distinct performance bugs** (43 raw rows including `A1/S3/S3-08` ≡ `A1/A2/A2-15`) plus **Issue `#217`** and all ~30 non-bug scaling findings from `SECTIONS-perf.md` are delivered inside Foundations `F1`–`F11` (cross-referenced here, zero double-counting):

| Perf Cluster | Root Cause & Measured Peak Cost | Owning Foundation(s) & PR(s) | Non-Bug `SECTIONS-perf.md` Items Absorbed | Scaling Proof (`timing_` / `bench/perf.mjs`) |
|---|---|---|---|---|
| **P1** (10 uniq + 1 dup) | Linear membership & sorted-table scans (`S1-5` 6.46 s, `A2-15` 4.48 s, `A5-8` 6.88 s, `A5-13` 3.93 s, `A1-15` 2.34 s, `A4-12` $O(N^3)$ 0.61 s) | **F8** (`PR 19`), **F6** (`PR 16`), **F7** (`PR 15`), **F9** (`PR 20`), **F11** (`PR 25`) | `curation::Checks::multiple` (3.71 s), `Input::index_of`, `definition_at`, `Run::fail_with`, `!instances().is_empty()`, `workspace_diagnostics` queue, `web/app/app.js` `Map`; **test harness prerequisite:** `test/lsp-client.mjs` `framer` (`Buffer.concat` per frame — land in `PR 6`); optional low-priority `vendor/spargebra` `SELECT`/`BIND` sets (`PR 24` after profiling `sparql::format` expression projections) | `timing_` linear tests (`t(2N)/t(N) < 2.6`) for every fixed loop; exact order equality |
| **P2** (5 uniq) | Repeated prefix-scope rebuilds & linear `Shortener` (`S2-1` 7.71 s CLI / 1.82 s hover stall, `A1-11` 103 ms, `b2-T1-7` 106 ms, `T2-14` 52 ms, `A3-10` 68 ms) | **F7** (`PR 15`), **F10** (`PR 24` `SparqlParser` reuse) | `query-results-view.js` `tableOf` (162 ms), `prefixes::binding` (1.15 s), `refactor::each_shortenable` (3.24 s), `owl.rs` `others` sort (371 ms), `completion/{owx,jsonld}.rs`, `workspace_symbols` pre-filter, update `parser.clone()` (2.02 s) | `Shortener == linear_shorten` property test; 6 `timing_` linear tests; JS `Proxy` read counter |
| **P3** (9 uniq) | Per-item whole-doc/workspace rescan (`S4-1` **22.35 s** main-loop stall, `A4-20` **11.2 MB** outline JSON, `b2-T3-10` 2.04 s, `b2-T5-9` +1.13 s, `b2-T5-7` 531 ms, `b2-T7-14` 413 ms, `T2-13` 316 ms) | **F6** (`PR 16–17`), **F8** (`PR 19`), **F9** (`PR 20–21`), **F2** (`PR 7`), **F4** (`PR 11`) | `sparql/features/{display,completion}.rs` cached `refs_by_start`, `shacl_validate::Placer` map, `Recorder::scope` once per element, `jsonld/rename::term_definition`, `Knowledge::ordered` sorted on mutation, `web/app/editor.js` tree parent map | 8 `timing_` linear tests; `bench/perf.mjs` `batch-many-files` & `document-symbol-many-types`; JS `diagnosticMarks` counter |
| **P4** (7 uniq) | Line/col rescan from 0 + quadratic `fix_all_in` clash/`replace_range` (`b2-T3-12` 3.30 s, `b2-T4-1` 483 ms, `b2-T4-2` 502 ms, `A2-18` 165 ms, `S10-2`/`S10b-1` 20× workspace analyses) | **F1** (`PR 6`), **F6** (`PR 16–17`) | `quickfix::removal` via `a.lines` (21.6 s on 128k one-line file → linear) | 5 `timing_` linear tests; `LineStarts` vs `line-index` oracle; `check --fix` 2-pass idempotence |
| **P5** (5 uniq) | SHACL per-dataset recompilation, cyclic depth-cut blowup & step-cap billing (`S7-11` 4.06 s, `S7-12` 4.01 s, `B1-S7-1` 1.8 s + abort, `B1-S7-5` aborts 1M nodes) | **F9** (`PR 20`) | `Run::instances` subclass cache (0.61 s → linear), static `C::component`, structural `result_key`, `Soften::new` `&str` dedup | 3 `timing_` linear tests + 1M×45 regression + W3C SHACL & overlay equivalence |
| **P6** (3 uniq) | Redundant re-parsing & unguarded background runs (`b2-T7-6`, `b2-T10-20`, `b2-T10-21`) | **F6** (`PR 17`), **F10** (`PR 24`), **F3** (`PR 10`), **F11** (`PR 25`), **F2** (`PR 7`), **F4** (`PR 2`, `PR 11`) | RDF/XML rename 3–6 parses → 1; SPARQL query/format 3 parses → 1; `owx::base_at` single pass (`#155` item 1); `jsonld/loader` `json::valid`; SPARQL SHACL/reasoning skip + `same_triples` merge walk; `Catalog::scan` mtime cache; `Memo::files` eviction; `context_changed` batch; `invalidate_open_prefixes` diff; double initial index dedup | 6 unit/integration gating tests + `timing_workspace_files_changed_with_jsonld_contexts_is_linear` |
| **P7** (3 uniq + **#217**) | Large clones, per-item alloc churn & JSON-LD 10 ms keystroke budget (`A2-14` **158 MB RSS** from 160 KB, `S3-07` 4.14 s, `A3-7` 852 ms, **#217** 17–24 ms x86 / 99k vs 18k allocs) | **F10** (`PR 22–23`), plus zero-risk clone removals in `PR 6`, `PR 9`, `PR 16`, `PR 19` | `ofn/rdf::Mapper::roles` bilinear `clear()` (3.54 s → linear); `server.rs` `req.params` move; `splice.rs` borrowed pre-check; `File::text` move in `batch` (3–4× copies → 1); `jsonld/rename` `Cow` text; consuming `Kept`; `web/engine/src/api.rs` move; `xml:lang` `Arc<str>` (`#136` item 4) | `tests/jsonld_budget.rs`, `bench/perf.mjs --only big-file-peak` (< 64 B/input byte), 4 `timing_` tests. **Measure PR `#219` x86 first** before deciding `@graph` splice |
| **P8** (0 perf-only rows; shares 2 Crit) | Synchronous blocking I/O & UI/main-loop stalls (`write_back` `F_FULLFSYNC` **9.45 s** for 2k files / **71.1 s** for 16k; 200 ms hover wait; JetBrains EDT Gson/export) | **F1** (`PR 1`, sharing `A5-1`, `b2-T3-5`), **F3** (`PR 10`), **F4** (`PR 12`) | All 3 blocking stalls (`A1/S10`, `B1/S10`, `B2/T9`) | `bench/perf.mjs` `cli-format-write` (< 3× `format --check`); hover-during-proof `documentSymbol` `< 20 ms` |

*Bounded non-defects left alone (`principle-subtract-before-you-add`):* `layout/printer.rs` depth-256 `Term::width` (linear), `jsonld/context_edit.rs` `OnceCell` single lex, `rdfxml::xml::cursor` / `owx::expected` byte-0 scan (2–16 ms up to 6.3 MB; PR `#221` already cut the second scan), `ofn/expected.rs::restart` on broken headers.

---

### 3C. Other Areas (Deduplication, Architecture Hygiene, Docs & CI Gaps)

#### Cross-Reference of `OTHER.md` Clusters (`O1`–`O17`)
Every deduplication, client, browser, and installer cluster is delivered by its owning Foundation (zero double-counting):
`O1` → **F2** (`PR 8`) · `O2` → **F3** (`PR 9`) · `O3` → **F1** (`PR 1`) · `O4` → **F1** (`PR 6`) · `O5` → **F5** (`PR 13`) + **F11** (`PR 25`) · `O6` → **F7** (`PR 15`) · `O7` → **F3** (`PR 9–10`) · `O8` → **F8** (`PR 19`) · `O9` → **F5** (`PR 5`) + **F10** (`PR 22, 24`) + `curation.rs` string edit via `syntax::strings` (`PR 16`) · `O10` → **F9** (`PR 20–21`) · `O11` → **F2** (`PR 7`) + **F6** (`PR 17`) + **F9** (`PR 20`) + **F11** (`PR 25`) · `O12` → **F3** (`PR 4`) + **F6** (`PR 16`) + **F9** (`PR 20`) + **`PR 27`** · `O13`/`O14`/`O15`/`O17` → **F4** (`PR 2, 11, 12`) · `O16` → **F12** (`PR 26`).

#### Structural Hygiene & `AGENTS.md` / `ARCHITECTURE.md` Deviations (`PR 27`, after reshapes settle)
1. **Public-interface & `boundaries` tightening (`src/lib.rs`):** Narrow needlessly `pub` items (`sparql::validate`, `jsonld::Dropped`, `Analysis::with_loader`, `refactor::apply` + remove doctest line `:79`, `cli::output`); fix private-in-public `features::shacl_validate::ByUri`; add consumer-reachable return types (`shacl::validate::{Report,ValidationResult,Failure}`, `imports::{Target,Format}`, `query::{Inference,Outcome,Solutions,Triples}`, `sparql::{Diagnostic, lexer::Token}`, `jsonld::json::{JsonDoc,Array,Object,Member,Token}`, `rdf::graph::GTriple`, `analysis::Fallback` or narrow) to the doctest; lock `sparql/{structure,diagnostics,validate,format}.rs` into `boundaries`; add a grep/lint test forbidding `std::fs::read_to_string` outside `workspace::disk` and verifying `pub` items match consumers.
2. **Oracle & layer cleanup:** Move `src/analysis.rs:982-1138` (`same_*`) into `src/oracle.rs`; move `context.only` filtering from `ide/edit.rs` into `quickfix::code_actions`; move `imports::fetch_actions` LSP `CodeAction` building into `features`; replace `extensions::run_query`'s 3 dedicated methods in `server/progress.rs` with one narrow `Client` hook; unify `cli::to_stdout` `BrokenPipe` (5 sites), `cli::args::Args`, `batch::Problem::{code, severity}`, and one `CODES` constant registry (`src/diagnose.rs` → `cli/output.rs`).
3. **Stale module docs & comments:** Update `src/vocab.rs` (`tools/check-vocab.sh`), `src/jsonld/mod.rs` (`graphs` is populated), `src/ofn/mod.rs` (list `expected`, remove linear claim), `src/owx/mod.rs` & `completion/owx.rs` (rename writes OWL/XML), `src/workspace/kinds.rs` (case rules), and `AGENTS.md`/`ARCHITECTURE.md` (`workspace_diagnostics`/`published` state groups, `sparql::format` scoped-thread exception).
4. **Long-function pragmatism (`principle-laziness-protocol`):** Do **not** mechanically split flat dispatch tables (`Mapper::axiom`, `Run::constraint`, `Settings::apply_at`); let `define_entry`, `server::request`, `load_lenient`, XML tag scanners, and `rename_term` shrink naturally through `F1`, `F3`, `F5`, `F6`, `F10`. Defer replacing `features/format.rs::Cst` (350 lines of duplicate Turtle grammar) to an optional post-plan PR only after measuring `bench/perf.mjs --only big-file-peak`.

#### The 12 CI & Test-Infrastructure Gaps (Mapped to Delivery PRs)
1. `test/lsp-client.mjs` quadratic `framer` → **`PR 6`** (unblocks all LSP `timing_` tests).
2. Completion-vs-Grammar bidirectional chaos oracle (removing `tests/chaos.rs:795-891` exemption) → **`PR 5, 13, 14`**.
3. Cross-syntax rename round-trip & graph-isomorphism oracle → **`PR 17, 18`**.
4. `tests/diagnostics_agree.rs` extended to closed files, subset context files, reasoning, BOM, `--fix` filters, `previousResultId` → **`PR 1, 7, 16, 20`**.
5. SHACL differential, overlay & recursive order-independence oracle → **`PR 20, 21`**.
6. W3C SPARQL 1.2 evaluation suite (`eval12`, 60 tests) wired into `tests/w3c_sparql_eval.rs` → **`PR 24`**.
7. Browser fault-injection suite (dirty reopen, failed IndexedDB, WASM trap, >2k Replace All, cyclic graph) + shared `static-server.mjs` → **`PR 2, 11`**.
8. VS Code `settings-schema.test.mjs` driving real WASM `Settings::from_layers` + `scope: "window"` check → **`PR 9`**.
9. JetBrains Windows CI job (`.github/workflows/ci.yml`) + close-during-lookup test → **`PR 12, 26`**.
10. Installer & `build.lua` fault-injection + Windows ARM64 / `dash` / CRLF tests → **`PR 26`**.
11. `ofn::signature::check` debug/runtime guard & reasoning column assertions (`test/reasoning.test.mjs`) → **`PR 23, 27`**.
12. Full LSP request sweep in `tests/chaos.rs` (`#97`) & `oracle::check` TriG/cross-file `Kept` coverage → **`PR 10, 27`**.

---

## 4. Verifiable PR Sequence (`PR 1`–`PR 27`)

Sequenced per `principle-sequence-verifiable-units`: **Wave 1 (`PR 1`–`PR 5`) closes all 8 open Critical bugs** (and can be developed largely in parallel because each touches a disjoint subsystem). Every PR is Size S–M and independently verifiable in release mode (`cargo test --release --locked`, Node/web/client suites).

| PR | Foundation(s) | Bugs Closed (`C/H/M/L`) | Critical & High Bugs Closed | Main Files | Tests Added / Gates | Dependencies |
|---:|---|---:|---|---|---|---|
| **PR 1** | **F1a** (Atomic `write_back`, pre-read `Stamp`, BOM) + **P8** | **5** (`2/0/1/2`) | **C:** `A1/A5/A5-1`, `B2/T3/b2-T3-5` | `src/syntax/mod.rs`, `src/workspace/disk.rs`, `src/cli/files.rs`, `src/extensions/run_query.rs`, `src/settings.rs`, `src/ofn/expected.rs` | Pre-existing temp + concurrent save conflict test; BOM parity (`runQuery`, `turtle-lsp.json`, `.ofn`); `bench/perf.mjs` `cli-format-write` | Open **PR `#227`** |
| **PR 2** | **F4a** (Browser persistence, bulk replace, fetch, walks) + **P6** | **8** (`2/4/2/0`) | **C:** `B2/T10/b2-T10-7`, `B2/T10/b2-T10-8` · **H:** `B2/T10/b2-T10-4`, `b2-T10-9`, `b2-T10-10`, `b2-T10-11` | `web/app/{editor,workspace-store,files,search}.js` | Playwright/Node: dirty folder reopen, failed IndexedDB + `beforeunload`, 2,500-match Replace All, NT/NQ/`@base` fetch, `walkHandle`/`walkDropped` budgets | None (parallel with PR 1, 3, 4) |
| **PR 3** | **F2a** (`DocKey` identity & single active layer) | **7** (`2/1/3/1`) | **C:** `B2/T6/b2-T6-7`, `B2/T1/b2-T1-11` · **H:** `A1/A5/A5-10` | `src/workspace/{uri,mod}.rs`, `src/cli/files.rs`, `src/features/{navigation,shacl_validate}.rs`, `src/server.rs`, `src/knowledge/` | Two `?rev=` URIs format isolation; SPARQL buffer masks disk RDF on rename; symlink stdin; local import dedup; canonical URI sort | None |
| **PR 4** | **F3a** (Hardened LSP wire, handshake, `process_id`) | **3** (`1/0/2/0`) | **C:** `B1/S3/X-1` *(+dup `B1/S8/X1`)* | `src/server/wire.rs`, `src/server.rs` | Lone UTF-16 surrogate frame recovery, pre-`initialized` notification + `exit`, dead parent PID exit, unguarded phase panic-guard test | None |
| **PR 5** | **F5a** (JSON-LD `json::path_to`, key completion, `context_edit`) | **12** (`1/2/6/3`) | **C:** `B2/T2/T2-01` · **H:** `A1/A2/A2-12`, `B2/T2/T2-10` | `src/jsonld/{json,context_edit}.rs`, `src/features/completion/jsonld.rs`, `src/features/curation.rs` | Bare-key `:` value preservation, sibling/duplicate/@json/@value/missing-comma/escape/shadowed `@context` tests + JSON-LD completion chaos sweep | Open **PR `#216`** |
| **PR 6** | **F1b** (`syntax::lines`, checkpointed `LineStarts`, host mirror) + **P4** + `lsp-client.mjs` framer | **14** (`0/1/7/6`) | **H:** `A1/S9/S9-3` | `src/syntax/{lines,parser,sniff}.rs`, `src/analysis.rs`, `src/workspace.rs`, `src/layout/`, `src/features/{symbols,quickfix}.rs`, `src/sparql/features/outline.rs`, `src/query/mod.rs`, `web/app/{lsp-host,text,app}.js`, `test/lsp-client.mjs` | Metamorphic LF/CRLF/CR-only tests across 9 syntaxes; `LineStarts` vs `line-index` oracle + `u32::MAX` clamp; `timing_` long-line/equal-len/CR-fold; `lsp-host.js` replay parity | `PR 1` |
| **PR 7** | **F2b** (`workspace::deps`, `Effects`, reparse barrier, `stale_open`) + **P3**, **P6** | **14** (`0/2/11/1`) | **H:** `A1/S9/S9-8` *(+dup `A5-7`)*, `B2/T1/b2-T1-12` | `src/workspace/{prefixes,contexts,disk,mod}.rs`, `src/server.rs`, `src/batch.rs` | Differential multi-file `oracle::check` (dir deletes, `prefixes.ttl`, contexts, catalogs during initial index, rename barrier); `timing_` clean batch & context-changed scaling | `PR 3`, `PR 1` |
| **PR 8** | **F2c** (One file-kind & eligibility table + `data/file-kinds.json`) + **O1** | **9** (`0/1/6/2`) | **H:** `B2/T8/b2-T8-10` | `src/workspace/kinds.rs`, `data/file-kinds.json`, `src/server.rs`, `src/server/workspace_diagnostics.rs`, `editors/vscode/`, `plugin/turtle_lsp.lua`, `web/app/` | Table-driven parity test from `data/file-kinds.json` across `WATCHED_FILES`, VS Code, Neovim, JetBrains, Browser in lower/UPPER/mixed case; closed SPARQL parity | `PR 7` |
| **PR 9** | **F3b** (`worker::Latest`, `run_query`, `server::layers` + `Layer::File`, `ClientCaps`) + **O2**, **O7** | **16** (`0/2/11/3`) | **H:** `A1/A1/A1-14`, `B2/T8/b2-T8-1` | `src/worker.rs`, `src/server/{layers,registrations,workspace_diagnostics,published,mod}.rs`, `src/settings.rs`, `src/extensions/run_query.rs`, `editors/vscode/{package.json,src/client.ts,src/web/extension.ts}` | `worker::Latest` `Spawn::Inline` state-machine test; cancel-in-batch, spawn failure, shutdown drain; settings push/pull/`null` & `0 = unlimited` via real WASM; capability matrix | `PR 4`, Open **PR `#219`** |
| **PR 10** | **F3c** (Typed `knowledge::Changes`, versioned async diags, async hover, `Mirror::sync`) + **P6**, **P8** | **8** (`0/0/6/2`) | — | `src/knowledge/update.rs`, `src/server/{refresh,shacl,reasoning,hovers,mod}.rs`, `src/reasoning/state.rs`, `src/extensions/graph.rs` | Cross-file refresh under continuous traffic; stale range bounds; hover-during-proof `documentSymbol` `< 20 ms`; SPARQL edit skips SHACL/reasoning; `#71` mirror reuse | `PR 9`, **`turbowl#22`** |
| **PR 11** | **F4b** (Shared `WorkerHost`, Browser UI & Cycle-Safe `web/app/graph/`) + **P3**, **P6** | **11** (`0/3/6/2`) | **H:** `B2/T10/b2-T10-3`, `b2-T10-12`, `b2-T10-13` | `web/app/{lsp-host,lsp-worker,editor-lsp,editor,query-pane,app}.js`, `web/app/graph/{model,tree,rings}.js`, `src/extensions/graph.rs`, `editors/vscode/src/web/handler.ts` | WASM trap recovery in startup & `Fix All`; outline refresh; closed diagnostic eviction; 2-class cycle + self-loop + `reveal` page 3 + O(N log D) `diagnosticMarks` counter; stable blank/literal graph IDs | `PR 2`, `PR 6` |
| **PR 12** | **F4c** (VS Code, Neovim & JetBrains generations, root sync & EDT offload) + **P8** | **15** (`0/2/13/0`) | **H:** `B2/T8/b2-T8-8`, `B2/T9/b2-T9-17` | `editors/vscode/src/{activate,extension,graph,graph-webview,query-results,webview,web/{extension,files}}.ts`, `plugin/turtle_lsp.lua`, `lsp/turtle_lsp.lua`, `editors/jetbrains/.../QueryResults.java` | VS Code desktop/web folder & scheme change, stale query disposal/export, graph snapshot; Neovim `Save As`, rootless isolation, XML re-enable; JetBrains close-during-lookup + EDT offload | `PR 8`, `PR 11` |
| **PR 13** | **F5b** (Single `rdfxml::xml::Scanner`/`cursor` + XML & OFN completion) + **O5** | **19** (`0/1/12/6`) | **H:** `A1/A2/A2-07` | `src/rdfxml/{xml.rs,xml/cursor.rs,expected.rs}`, `src/owx/expected.rs`, `src/ofn/expected.rs`, `src/features/completion/{rdfxml,owx,ofn}.rs` | Bidirectional XML/OFN completion chaos oracle (removing `tests/chaos.rs:795-891` exemption); CDATA/comment split, relative `#Pu`, escapes, `<Prefix>` anchor, cursor self-use filter | `PR 1`, Open **PR `#221`** |
| **PR 14** | **F5c** (Turtle, TriG & SPARQL lexer-checkpoint slot completion) | **13** (`0/1/8/4`) | **H:** `B2/T2/T2-19` | `src/features/completion.rs`, `src/sparql/features/completion.rs` | Turtle/TriG/SPARQL completion chaos sweep across comments, open strings, directives, TriG graphs, reifiers, paths, SHACL enums, multiword keywords | Open **PR `#220`** |
| **PR 15** | **F7** (Indexed `Shortener`, `Sweep`/`QuerySweep`, directive runs, `ofn::PrefixTable`) + **P2**, **O6** | **13** (`0/0/9/4`) | — | `src/syntax/names.rs`, `src/features/{prefixes,refactor,symbols,diagnostics,hover,curation,skos_structure,hierarchy}.rs`, `src/sparql/features/{diagnostics,actions,rename}.rs`, `src/ofn/`, `src/knowledge/read.rs`, `editors/vscode/src/query-results-view.js` | `Shortener == linear_shorten` property test; 7 `timing_` linearity tests (`S2-1`, `A1-11`, `A3-10`, `b2-T1-7`, `T2-14`, `S1-5`, `b2-T3-11`); JS `Proxy` read counter; shadowed-prefix round-trip | `PR 6`, Open **PR `#227`** |
| **PR 16** | **F6a** (`EditTransaction`, CLI filters, live-verified quick fixes, `SparqlFixer`) + **P1**, **P3**, **P4** | **15** (`0/5/10/0`) | **H:** `B1/S10/S10b-1`, `S10b-2`, `A1/A2/A2-15` *(+dup `S3-08`)*, `A1/A4/A4-13`, `B2/T3/b2-T3-1` | `src/features/{edits,quickfix,refactor,curation}.rs`, `src/sparql/features/actions.rs`, `src/batch.rs`, `src/imports/mod.rs` | `check --fix` 2-pass convergence + `--ignore`/`--select`/`--unsafe-fixes` oracle; stale quick-fix re-verification; `timing_` for `b2-T3-10`, `b2-T3-12`, `b2-T7-14`, `A2-15`; `curation` via `syntax::strings` | `PR 5`, `PR 15`, Open **PR `#216`**, **`#227`** |
| **PR 17** | **F6b** (Neutral linear broken-file guards & cross-syntax graph-verified rename) + **P3**, **P4**, **P6** | **21** (`0/3/15/3`) | **H:** `A1/A4/A4-06`, `A1/S4/S4-1`, `A1/A2/A2-18` | `src/syntax/text_edit.rs`, `src/rdfxml/rename.rs`, `src/features/navigation/{mod,owl,owl/owx}.rs`, `src/sparql/features/rename.rs`, `src/ide/navigation.rs` | Whole-workspace rename round-trip & `G[old↦new]` isomorphism oracle across Turtle/SPARQL/RDF-XML/OFN/OWL-XML; `timing_` for `S4-1` & `A2-18`; embedded SHACL-SPARQL & error-recovery tests | `PR 7`, `PR 15`, `PR 16` |
| **PR 18** | **F6c** (JSON-LD `SourceIndex` & context-verified rename/references) | **19** (`0/6/10/3`) | **H:** `A1/S3/S3-01`, `A1/A2/A2-02` *(+dup `S3-05`)*, `A1/A2/A2-03` *(+dup `S3-04`)*, `B2/T1/b2-T1-1`, `b2-T1-8`, `b2-T1-14` | `src/jsonld/{source,expand,rename}.rs`, `src/features/navigation/jsonld.rs`, `src/ide/navigation.rs` | JSON-LD rename round-trip & context-closure equivalence oracle (coercions, `@none`, `@index`, protected copies, key/prefix capture, type-scoped order, SPARQL cross-refs) | `PR 5`, `PR 7`, `PR 17` |
| **PR 19** | **F8** (`Knowledge::term_kind`, `vocab.tsv` `Datatype`, `P1` ordered sets, `Role`, bounded `symbols`) + **P1**, **P3**, **O8** | **20** (`0/2/9/9`) | **H:** `A1/A3/A3-4`, `A1/A4/A4-20` | `src/knowledge/read.rs`, `data/vocab-sources.tsv`, `src/vocab.rs`, `src/features/{symbols,inlay,semantic,curation,skos_structure,completion/ranking,hierarchy}.rs`, `src/extensions/{graph,query}.rs`, `src/query/render.rs`, `src/syntax/parser.rs`, `src/analysis.rs`, `src/batch.rs` | Cross-feature `TermKind` parity test; 6 `timing_` linearity tests (`A5-8`, `T2-15`, `b2-T4-5`, `A1-15`, `b2-T6-15`, `curation`) + bounded `A4-20` payload; `tools/check-vocab.sh` | Open **PR `#216`**, `PR 6` |
| **PR 20** | **F9a** (Unified `shacl::{vocab,model}`, explicit failures, `CompiledShapes`, sound recursion, honest status) + **P5**, **P3**, **O10** | **25** (`0/1/19/5`) | **H:** `B2/T10/b2-T10-1` | `src/shacl/{vocab,model,validate.rs,validate/meter.rs}`, `src/features/{shacl_validate,shacl_lint,completion/ranking}.rs`, `src/knowledge/facts.rs`, `src/diagnose.rs`, `src/batch.rs`, `src/cli/output.rs`, `web/app/app.js` | W3C SHACL Core + order-independence + overlay equivalence + lint-vs-validator parity; `tests/diagnostics_agree.rs` (reasoning & subset context); 5 `timing_` tests (`S7-11`, `S7-12`, `A4-12`, `B1-S7-1`, `T2-13`, `b2-T5-7`) + 1M×45 test; Toolbox status test | `PR 19`, Open **PR `#216`**, **`turbowl#22`** |
| **PR 21** | **F9b** (Tokenized `shacl::sparql`, embedded queries, scoped dataset, exact `shacl::literal`, rendering) + **P3** | **18** (`0/0/9/9`) | — | `src/shacl/{sparql,literal}.rs`, `src/rdf/dataset.rs`, `src/features/{embedded,shacl_lint/sparql,shacl_validate}.rs` | W3C SHACL-SPARQL + XSD date/time/duration/regex boundary tests; `?PATH` & string-literal tests; ordinary query blank-node isolation; `timing_` for `b2-T4-6`; literal message round-trip | `PR 20` |
| **PR 22** | **F10a** (JSON-LD fault isolation, scoped-context freeze, IRI byte budget & **Issue `#217`**) + **P7**, **O9** | **7** (`0/2/2/3`) | **H:** `A1/A2/A2-14`, `A1/A2/A2-16` | `src/jsonld/{json,context,expand,to_rdf,lint}.rs`, `tests/jsonld_budget.rs` | W3C JSON-LD suite; fault-isolation test; `timing_` for `S3-07`, `A2-14` (< 64 B/byte); `tests/jsonld_budget.rs` & `bench/perf.mjs --only big-file-peak` | `PR 5`, Open **PR `#219`** (measure x86 first) |
| **PR 23** | **F10b** (RDF/XML, OFN & OWL/XML conformance, recovery & `ofn::rdf`) + **P7** | **17** (`0/0/14/3`) | — | `src/rdfxml/{xml,grammar}.rs`, `src/ofn/{lexer,grammar,rdf}.rs`, `src/owx/reader.rs` | W3C RDF/XML 1.2 & OWL 2 tests; 126-item `rdf:rest`, entity floor, `its:dir`, `parseType="Literal"`, missing `(`, `rdf:langString`, `timing_` for `A3-7` & `Mapper::roles`; `ofn::signature::check` guard | `PR 13` |
| **PR 24** | **F10c** (Vendored `spargebra` patches & single `sparql::prepare_spargebra`) + **P6**, **O9** | **7** (`0/0/4/3`) | — | `vendor/spargebra/{src/parser.rs,PATCH.md}`, `src/sparql/{spargebra_input,diagnostics,validate,format}.rs`, `src/query/mod.rs`, `tests/w3c_sparql_eval.rs` | `tools/check-vendor.sh`; W3C SPARQL 1.1 + **1.2 (`eval12`, 60 tests)**; check/format/query parity; zero `ENCODE_FOR_URI` / `<unreported>` errors | Open **PR `#220`**, `PR 15` |
| **PR 25** | **F11** (Representation-aware fetch/cache, `Scanner`-backed catalog & indexed import worker) + **P1**, **P6**, **O5**, **O11** | **17** (`0/0/15/2`) | — | `src/fetch.rs`, `src/imports/{load,catalog,worker,mod}.rs`, `src/jsonld/loader.rs` | Local loopback HTTP + catalog suite (redirects, 300, scheme case, multi-`Link`, `Accept` cache, `xml:base`, namespaced `<uri>`, transitive CLI failure, cancel/retry); `timing_` for `A5-13` | `PR 7`, `PR 13` |
| **PR 26** | **F12** (Verified staged install, release-target matrix & JetBrains `ServerLocator`) + **O16** | **10** (`0/0/10/0`) | — | `test/fixtures/release-targets.json`, `build.lua`, `install.sh`, `install.ps1`, `editors/jetbrains/.../ServerLocator.java`, `editors/jetbrains/build.gradle.kts`, `.github/workflows/ci.yml` | Release-matrix parity across 6 selectors; `build.lua` signal/probe/target-dir tests; `dash` `\c` & CRLF checksum tests; JetBrains Windows CI job | None (independent) |
| **PR 27** | **12 Singletons** + **Architecture/CI Hygiene** (`O12`) | **12** (`0/0/6/6`) | — | `src/lib.rs`, `src/oracle.rs`, `src/analysis.rs`, `src/syntax/{lexer,parser,splice}.rs`, `src/sparql/lexer.rs`, `src/jsonld/format.rs`, `src/reasoning/diagnostics.rs`, `src/features/hover.rs`, `src/cli/`, `editors/vscode/`, `tests/chaos.rs` | Unit tests for all 12 singletons; `cargo test --release --locked --doc` + tightened `boundaries` + no-`read_to_string` lint; `cli-codes.test.mjs`; LSP request chaos sweep (`#97`) | `PR 1`–`PR 26` (so `src/lib.rs` edits once) |

---

## 5. Numbers & Script-Verified Coverage Check

### Impact of Top Foundations (Distinct Open Bugs)

| Slice | Foundations Included | Distinct Bugs | Critical | High | Medium | Low | % of Open Bugs (355) |
|---|---|---:|---:|---:|---:|---:|---:|
| **First 5 PRs** | `F1a`, `F4a`, `F2a`, `F3a`, `F5a` | **35** | **8** (100%) | 7 (18%) | 14 | 6 | 9.9% |
| **Top 5 Foundations (by severity)** | `F4`, `F2`, `F1`, `F5`, `F3` | **154** | **8** (100%) | **20** (51%) | 94 | 32 | 43.4% |
| **Top 5 Foundations (by volume)** | `F6`, `F5`, `F9`, `F4`, `F10` | **207** | 3 | **30** (77%) | 130 | 44 | 58.3% |
| **Top 10 Foundations (severity & volume identical)** | `F1`–`F6`, `F8`–`F11` | **320** | **8** (100%) | **39** (100%) | 201 | 72 | **90.1%** |
| **All 12 Foundations** | `F1`–`F12` | **343** | **8** (100%) | **39** (100%) | 220 | 76 | **96.6%** |
| **Remaining Singletons** | `PR 27` | **12** | 0 | 0 | 6 | 6 | 3.4% |

### Exact Reconciliation Against `ALL-BUGS.tsv` (394 Rows)

| Bucket | Rows | Critical | High | Medium | Low | Empty |
|---|---:|---:|---:|---:|---:|---:|
| 12 Foundations (`F1`–`F12`) | **343** | 8 | 39 | 220 | 76 | 0 |
| Singletons (`PR 27`) | **12** | 0 | 0 | 6 | 6 | 0 |
| Already fixed in open PR `#227` | **3** | 2 | 1 | 0 | 0 | 0 |
| **Subtotal: Distinct Canonical Bugs** | **358** | **10** | **40** | **226** | **82** | **0** |
| Merged duplicate rows (Section 3A ledger) | **34** | 1 | 3 | 15 | 15 | 0 |
| Non-bug TSV heading rows (`A1/S8/Checked`, `A1/S8/Still`) | **2** | 0 | 0 | 0 | 0 | 2 |
| Unplaced real bugs | **0** | 0 | 0 | 0 | 0 | 0 |
| **Grand Total (`ALL-BUGS.tsv`)** | **394** | **11** | **43** | **241** | **97** | **2** |

*Note on critical count:* `ALL-BUGS.tsv` has 11 raw critical rows = 2 fixed in PR `#227` (`A1/A4/A4-05`, `A1/S2/S2-2`) + 1 duplicate (`B1/S8/X1` → `B1/S3/X-1`) + **8** distinct open critical bugs (`A1/A5/A5-1`, `B2/T3/b2-T3-5`, `B2/T10/b2-T10-7`, `B2/T10/b2-T10-8`, `B2/T6/b2-T6-7`, `B2/T1/b2-T1-11`, `B1/S3/X-1`, `B2/T2/T2-01`).

<details><summary>Reproducible Coverage Verification Script (run against this file and <code>ALL-BUGS.tsv</code>)</summary>

```python
from pathlib import Path
import csv, re
from collections import Counter

plan_dir = Path("$SP/plan")
rows = {f"{r['audit']}/{r['report']}/{r['id']}": r
        for r in csv.DictReader((plan_dir / "ALL-BUGS.tsv").open(), delimiter="\t", quoting=csv.QUOTE_NONE)}
sev = {k: r["severity"] for k, r in rows.items()}
rank = {"critical": 0, "high": 1, "medium": 2, "low": 3}

def verify(text: str):
    id_re = re.compile(r"`((?:A1|B1|B2)/[^/`\n]+/[^/`\n]+)`")
    sec2 = text.split("## 2. The 12 Foundations")[1].split("## 3. Built on the Foundations")[0]
    foundations = {}
    parts = re.split(r"^### (F\d+) — ", sec2, flags=re.M)
    for i in range(1, len(parts), 2):
        fid, body = parts[i], parts[i + 1]
        id_sec = body.split("- **IDs closed")[1].split("- **Property test")[0]
        canonical = []
        for line in id_sec.splitlines()[1:]:
            # strip *(+dup ...)* notes before counting canonical IDs
            cleaned = re.sub(r"\*\(\+dups? [^)]+\)\*", "", line)
            canonical.extend(id_re.findall(cleaned))
        foundations[fid] = canonical

    sec3a = text.split("### 3A. Bugs")[1].split("### 3B. Performance")[0]
    pr227_blk = sec3a.split("#### Already Fixed in Open PRs")[1].split("#### The 12 True Singletons")[0]
    pr227 = [id_re.findall(re.sub(r"\*\(\+dups? [^)]+\)\*", "", l))[0]
             for l in pr227_blk.splitlines() if l.strip().startswith("- `")]
    singles_blk = sec3a.split("#### The 12 True Singletons")[1].split("#### Reconciled Duplicate Ledger")[0]
    singles = [id_re.findall(l)[0] for l in singles_blk.splitlines() if l.startswith("| `")]

    dup_blk = sec3a.split("#### Reconciled Duplicate Ledger")[1]
    dups = {}
    for line in dup_blk.splitlines():
        if line.startswith("| `"):
            cells = [c.strip() for c in line.strip("|").split("|")]
            for j in (0, 3):
                if j + 1 < len(cells) and id_re.search(cells[j]):
                    dups[id_re.search(cells[j]).group(1)] = id_re.search(cells[j + 1]).group(1)
    headings = id_re.findall(dup_blk.split("Non-bug TSV extraction artifacts")[1])

    all_f = [x for xs in foundations.values() for x in xs]
    canonical = all_f + singles + pr227
    assert len(canonical) == len(set(canonical)), f"Duplicate canonical: {[k for k,v in Counter(canonical).items() if v>1]}"
    for d, c in dups.items():
        assert c in canonical, f"Dup {d} -> unknown canonical {c}"
        assert rank[sev[c]] <= rank[sev[d]], f"Severity inversion: {d} -> {c}"
    assert set(headings) == {k for k, v in sev.items() if not v}
    total = canonical + list(dups.keys()) + headings
    assert Counter(total) == Counter(rows.keys()), (
        f"Missing: {set(rows) - set(total)}, Extra: {set(total) - set(rows)}"
    )
    return len(foundations), len(all_f), len(singles), len(pr227), len(dups), len(headings)

doc = (plan_dir / "PLAN.md").read_text()
print("VERIFIED:", verify(doc))
```
</details>

---

## 6. Open Questions for the Maintainer

| # | Topic & Bug ID(s) | Question / Constraint | Recommendation |
|---:|---|---|---|
| 1 | **Virtual `?rev=` URIs** (`B2/T6/b2-T6-7`, `F2`) | Should query/fragment URIs (e.g. `file:///a.ttl?rev=1`) participate in workspace indexing/rename, or stay isolated read-only overlays? | **Isolate as read-only overlays**: never merge into workspace triples or rename targets; format/hover/diagnostics run against their own buffer alone. |
| 2 | **CLI `write_back` durability** (`P8`, `B2/T3/b2-T3-5`, `F1`) | Dropping per-file `f.sync_all()` (`F_FULLFSYNC`) cuts 2k-file writes from 9.45 s to ~0.1 s (matching `rustfmt`/`ruff`), while atomic rename still prevents torn files. Acceptable? | **Drop `f.sync_all()`** by default (keep atomic temp-file rename + pre-rename `Stamp` verification + parallel `rayon` writes). |
| 3 | **CLI `check` reasoning & safe fixes** (`B1/S10/S10b-3`, `S10b-8`, `A1/S10/S10-5`) | (a) Should `check` run `reasoning::run_inline` when enabled in settings? (b) Should `jsonld-undefined-prefix` move to `--unsafe-fixes`? (c) Should explicitly named skipped files exit 2 (matching `--help`) or update help to 0? | **(a) Yes** (restores editor/`check` parity and registers `turbowl/*` in `CODES`); **(b) Yes** (adding a prefix changes valid JSON-LD triples); **(c) Exit 2** for explicitly named skipped files (keep 0 for scan-skipped files). |
| 4 | **`shacl.maxTriples: 0` / `reasoning.maxTriples: 0`** (`B1/S9/B1-S9-2`, `F3`) | Code skips every run at `0`, while `package.json`, `turtle-lsp.schema.json`, and `README.md` document `0` as "no limit" (matching `query.maxRows`). | **Make `0` mean "no limit"** (`Option<u64>`) in `settings.rs` so code matches all three docs and `query.maxRows`. |
| 5 | **VS Code multi-root settings scope** (`B2/T8/b2-T8-9`, `F3`) | `editors/vscode/test/manifest.test.mjs:79` currently pins `scope: "resource"`, even though the server is single-settings per session. | **Change session-wide settings to `scope: "window"`** and update `manifest.test.mjs:79` until per-root server settings exist. |
| 6 | **Neovim rootless buffer reuse & Browser nested roots** (`B2/T9/b2-T9-1`, `B2/T10/b2-T10-11`, `F4`) | (a) Should rootless Neovim buffers use per-buffer isolation or parent-directory root? (b) Should Browser Editor forbid nesting one linked folder under another, or match by longest prefix? | **(a) Per-buffer isolation** (never cross-edits unrelated files); **(b) Match by longest path prefix** (supports monorepos safely). |
| 7 | **Documented limits & spec departures** (`A1/S4/S4-2`, `B1/S6/S6-N3`, `B1/S5/S5b-5`, `A1/A4/A4-20`) | (a) `S4-2` departs from `oxrdfxml` to match W3C RDF/XML 1.2 `its:dir`; (b) `S6-N3` warns on OWL/XML absolute IRI dot-segments (OWL API divergence); (c) `S5b-5` offers project `prefixes.ttl` as importable in `.ofn`; (d) `A4-20` caps outline `detail` type list. | **(a) Follow W3C RDF/XML 1.2** and update `oxrdfxml_departures`; **(b) Warn** with a dedicated code; **(c) Offer as importable** (adds local `Prefix(…)` on accept, preserving self-contained `.ofn`); **(d) Cap at 3 types + `", … (+N)"`**. |
| 8 | **JSON-LD `#217` x86 10 ms budget & `format.rs::Cst`** (`F10`, `PR 22`, `Section 3C`) | (a) If `Cow<'a, str>` + direct interning still exceeds 10 ms on GitHub x86 runners, should we add a top-level `@graph` splice or document reference hardware in `docs/specs/jsonld.md`? (b) Is deleting `format.rs::Cst` worth parser complexity? | **(a) Measure PR `#219` + `Cow`/arena first**; only add `@graph` splice if x86 still > 10 ms; **(b) Defer `Cst` removal** unless `big-file-peak` stays flat and Turtle 1.2 drift recurs. |

