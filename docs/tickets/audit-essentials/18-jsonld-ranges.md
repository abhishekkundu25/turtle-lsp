# 18: JSON-LD compact-use ranges in source bytes

**What to build:** spec pattern 3 (A3-4), after 09. The expander's cached
form keeps decoded lengths; where it meets a source span (`expand_use`,
`src/jsonld/expand.rs` ~:411-419, and the `IriUse` builders ~:776,
~:1129-1133, ~:1280-1283), a string whose span is longer than its value
converts `prefix_len` with `json::source_offset`; `None` records a full IRI,
not a compact use. `expand()` takes the text (callers `src/jsonld/mod.rs`
~:161, `src/jsonld/rename.rs` ~:617). `src/features/inlay.rs` (~:49-51) uses
`.get()`.

**Blocked by:** 09. **Status:** ready-for-agent

Files: `src/jsonld/expand.rs`, `src/jsonld/mod.rs`, **`src/jsonld/rename.rs`** (the `expand` call only), `src/features/inlay.rs`, **`src/features/navigation/jsonld.rs`** (a test only).

- [ ] `src/features/inlay.rs` test: context `{"A€€":"http://ex.org/"}` with key `"A€€:p"`: no panic, local name `p`; `"ex:p"` hint at the right place.
- [ ] `src/features/navigation/jsonld.rs` test: the use span of `ex` covers the escape.
- [ ] fmt, clippy, lib unit tests, `cargo test --test chaos`.
