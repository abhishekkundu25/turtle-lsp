# 12: Opening or closing a changed buffer is a data change

**What to build:** spec pattern 1 (A8-2). `Workspace::close_doc` and
`open_doc_from` (`src/workspace.rs` ~:424, ~:568-594) set `fx.data` when the
effective RDF text differs from the disk copy or there is no disk copy;
`Server::apply` (`src/server.rs` ~:1393) then runs SHACL and reasoning once;
`reason_on_open_or_close` (~:1149) is skipped when `fx.data` is set; the
SHACL typing timer is cleared as `on_save` does (~:1247); `Spawn::Inline`
keeps the debounced path (`workspace_changed_inline`, ~:1135).

**Blocked by:** none. **Status:** ready-for-agent

Files: `src/workspace.rs` (open and close only), **`src/server.rs`** (the open/close handling only), `src/server/tests.rs`.

- [ ] `src/server/tests.rs` with `threaded()`: open a shape file, edit it, wait past the typing timer, close it: the SHACL generation rises and the other file's results follow the disk; reopen an unsaved buffer: validated at once; one reasoning run, not two.
- [ ] fmt, clippy, lib unit tests, `test/shacl-validate.test.mjs`, `test/reasoning.test.mjs`.
