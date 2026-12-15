# 04: Many terms with scoped contexts are processed in linear time

**What to build:** spec decision 4. Finding: `A1/S3/S3-07`. In
`define_entry` step 21 (`src/jsonld/context.rs` ~:2215-2246) each scoped
context is validated by `process_items(result, …)`, which clones `result`;
its first `Terms::set` (~:623-631) copies the shared overlay (all terms
defined so far), and `compact` (~:659-673) moves them into a new base. A
context with N terms that each have a scoped context costs N². The same
runs at every keystroke for an inline context. `Terms` gets `freeze`
(fold the overlay into the base, whatever its size), called on
`result.terms` right before the validation: the validation then starts
with an empty overlay and `compact` has nothing to do. Reads and writes
see base and overlay alike, so no result changes.

**Blocked by:** 03 (lock: step 21 lies beside step 22), 01 (the counter
for the class test). **Status:** todo. **Size:** S (about 15 lines).

Files: **`src/jsonld/context.rs`** (`Terms` ~:623-673, step 21 ~:2215-2246), `src/jsonld/context/tests.rs`.

- [ ] Red first: `timing_many_terms_with_scoped_contexts_process_in_linear_time` in `src/jsonld/context/tests.rs` beside `timing_doubling_nested_contexts_overflow_quickly`: N terms `"tN": {"@id": "http://example.org/tN", "@context": {"x": "http://example.org/x"}}`, N = 4,000 and 8,000, `t(2N) <= 2.2 * t(N)`. Fails on the base (about 4.5x).
- [ ] Class test: the allocated bytes of the same parse, counted with the counter of ticket 01, grow at most 2.2x from N to 2N.
- [ ] `cargo test --test w3c_jsonld` passes unchanged (scoped-context semantics).
- [ ] Budget: `node bench/perf.mjs --only jsonld-contexts` (row `jsonld-contexts-keystroke`) does not get slower.
- [ ] fmt, clippy, lib unit tests, the `timing_` test alone.
