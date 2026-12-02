# 01: A deep JSON-LD context fails, not the process

**What to build:** spec pattern 4, A5-1. `Processor` counts the depth of
`define` (→ `define_entry` → `expand` → `define`, `src/jsonld/context.rs`
~1813-1873) and fails past `json::MAX_DEPTH` with `ErrorCode::ContextOverflow`.
A 150 KB chain of term definitions in a local file or a remote context gives
an error, not a stack overflow.

**Blocked by:** none. **Status:** ready-for-agent

Files: `src/jsonld/context.rs` (the `Processor` depth only), `src/jsonld/context/tests.rs`.

- [ ] `src/jsonld/context/tests.rs`, beside `a_context_including_itself_overflows`: a chain of 10,000 terms `"t0":"t1",…` processed on a thread with a 256 KiB stack gives `ContextOverflow` (aborts on `e45b2821`).
- [ ] fmt, clippy, `cargo test --lib jsonld`.
