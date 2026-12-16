# 17: Close-out, PR 05

**What to build:** the full validation of the PR, then the documents. Only
this ticket edits them.

- `CHANGELOG.md` under `## Unreleased`: one line per user-visible fix, by
  client (VS Code, VS Code for the Web, Neovim, JetBrains, installers). The
  behaviour changes get their own lines: Neovim gives a file outside any
  project a server of its own (D6(a)) or its parent folder as root; a
  `:saveas` into another project changes the client; `build.lua` refuses a
  server that fails `--version`; the JetBrains plugin no longer changes the
  mode of a file it did not ship; Windows ARM64 gets the published binary in
  Neovim.
- `README.md`: the Neovim section (rootless files, `:saveas`, the limit at
  `plugin/turtle_lsp.lua` ~:35-36 that is gone), the JetBrains test note
  (~:1267) for Windows, the note that Restart Language Server is needed after
  a folder is added in the browser (~:1219-1220), which is no longer true.
  `editors/vscode/README.md` and `docs/specs/web-extension.md` (~:287) where
  they describe the same limits.
- `ARCHITECTURE.md` and `AGENTS.md`: the release-target fixture and its
  parity test in the release section; the `vscode` stand-in and the
  `lifecycle-orders` test in "Build and test"; the `jetbrains-windows` job.
- This README: statuses with commit ids, Departures (with the recorded
  controls of ticket 07 and the answer to open choice 05-C), Follow-ups, the
  validation table. The spec: status, the decisions as decided.

**Blocked by:** 01 to 16. **Status:** done. **Size:** documents only.

Files: `CHANGELOG.md`, `README.md`, `editors/vscode/README.md`, `docs/specs/web-extension.md`, `ARCHITECTURE.md`, `AGENTS.md`, `docs/specs/audit-fix-05-clients-and-installers.md`, this README.

- [ ] Every suite in AGENTS.md green, each local run under 120 s, nothing else running: the Node tests (with `nvim.test.mjs` on Neovim 0.12.6 and 0.11.7, `nvim-plugin.test.mjs`, `install.test.mjs`, `release-targets.test.mjs`), the VS Code tests (Node, real editor and web), and in CI the `jetbrains` and `jetbrains-windows` jobs and the three Node jobs (Linux, macOS, Windows).
- [ ] Resource check after the suites: no `turtle-lsp`, `nvim` or VS Code test process is left running, and no test wrote outside its temp folder ("no turtle-lsp installed by these tests is left running", `test/nvim-plugin.test.mjs` ~:324, stays the last test of its file).
- [ ] The coverage script in this README's Coverage section rerun: 25 of 25.
- [ ] The test counts recorded here.
