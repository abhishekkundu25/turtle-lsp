# Triage: A5 (`src/ofn`, `src/jsonld`)

| ID | verdict | verified | corrected severity | one-line reason | effort |
|---|---|---|---|---|---|
| A5-1 | MUST | yes | high | Unbounded recursion in `define`/`expand` bypasses `MAX_DEPTH` and `MAX_CONTEXT_STEPS`; stack overflow aborts the process and cannot be caught by `catch_unwind`, reachable from a ~150 KB local/remote context on 8 MiB rayon threads (~25 KB in WASM). | S |
| A5-2 | SHOULD | yes | medium | `check_duplicate_keys` compares raw slices instead of `m.key`, risking silent property loss on rename when a colliding key uses escapes (`\/`, `\uXXXX`); rare collision, ~5-line fix. | S |
| A5-3 | SHOULD | yes | medium | `context_refs` filters by raw source before `DefId`, making its escape-refusal error at `:689` unreachable and breaking `@context` if an escaped term ref is skipped; rare input, ~5-line fix. | S |
| A5-4 | SHOULD | yes | medium | Top-level unwrap ignores `@index`, emitting root `{"@index", "@graph"}` triples in the default graph instead of a blank-node named graph per JSON-LD 1.1; rare root shape, 3-line fix. | S |
| A5-5 | MUST | yes | medium | `pick()` falls back to `new` after `gives(new)` fails, so IRI rename silently writes a wrong IRI (or shadowed term) when `new` collides with a prefix (e.g. `urn:`, `tag:`, `doi:`) or a `@context` term. | S |
| A5-6 | SHOULD | yes | low | `ContextCache` omits effective post-redirect `loaded.url` from `Processed`/`Dep` and `DesktopLoader::Stamp` omits the `.url` sidecar; real cache-key hole, very rare mid-session trigger, small fix. | S |
| A5-7 | SKIP | yes | low | `fs_policy` already confines reads to canonical paths inside workspace roots (no git FIFOs or outside symlinks), matching `workspace/disk.rs` and `imports/load.rs`; workspace FIFO/TOCTOU race is too speculative for `O_NONBLOCK` plumbing. | S |
| A5-8 | SHOULD | yes | medium | `term_edits` rewrites compact-IRI term uses by `same_origin` without checking which prefix definition bound the key, corrupting uses under a shadowing/sibling prefix; rare shape, moderate fix. | M |
| A5-9 | SHOULD | yes | low | `sort_statements` reorders `out.statements` without updating `out.graphs`, mis-nesting document outline children for named graphs with nested object properties; UI-only, quads are unaffected. | M |
| A5-10 | SKIP | yes | low | Out-of-range f64 (`> 1.8e308`) inside `@type: @json` serializes as `"null"^^rdf:JSON`; vanishingly rare in realistic data, matches JS `JSON.stringify`, and not worth adding a `SyntaxError` path to `to_rdf`/`jcs`. | S |
| A5-11 | SKIP | yes | low | `Walk::resolve` is quadratic only in the count of separate inline `{}` objects inside one `@context` array; real arrays have 1–5 items (large single objects already use `FxHashMap`), so no meaningful hot-path gain at realistic scale. | M |
| A5-12 | SHOULD | yes | low | Stray `Prefix(...)` rebinding a standard prefix inside `Ontology(...)` leaves `self.checked` stale while `rdf.rs` honors the rebinding; recovery-only on invalid OFN, 2-line fix. | S |
| A5-13 | SHOULD | yes | low | `Walk::context` drops `null` resets and `Walk::resolve` falls back to `self.before`, so renaming an outer prefix can edit an independent post-reset IRI; rare trigger, small reset-flag fix. | S |
| A5-14 | SKIP | yes | low | `rdf.rs:378` truncates `invalid` without a `"More than 10000 errors"` marker; requires >10,000 bad `rdf:PlainLiteral` axioms in one file and the user already gets 10,000 errors. | S |

## MUST FIX

### A5-1: Local term dependencies can exhaust the process stack
An acyclic chain of local term definitions (`"t0": "t1"`, `"t1": "t2"`, …) recurses through `define` → `define_entry` → `expand` → `define` with no depth limit while JSON nesting stays at depth 2. Although the server wraps requests and analyses in `worker::catch` (`catch_unwind`), a Rust stack overflow aborts the process and cannot be caught; workspace indexing and CLI parse on 8 MiB rayon threads (WASM ~1 MiB, main thread 64 MiB), and remote contexts accept up to 20 MiB (`MAX_FETCH_BYTES`), so a ~150 KB chained context can kill the server or CLI.
**Evidence:** `src/jsonld/context.rs:1404-1429` (`step` only bounds context calls), `:1830-1845` (`expand` recurses into `define`), `:1857-2120` (`define`/`define_entry` unbounded recursion); `src/server.rs:113, :458`, `src/cli/mod.rs:244`, `src/fetch.rs:35`.
**Fix:** Add a recursion-depth counter on `Processor` incremented/decremented in `define` (e.g. `MAX_TERM_DEPTH = 256`), returning `ErrorCode::ContextOverflow` when exceeded, and add a unit test with a 10,000-term chain on a small stack.

### A5-5: An IRI rename can write a different IRI from the requested target
When renaming an IRI, `pick()` validates candidate spellings (including `new` itself) with `ctx.term(c).is_none() && gives(c)`, then silently falls back to `new` via `.unwrap_or_else(|| new.to_string())` when every candidate fails. On ordinary unescaped JSON-LD—such as renaming to a non-`//` IRI (`urn:`, `doi:`, `did:`, `tag:`, `data:`) whose scheme matches a prefix in `@context`, or to an IRI that is already a term key in `@context` (with coercions or `null`)—rename succeeds while writing a different IRI or altered semantics.
**Evidence:** `src/jsonld/rename.rs:222-271` (`rewrite_use` and `pick` unconditional `new` fallback), `:416-421` (`definition_edits` using `pick`, unlike `:380-386` which already returns `Err`); `src/jsonld/context.rs:806-824`.
**Fix:** Make `pick()` and `rewrite_use()` return `Result<String, String>`, verifying that the chosen spelling (including fallback paths at `:223-235`) is not a term of `ctx` and expands to `new` under the use's flags, and return an error if no valid spelling exists.
