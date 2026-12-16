# 02: One function says whether a string is a compact IRI

**What to build:** spec decision 2, a seam with no finding of its own.
The rule "a colon after the first character, a prefix that is not `_`, a
suffix that does not start with `//`" is written six times and, in a
shorter and wrong form (only the `//` test), four more times:

- exact copies: `src/jsonld/context.rs` (`expand_from_step_4` ~:833-846,
  `Processor::expand` ~:1865-1871), `src/jsonld/expand.rs` (`pname_colon`
  ~:365-379), `src/jsonld/source.rs` (`Builder::classify` ~:375-392,
  `Walk::prefix` ~:673-680), `src/jsonld/lint.rs` (`form_of` ~:221-235);
- shorter forms: `src/jsonld/rename.rs` (`definition_forms` ~:464-466,
  the closures at ~:551-555 and ~:664-668, `compact_forms` ~:282).

One `pub(crate) fn compact_split(s) -> Option<(&str, &str)>` goes in
`context.rs` beside `is_absolute_iri` (~:282). The six copies call it and
are deleted; the rename forms call it too (so `_:b` and `:x` are no longer
split there).

**Blocked by:** none. Builds on PR 09 (it reshapes `source.rs` and
`rename.rs`; the copies are found again by the grep of the acceptance).
**Status:** todo. **Size:** S (about 30 lines added, about 60 deleted).

Files: **`src/jsonld/context.rs`** (~:282, ~:833-846, ~:1865-1871), **`src/jsonld/expand.rs`** (~:365-379), `src/jsonld/source.rs`, **`src/jsonld/lint.rs`** (~:221-235), `src/jsonld/rename.rs`.

- [ ] Red first: a table test of `compact_split` in `src/jsonld/context/tests.rs` (`ex:a`, `ex:`, `:a`, `_:b`, `http://x`, `a:b:c`, `@type`, an empty string), and one behaviour test through the rename, in `src/jsonld/rename.rs` tests beside the tests of `definition_forms`: a term whose value is `_:b` or `:x` is not treated as "prefix `_`" or "prefix empty". The rename test fails on the base if the shorter form splits it; if it does not fail, the ticket says so and lands as a pure deduplication.
- [ ] Class test: over every string of the W3C JSON-LD expand inputs that holds a colon, the classification of the index (`SourceIndex`), of the lint (`form_of`) and of expansion agree.
- [ ] `cargo test --test w3c_jsonld`, `cargo test --test jsonld_oracle` and `cargo test --test jsonld_lints` pass unchanged.
- [ ] fmt, clippy, lib unit tests, `test/jsonld.test.mjs`.
