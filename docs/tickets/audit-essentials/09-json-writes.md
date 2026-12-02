# 09: One JSON encoder; JSON-LD writes read back

**What to build:** spec patterns 2 and 3 in JSON-LD. In `src/jsonld/json.rs`
beside `Parser::decode` (~:806) and `unicode_escape` (~:856): one escape
`step` used by `decode` and the new `value(raw_inner)`, `source_offset(raw_inner,
decoded) -> Option<usize>`, `escape` (moved from `json_escape`,
`src/jsonld/rename.rs` ~:72) and `quoted`. A2-4: JSON-LD key completion
(`src/features/completion/jsonld.rs`, after `items()` ~:189-212) escapes the
label (quoted key) or quotes it (bare key); labels and filter text stay
decoded. A5-2: the rename's repeated-key check (`rename.rs` ~:165-185)
compares decoded keys. A5-3: `context_refs` (~:655-695) selects by definition
id first, replaces a whole-term string, finds an escaped prefix's end with
`source_offset` or refuses, and checks collisions on decoded values. A5-5:
`pick` returns `Option` and `rewrite_use` returns `Result` (~:222-270,
~:416-421); a spelling must expand back to the target through `expand_iri`.
A5-13: the source index records a `null` context reset
(`src/jsonld/source.rs` ~:568-572) and `resolve` (~:697-711) does not look past
it.

**Blocked by:** none. **Status:** ready-for-agent

Files: `src/jsonld/json.rs`, **`src/jsonld/rename.rs`**, `src/jsonld/source.rs`, **`src/features/completion/jsonld.rs`** (the key-label hunk after `items()` only).

- [ ] `src/features/completion/jsonld.rs` test: `{"@context":{"a\"b":"urn:property"},"a|":1}` inserts `a\"b`.
- [ ] `src/jsonld/rename.rs` tests: renaming `urn:old` to `urn:new` in `{"@id":"urn:s","urn:old":1,"urn:new":2}` is `Err`; renaming `p` to `r` in `{"@context":{"p":"urn:prop","q":"p"},"p":1,"q":2}` keeps the graph or is `Err`; renaming to `urn:new` with `{"@context":{"urn":"https://example.org/"},"https://example.net/old":1}` is `Err`.
- [ ] `src/jsonld/source.rs` test: in `{"@context":{"p":"https://example.org/"},"urn:child":{"@context":[null,{"q":"p:k"}],"q":1}}` the string `p:k` has no prefix.
- [ ] fmt, clippy, lib unit tests, `test/jsonld*.test.mjs` that cover rename.
