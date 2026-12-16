# 10: Hover and completion documentation in the format the client reads

**What to build:** `B2/T6/b2-T6-6`. Hover (`md`, `src/features/hover.rs`
~:362-368, nine call sites; also `src/sparql/features/display.rs` and
`src/ofn/mod.rs`) and completion documentation (`resolve`,
`src/features/completion.rs` ~:743-756) are always Markdown. A client that
declares `hover.contentFormat: ["plaintext"]` or
`completionItem.documentationFormat: ["plaintext"]` shows the raw marks.
`ClientCaps` records the two lists. The builders stay as they are; the
conversion is at the two exits, where `ide::Session` hands the answer out
(`hover_or_wait`, `src/ide/display.rs` ~:32-50; `resolve_completion`,
`src/ide/edit.rs`): for a client that does not take Markdown, the kind is
`plaintext` and the text has no Markdown marks (emphasis marks, code
ticks, link syntax reduced to its text and URL).

**Blocked by:** 08 (`ClientCaps`), 09 (lock only: adjacent functions of
`src/ide/display.rs`). **Status:** done (22d521db, 17a7e2a1). **Size:** M (about 100
lines: one plain-text function and two call sites). The reason for M is the
conversion function; it is new code with no second use today.

Files: `src/server/caps.rs` (two fields), `src/server.rs` (`session` ~:1625-1635: one builder flag), `src/ide/mod.rs` (the flag), `src/ide/display.rs` (~:32-50), `src/ide/edit.rs` (`resolve_completion`), `src/server/tests.rs`.

- [ ] Red first: `src/server/tests.rs`, `a_plaintext_client_gets_plaintext_hover_and_completion_documentation`, beside `embedded_dynamic_features_are_registered_after_initialized` (~:73): both answers have kind `plaintext` and hold the label, the IRI and the description with no `**`, no backtick and no `](`. Fails on `main` before the fix (`markdown`). Repro: `$SP/audit3/repro/b2-T6/formats.mjs`.
- [ ] A client that lists `markdown` first, or lists nothing for hover (the protocol's default), gets today's answer byte for byte: `test/reasoning-hover.test.mjs`, `test/display.test.mjs` and `test/completion-ranking.test.mjs` stay green.
- [ ] Class test: `src/server/tests.rs`, `no_plaintext_answer_holds_markdown`: hover on every token of each fixture under `test/fixtures` in the nine syntaxes and of a query, with the plaintext client: the kind is `plaintext` and the text holds none of a table of Markdown marks. Ten of the answers are compared with literals written by hand.
- [ ] The capability matrix of 08 gains the hover and completion rows. fmt, clippy, lib unit tests.
