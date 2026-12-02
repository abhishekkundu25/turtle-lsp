# Triage — A7 (SHACL, Reasoning, Knowledge)

| ID | verdict | verified | corrected severity | one-line reason | effort |
|---|---|---|---|---|---|
| A7-1 | MUST | yes | high | `C::LessThan` does $N \times M$ comparisons and allocations with no step charge, cancel poll, `!collect` stop, or result-cap check until the nested loop finishes. | S |
| A7-2 | MUST | yes | high | Dataset overlay filters focus nodes to added endpoints (`mine`), silently skipping shared focus nodes violated via multi-step paths, `sh:node`, `sh:sparql`, dataset shapes, or `rdfs:subClassOf`. | M |
| A7-3 | MUST | yes | high | `model::path_at` lacks cycle detection and a total node cap, so a 1-line cyclic path or shared path DAG hangs/OOMs synchronously on the main thread in `shacl_lint` and before budgets in `validate_report`. | S |
| A7-4 | MUST | yes | high | Final diagnostic dedup drops `sh:Violation` behind `sh:Warning`/`sh:Info` with the same range and message (common even without `sh:message` since default messages omit shape names), letting `check` exit 0. | S |
| A7-5 | MUST | yes | high | Nested validation failures (`?failure=true`, SPARQL error/timeout, ill-formed path, or depth cut) make `conforms()` return `true` (and cache it), producing false `sh:not` violations. | M |
| A7-6 | SHOULD | yes | low | `replace_path` scans raw text instead of SPARQL tokens, mangling `"$PATH"` literals; trivial fix using the already-imported `tokenize`. | S |
| A7-7 | SHOULD | yes | medium | `sparql_target` drops both constructed terms and predicate-only IRIs (`STerm::Iri`) via `ix.id(t)`, missing violations on those niche SPARQL targets. | M |
| A7-8 | SHOULD | partly | low | Using linear-time Rust `regex` is intentional by design (`validate.rs:27-29`), but emitting a `Failure` on compile/`size_limit` error instead of silently disabling the check is cheap. | S |
| A7-9 | SHOULD | yes | low | `ns_step`/`settle_namespaces` only track `is_own()` (80%) and miss `is_project()` (20%), leaving `described_generation` stale for cross-file SHACL lints on that boundary. | S |
| A7-10 | SHOULD | yes | low | `Run::supers` caches full ancestor sets per direct type without step/cancel checks; harmless on shallow ontologies, but quadratic on deep chains—caching `subclasses(required_class)` and charging steps fixes it cheaply. | S |
| A7-11 | MUST | yes | medium | `Placer::anywhere` collects and scans the entire `(focus, predicate)` row per violation ($O(V^2)$, up to 625M ops at the 25k result cap) with no cancel poll in the placement loop. | S |
| A7-12 | SHOULD | yes | low | Data-only dataset overlays recompile shared shapes/regexes/SPARQL on every unit; runs on save/CLI rather than per keystroke, meaningful mainly for many datasets with many regex/SPARQL shapes. | M |
| A7-13 | SHOULD | yes | low | Superseded reasoning jobs finish `Base::new`, `same_triples`, and up to 1 s of `diagnostics::of` proof search before checking `job.cancel`; bounded and off-thread, cheap to wire `job.cancel` in. | S |
| A7-14 | SKIP | yes | low | Explicitly documented as by design (`src/shacl/literal.rs:9-14`); `i128` already compares integer pairs exactly and >15-digit `xsd:decimal` bounds are too rare to justify an arbitrary-precision comparator. | M |
| A7-15 | SHOULD | yes | low | `DocFacts::shapes` ignores `sh:deactivated true`, so completion still marks deactivated constraints as required; ~10-line fix. | S |
| A7-16 | SHOULD | yes | low | `shacl_lint` warns `shacl-misplaced` on targeted property shapes whose `sh:path` lives in another file; a 1-line `!path_elsewhere` guard on the target-inferred branch fixes it. | S |
| A7-17 | SKIP | yes | low | Minor SHACL syntax nit: evaluating `sh:path (:p)` as `:p` causes no practical harm, Turtle `(...)` lists are always `rdf:nil`-terminated, and the W3C SHACL suite already passes. | S |
| A7-18 | SHOULD | yes | low | `DocFacts::shapes` resolves `sh:property` IRIs only in the same document, so reusable cross-file named property shapes do not feed completion ranking. | M |

## MUST FIX

### A7-1 — Unbounded quadratic loop in `sh:lessThan` / `sh:lessThanOrEquals`
A single focus node with $N$ path values and $M$ comparison values runs $N \times M$ comparisons and allocates up to $N \times M$ `ValidationResult`s before `check()` inspects `budget.results`, `!collect`, or cancellation, risking OOM or an uncancellable hang (including in the 10 s inline browser build).
Evidence: `src/shacl/validate.rs:845-846, 1195-1205, 1222-1242, 1321-1333`.
Fix: Check `!collect` and `out.len() > self.budget.results` inside a shared emit/stop path for all value-iterating constraints, and call `self.charge(...)` + `self.halted()` inside `C::LessThan` (and other loops over large `values`).

### A7-2 — Dataset overlay silently skips affected shared focus nodes
Validating a TriG/N-Quads/N-Triples/named-graph JSON-LD dataset restricts focus nodes to endpoints of the dataset's own triples, so violations introduced on shared focus nodes via multi-step paths, `sh:node`/`sh:not`/`sh:qualifiedValueShape`, `sh:sparql`, dataset-defined shapes, or added `rdfs:subClassOf` triples are missed and `turtle-lsp check` exits 0.
Evidence: `src/features/shacl_validate.rs:478-487`, `src/shacl/validate.rs:1857-1867, 1933-1943`, `docs/specs/shacl-dataset-units.md:83-92`.
Fix: Follow `docs/specs/shacl-dataset-units.md`: re-check all focus nodes (pass `among = None`) for shapes that can depend on non-local triples (multi-step/complex paths, nested shape constraints, `sh:sparql`, or when the overlay adds shapes or `rdfs:subClassOf`), and apply the `among` endpoint filter only to shapes proven local to the focus node.

### A7-3 — Exponential expansion of cyclic/shared path nodes in `Shapes::new`
`model::path_at` checks only `depth > 64` with no cycle detection or total node limit, so a 1-line cyclic path (`_:a sh:alternativePath (_:a _:a)`) or small shared DAG expands exponentially before validation budgets exist and synchronously on the LSP main thread during `shacl_lint`.
Evidence: `src/shacl/model.rs:79, 199-200, 257-293`, `src/shacl/validate.rs:1881`, `src/features/shacl_lint.rs:119`.
Fix: Thread an active `visiting: FxHashSet<Id>` (for cycles) and a mutable remaining-node budget (e.g., 4,096 nodes) through `path_at`, returning `Path::Invalid` when either is violated; this keeps `pub enum Path` unchanged and bounds merging, compilation, evaluation, and formatting automatically.

### A7-4 — Deduplication drops `sh:Violation` errors behind `sh:Warning`/`sh:Info`
Final deduplication keeps the first diagnostic per `(range.start, range.end, message)` before sorting by severity, so a `sh:Warning` or `sh:Info` shape hides a `sh:Violation` shape on the same target/constraint (even without `sh:message`, since default `component_message` strings omit shape names), causing `turtle-lsp check` to exit 0 on invalid data.
Evidence: `src/features/shacl_validate.rs:293-301, 794-809, 846-893`, `src/cli/check.rs:253-259`.
Fix: Sort by `severity_rank(d.severity)` before deduplicating (or include severity in the dedup key and/or retain the strongest severity while merging `related_information`) so an error is never discarded in favor of a lower-severity diagnostic.

### A7-5 — Failed nested checks yield false `sh:not` violations and poison conformance cache
`Run::conforms` treats an empty `tmp` results vector as `true` even when a nested shape failed (`?failure=true`, SPARQL query error/timeout, compile-time query error, ill-formed `sh:path`, or depth-limit `truncated`), returning `true` to `C::Not` (emitting a false violation) and caching that bogus result in `self.conforms` for non-`truncated` failures.
Evidence: `src/shacl/validate.rs:556-568, 1138-1153, 1177-1188, 1336-1410, 1447-1453, 1551-1563`.
Fix: Return a three-state outcome (`Conforms` / `Violates` / `Unknown`) from `check`/`conforms` (marking shapes with compile/path/query/depth failures as `Unknown`), never cache `Unknown`, and refrain from emitting violations in `Not`/`And`/`Or`/`Xone`/`Node`/`Qualified` when conformance is `Unknown`.

### A7-11 — Quadratic $O(V^2)$ diagnostic placement with no cancellation check
For each violation on a predicate, `Placer::anywhere` collects the entire `(focus, predicate)` triple row into a new `Vec` and scans it linearly; a hub node with 10,000–25,000 failing values (e.g., `dcat:dataset` or `^skos:inScheme`) performs hundreds of millions of iterations with gigabytes of temporary churn and zero `cancelled()` checks in `validate_unit`.
Evidence: `src/features/shacl_validate.rs:496-508, 691-720`.
Fix: Remove the unnecessary `.collect()`, cache a lazy `FxHashMap<Id, u32>` per `(focus, predicate, inverse)` in `Placer` once a row is queried repeatedly (or exceeds a small threshold), and poll `cancelled()` periodically inside the `validate_unit` placement loop.
