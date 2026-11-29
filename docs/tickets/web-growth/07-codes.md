# 07: Code pages data and `codeDescription`

**What to build:** spec "Diagnostic code pages" (data and server parts) and stories 49–53. One site base address constant in Rust. Diagnostics carry `codeDescription.href` = base + `codes/<code>/`, set in the one place diagnostics get their code. An examples entry per code under `data/codes/` (input files that trigger it, the fixed input, an explanation, how to turn it off). An engine `codes` op answers each code with its description, its href and its example, for the site build (ticket 09).

**Blocked by:** none. **Status:** ready

- [ ] `test/code-examples.test.mjs`: every code in `turtle-lsp codes --format json` has an entry; each example's input makes `check` report that code; its fixed input does not.
- [ ] `test/code-description.test.mjs` (through `test/lsp-client.mjs`): a published diagnostic's `codeDescription.href` names its code's page.
- [ ] `web/test/engine.test.mjs` is not edited; a new engine test file or a case in `test/code-examples.test.mjs` checks the `codes` op lists every code with its href.
- [ ] fmt, clippy, lib unit tests, doc tests, the two new tests, the CLI tests that read diagnostics JSON.
