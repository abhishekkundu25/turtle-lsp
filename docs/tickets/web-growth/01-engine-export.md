# 01: Engine: query export formats

**What to build:** spec Implementation Decisions "Engine API". The `query` op takes an optional export format and answers the exported text beside the display rows, from the native renderers in the query module (CSV and TSV for SELECT, SPARQL JSON for SELECT and ASK, Turtle for CONSTRUCT and DESCRIBE). A format that does not fit the answer's kind is an error naming both. The format is parsed once into an enum where the request enters.

**Blocked by:** none. **Status:** ready

- [ ] `web/test/engine.test.mjs`: each format on a SELECT, an ASK and a CONSTRUCT equals what `turtle-lsp query --format <f>` prints for the same files and query; a mismatched format (CSV for ASK) and an unknown format are errors; no format gives today's answer unchanged.
- [ ] The renderers made public are listed in the public-interface doctest; `cargo test --release --locked --doc` passes.
- [ ] fmt, clippy, lib unit tests, `node web/build.mjs` (size budget holds), `web/test/engine.test.mjs`.
