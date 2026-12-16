# 03: The newest thing the client said about its settings wins

**What to build:** two findings in how the client's `turtle` section is
taken (`src/server/layers.rs`: `set_config` ~:101-111, `request_config` and
`config_answered` ~:121-144; `src/server.rs`: the `Message::Response` arm
~:1004-1013, `DidChangeConfiguration` ~:1092-1099).

- `A1/S10/S10-3` (dup `A1/A5/A5-3`): a pushed section replaces `config` but
  leaves `config_request` pending, so the answer to an older
  `workspace/configuration` request overwrites the newer push. A push
  forgets the pending request (one line in `set_config`).
- `B1/S10/S10b-7`: `set_config` reads `null` as "nothing was sent" (~:104-107).
  That is right for a `didChangeConfiguration` with no `turtle` key, and
  wrong for the answer to the server's own request: a client that has no
  `turtle` section any more keeps the previous one. An answered `null` item
  clears the configuration layer only (`config`), and the settings are
  layered again. It must not go through `set_config` as `{}`: that also drops
  `init_options` (~:108), against the unit case "No section: the client
  keeps what it sent" (~:226-233). Give `Layers` one entry for answers
  (`answered(id, item)`), so the rule sits beside the push rule and is
  tested there.

The plan's three-state layer (`Absent | Cleared | Present`) and numbered
requests are not needed for these two; they are logged as a follow-up.

**Blocked by:** none. **Status:** done (5119d944). **Size:** S (about 15 lines).

Files: `src/server/layers.rs` (~:101-144, tests ~:192-309), `src/server.rs` (the `Response` arm ~:1004-1013 only), `tests/server_lifecycle.rs`.

- [ ] Red first, `A1/S10/S10-3`: `tests/server_lifecycle.rs` (through `Embedded`, `capabilities.workspace.configuration: true`, a hand-built response), `a_late_configuration_answer_does_not_undo_a_newer_push`, beside `settings_layer_in_order_and_the_client_section_has_the_last_word` (~:293). Fails on `main` before the fix. Repro: `$SP/audit2/repro/fable-S10/t4.mjs`, `$SP/audit2/repro/astra-A5/config.mjs`.
- [ ] Red first, `B1/S10/S10b-7`: the same file, `a_null_configuration_answer_clears_the_section`: `lint.ignore: ["shacl-violation"]` answered, then `null` answered: the violation shows again. Fails on `main` before the fix. Repro: `$SP/audit3/repro/b1-S10/N7/settings.mjs`.
- [ ] Class test: `src/server/layers.rs` tests, `the_last_word_of_the_client_wins_in_every_order`, beside `the_configuration_request_is_sent_only_to_a_client_that_answers_it` (~:290): a table of event orders (push a section; push with no `turtle` key; request; answer a section; answer `null`; answer an old request; an error answer) with the final settings written by hand for each row.
- [ ] `timeout 120 node --test --test-timeout=30000 test/protocol.test.mjs test/settings-file.test.mjs`. fmt, clippy, lib unit tests.
