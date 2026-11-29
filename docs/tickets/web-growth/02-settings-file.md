# 02: Browser reads `turtle-lsp.json`

**What to build:** spec "`turtle-lsp.json` in the browser" and stories 73–77. The browser server takes the settings file from the open document `turtle-lsp.json` at the workspace top; its open, change, save and close go through the same relayer-and-commit as a change on disk, with the same warning for an invalid file and the same layer order (file, then editor settings). The Editor imports and shows `turtle-lsp.json`; other `.json` files stay out. The native server's disk path is unchanged.

**Blocked by:** none. **Status:** ready

- [ ] A unit test on the browser server: opening a `turtle-lsp.json` document that turns on an opt-in lint republishes diagnostics with it; editing it off removes them; an invalid file gives the warning; an editor setting overrides the file.
- [ ] `web/test/editor-settings.test.mjs`: importing a workspace with `turtle-lsp.json` shows the opt-in lint's problem; saving it with the lint off removes it; the settings panel wins.
- [ ] `web/test/app-modules.test.mjs`: the import filter takes `turtle-lsp.json` and refuses `other.json`.
- [ ] fmt, clippy, lib unit tests, the LSP and settings node tests that touch settings layers, `web/test/editor-settings.test.mjs`.
