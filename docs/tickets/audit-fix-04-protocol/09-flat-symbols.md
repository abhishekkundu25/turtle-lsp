# 09: A client that takes flat document symbols gets them

**What to build:** `B2/T6/b2-T6-3`. The `documentSymbol` answer is always
`DocumentSymbolResponse::Nested` (`src/server.rs` ~:1748-1754;
`document_symbols`, `src/ide/display.rs` ~:51-57). A client that does not
declare `textDocument.documentSymbol.hierarchicalDocumentSymbolSupport` gets
items with `children` and `selectionRange` and no `location`, which it
cannot show. `ClientCaps` records the flag; when it is off, the tree is
flattened in `ide::display` into `SymbolInformation` (name, kind, location
with the document's URI and the symbol's range, the parent's name as
`containerName`) and answered as `Flat`.

**Blocked by:** 08 (`ClientCaps`). **Status:** done (1c1aaf38). **Size:** S (about 40
lines).

Files: `src/server/caps.rs` (one field), `src/server.rs` (the `DocumentSymbolRequest` arm ~:1748-1754), `src/ide/display.rs` (~:51-57), `src/server/tests.rs`.

- [ ] Red first: `src/server/tests.rs`, `a_client_without_hierarchical_symbols_gets_flat_ones_with_locations`, beside `embedded_dynamic_features_are_registered_after_initialized` (~:73): each item has `location.uri` and `location.range`, none has `children`; a nested symbol names its parent in `containerName`. Fails on `main` before the fix (`with location 0`). Repro: `$SP/audit3/repro/b2-T6/formats.mjs`.
- [ ] The flat list holds the same names, kinds and ranges, in the same order, as a depth-first walk of the nested answer for the same document (compared in the test for a Turtle, a TriG, a SPARQL and an RDF/XML fixture).
- [ ] The capability matrix of 08 gains the `documentSymbol` rows.
- [ ] `timeout 120 node --test --test-timeout=30000 test/display.test.mjs` stays green (a client with the flag gets the tree). fmt, clippy, lib unit tests.
