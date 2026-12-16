# 06: The browser reads `turtle-lsp.json` with the server's own reader

**What to build:** in VS Code for the Web the extension reads
`turtle-lsp.json` itself and re-implements the server's settings reader in
TypeScript: `FILE_LIMITS` (`editors/vscode/src/client.ts` ~:191-197),
`settingsFile` (~:199-241) and `layered` (~:243-257). The copy has drifted.

- `B2/T8/b2-T8-11`: `settingsFile` assigns each leaf with `put` (~:216,
  ~:259-268), so `{"lint":{"ignore":["unused-prefix"]},"lint.ignore":["duplicate-label"]}`
  keeps one list; the server's `apply_at` adds them (`src/settings.rs`
  ~:363-365).
- `B2/T8/b2-T8-6`: each watcher event starts its own `load()`
  (`editors/vscode/src/web/extension.ts` ~:117-140) and assigns when it
  ends, also on a read error; two quick saves can leave the older file in
  force. Reloads go through one promise chain, as `enqueue` in
  `editors/vscode/src/web/files.ts` (~:50) does. The queue is a small
  function with an injected reader in a module that does not import
  `vscode` (`client.ts`), so a plain Node test can drive it; no test in the
  repository can load `web/extension.ts` today.

**Open choice 04-B (not one of D1 to D8).** Recommended: delete the copy.
The embedded server gets the file as its file layer: a new
`Layers::set_file(Option<Value>)` beside `reload_file`
(`src/server/layers.rs` ~:113-119), reached through a new
`Embedded::set_settings_file` (`src/server/embedded.rs`; `Embedded` is
public, so the method joins the "Public interface" doctest in `src/lib.rs`)
and one export in `web/engine/src/api.rs`. The web extension sends the
parsed file to its worker, which calls it; `settingsFile`, `FILE_LIMITS`
and the file half of `layered` are deleted, and `settingsFor`
(`editors/vscode/src/activate.ts` ~:49-59) sends only the user's values.
The browser then has the same limits, merges and warnings as the desktop.
The smaller option is a four-line union in `settingsFile` and keeps two
readers; take it only if the maintainer wants no engine change in this PR
(then the class test below is cut to the keys the copy handles, and the
deletion is a follow-up).

**Blocked by:** 03 (lock only: `src/server/layers.rs`), 04 (the file-layer
rule for `0`, which the differential test reads); `audit-fix-02/08-host-recovery` (PR 02
leaves `handler.ts` and `EmbeddedServer` with one recovery path: the worker
side of the new call is written against the file as PR 02 leaves it).
`audit-fix-02/13-worker-host` is optional in PR 02: if it was built, the
notification is one of the items the VS Code caller keeps beside
`WorkerHost`; if it was cut, it goes in `handler.ts`'s own loop. **Status:** done (e9a5998f, c468c675). **Size:** M (about 120 lines added in Rust, the
engine and the worker; about 60 lines of TypeScript deleted).

Files: `src/server/layers.rs` (`set_file`), `src/server/embedded.rs`, `src/server.rs` (`reload_settings_file` ~:1328-1335: shared tail only), `src/lib.rs` (the doctest list), `web/engine/src/api.rs`, `editors/vscode/src/web/handler.ts` (one notification), `editors/vscode/src/web/extension.ts` (`settingsFileLayer` ~:85-147), `editors/vscode/src/client.ts` (~:191-257), `editors/vscode/src/activate.ts` (~:24-29, ~:49-59), `editors/vscode/test/configuration.test.mjs`, `web/test/engine.test.mjs`, `tests/server_lifecycle.rs`.

- [ ] Red first, `B2/T8/b2-T8-11`: `web/test/engine.test.mjs` (the built engine), "nested and dotted lint lists in a settings file are both in force": with `{"lint":{"ignore":["unused-prefix"]},"lint.ignore":["duplicate-label"]}` set as the file, neither code is reported for a document that has both faults. Fails on `main` before the fix (the browser path keeps one list). Repro: `$SP/audit3/repro/b2-T8/settings.mjs`.
- [ ] Red first, `B2/T8/b2-T8-6`: `editors/vscode/test/configuration.test.mjs`, "two quick saves of turtle-lsp.json leave the newer one in force, and a failed read keeps the last good file", beside "a settings file's keys, nested, dotted or under turtle, come out nested" (~:24), with an injected reader whose second read ends first. Fails on `main` before the fix (`sent: 100,80`). Repro: `$SP/audit3/repro/b2-T8/lifecycle.mjs`.
- [ ] `tests/server_lifecycle.rs`, `an_embedded_server_layers_a_settings_file_under_the_client_section`, beside `settings_layer_in_order_and_the_client_section_has_the_last_word` (~:293).
- [ ] Class test (root-cause plan, CI gap 8): `tests/server_lifecycle.rs`, `an_embedded_settings_file_reads_as_the_file_on_disk_does`: for a table of files (each key of the schema nested, dotted and under `turtle`; limits at 0, over the maximum and negative; lists in both forms; an invalid file), an embedded server given the file and a threaded server with the same file on disk give the same diagnostics on one probe workspace, the same formatted text and the same warning messages. The probe is built so that each setting changes something a client sees.
- [ ] `editors/vscode/test/configuration.test.mjs` (plain Node; the function is in `client.ts`, which does not import `vscode`), "the settings file is prepared for the engine without reading a key": for a table of files, the function that turns the file's text into the notification's payload returns the parsed JSON unchanged, and `null` for text that is not JSON.
- [ ] The tests of `configuration.test.mjs` that only pinned `settingsFile` and `layered` are deleted with them; the ones on `settingsFrom` stay.
- [ ] `cargo test --release --locked --doc`; `node web/build.mjs`; `(cd editors/vscode && timeout 120 node --test test/*.test.mjs)`; `(cd editors/vscode && npm run build && timeout 120 npm run test:web)`.
