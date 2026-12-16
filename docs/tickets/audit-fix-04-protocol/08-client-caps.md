# 08: The client's capabilities are read once, into one value

**What to build:** `Server::configure` (`src/server.rs` ~:239-348) reads
about a dozen client capabilities into loose `Server` fields
(`watch_dynamic`, `dynamic`, `resolve_edits`, `snippets`,
`change_annotations`, ~:179-190) and into the constructors of five state
groups (~:377-417). Five capabilities that the answers depend on are never
read. This ticket adds the value the next three tickets extend, and fixes
the two code-action findings with it.

- New state group `src/server/caps.rs`: `ClientCaps`, built once by
  `ClientCaps::of(&InitializeParams, &raw)` at the top of `configure`. The
  loose fields `resolve_edits`, `snippets` and `change_annotations` move
  into it (their readers are `session()`, ~:1625-1635). What the other state
  groups take in their constructors stays where it is.
- `B2/T6/b2-T6-5`: lazy code actions ("Shorten all IRIs",
  `src/features/refactor.rs` ~:105-131; the SPARQL twin,
  `src/sparql/features/actions.rs` ~:201) need the client to send `data`
  back (`resolve_code_action`, `src/ide/edit.rs` ~:96-105), but only
  `resolveSupport` is tested (~:334-340). `resolve_edits` is true only with
  `codeAction.dataSupport` too; else the edit is computed at once.
- `B2/T6/b2-T6-4`: a client without `codeActionLiteralSupport` can run
  commands only, and gets `CodeAction` literals. **Open choice 04-C:**
  recommended: for such a client the server advertises no code action
  provider (`capabilities()`, ~:576-577), registers none dynamically
  (`Dynamic`, `src/server/registrations.rs` ~:161-195) and answers the
  request with an empty list (~:1769-1772). Delivering each action as a
  command with `workspace/applyEdit` is a feature; it is a follow-up.

**Blocked by:** none. **Status:** done (f8cd0ffd, 99fa67c7, 39729658). **Size:** S to M (about 80 lines,
half of them moved).

Files: `src/server/caps.rs` (new), `src/server.rs` (one `mod` line ~:72-85, fields ~:179-190, `configure` ~:239-348 and ~:377-417, `capabilities` ~:576-577, `session` ~:1625-1635, the `CodeActionRequest` arm ~:1769-1772), `src/server/registrations.rs` (~:161-195), `src/server/tests.rs`.

- [ ] Red first, `B2/T6/b2-T6-5`: `src/server/tests.rs` (`Embedded::start` with the capability JSON, then `ask`, ~:15-48), `a_client_that_does_not_return_data_gets_the_edit_at_once`, beside `embedded_dynamic_features_are_registered_after_initialized` (~:73): `resolveSupport.properties: ["edit"]`, `dataSupport: false`: "Shorten all IRIs" carries its `edit`. Fails on `main` before the fix. Repro: `$SP/audit3/repro/b2-T6/formats.mjs`.
- [ ] Red first, `B2/T6/b2-T6-4`: the same file, `a_client_without_code_action_literals_is_offered_no_code_actions`: the `initialize` result has no `codeActionProvider`, nothing is registered for it, and the request answers `[]`. Fails on `main` before the fix.
- [ ] `src/server/registrations.rs` tests: `each_feature_registers_only_when_the_client_opts_in_and_registers_it` (~:257) gains the literal-support row.
- [ ] Class test (the capability matrix; 09, 10 and 11 each add their rows): `src/server/tests.rs`, `every_answer_fits_what_the_client_said_it_accepts`: a table of capability sets (nothing; each capability alone; all) by request (code action, code action resolve, document symbol, hover, completion resolve), with one check per cell written by hand: the response uses only shapes the client declared.
- [ ] No behaviour changes for a client that declares everything: `test/refactor.test.mjs` ("shorten all is resolved lazily through codeAction/resolve", ~:166) and `test/sparql-actions.test.mjs` stay green. fmt, clippy, lib unit tests.
