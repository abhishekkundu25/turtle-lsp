# 01: serde_json writes the answers

**What to build:** every answer goes out as `serde_json` writes it, with the
same members and values as before. The key-sorting serializer goes with the
tests that only prove its order.

**Blocked by:** None (can start immediately). **Status:** ready-for-agent

Files: `src/server/wire.rs`, `src/server/tests.rs`.

- [ ] `encode` is one call; `Canonical` and its helper types are gone; the module doc says what is true now.
- [ ] `an_answer_is_the_text_of_its_result_as_a_value` and `the_initialize_result_is_the_text_its_value_gave` pass on parsed values, and a test fails when an `initialize` answer holds one key twice.
- [ ] The frame around an answer is still byte for byte what `lsp-server` writes for the same body.
- [ ] No Node test depends on the order of members or of a rename's files.
