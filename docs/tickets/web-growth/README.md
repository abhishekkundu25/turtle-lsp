# Tickets: web build, find it, use it, come back

Spec: [docs/specs/web-growth.md](../../specs/web-growth.md).
Branch: `feat/web-growth`.

| # | Ticket | Status | Blocked by | Files |
|---|---|---|---|---|
| 01 | [Engine: query export formats](01-engine-export.md) | ready | — | **`web/engine/src/api.rs`** (`query` fn only), `src/query/render.rs` (visibility), **`src/lib.rs`** (public-interface lines under `query`), **`web/test/engine.test.mjs`** (new tests at the end) |
| 02 | [Browser reads `turtle-lsp.json`](02-settings-file.md) | ready | — | `src/server/embedded.rs`, `src/server/layers.rs`, `src/settings.rs` if needed, `web/app/files.js`, `web/app/lsp-worker.js` if needed, `web/test/editor-settings.test.mjs`, `web/test/app-modules.test.mjs` |
| 03 | [Sample workspace folder](03-sample-workspace.md) | ready | — | `samples/workspace/**` (new), `web/app/samples.js`, **`web/build.mjs`** (one sample-generation function and its call), `.gitignore` (one line), `test/sample.test.mjs` (new), `web/test/editor-startup.test.mjs` only if the sample's startup state changes |
| 04 | [Editor: "▶ Run query" lens](04-run-query-lens.md) | ready | — | `web/app/editor-lsp.js` (code lens provider), **`web/app/editor.js`** (one command registration beside the query pane), **`web/test/editor-query.test.mjs`** (one new test at the end) |
| 05 | [Toolbox: sample removal, Run SPARQL, export](05-toolbox.md) | ready | 01, 03 | **`web/app/app.js`**, **`web/app/toolbox.html`**, `web/app/style.css`, `web/app/worker.js`, **`web/test/browser.test.mjs`** |
| 06 | [Editor: sample removal, confirmation, phone dialog](06-editor-workspace.md) | ready | 03, 04 | **`web/app/editor.js`**, **`web/app/index.html`** (dialogs only), `web/app/editor.css`, `web/app/workspace-store.js`, `web/test/editor-workspace.test.mjs` |
| 07 | [Code pages data and `codeDescription`](07-codes.md) | ready | — | `src/diagnose.rs`, `src/cli/output.rs` or `src/cli/codes.rs` (a public accessor), **`src/lib.rs`** (public-interface lines under `cli`/`diagnose`), **`web/engine/src/api.rs`** (a new `codes` arm and fn only), `data/codes/**` (new), `test/code-examples.test.mjs` (new), `test/code-description.test.mjs` (new) |
| 08 | [Editor: query results export](08-editor-export.md) | ready | 01, 04 | `web/app/query-pane.js`, `web/app/query.css`, **`web/test/editor-query.test.mjs`** (new tests at the end) |
| 09 | [Generated pages: tools and codes](09-site.md) | ready | 03, 05, 06, 07 | `web/site/**` (new), **`web/build.mjs`** (one call), **`web/app/index.html`** (head and phone card), **`web/app/toolbox.html`** (head), **`web/app/app.js`** (preselected tool only), `.github/workflows/pages.yml` if needed, `web/test/site.test.mjs` (new), `web/test/csp.test.mjs`, **`web/test/browser.test.mjs`** (the phone-redirect test) |
| 10 | Close-out: docs, full validation, review | ready | all | `README.md`, `CHANGELOG.md`, `ARCHITECTURE.md`, this README, the spec's status |

Lock files are in **bold**. How their edits stay apart:

- `web/engine/src/api.rs`: 01 edits the body of `query`; 07 adds one `"codes"` arm in `handle` and a new fn at the end.
- `src/lib.rs`: each slice adds its own lines in the alphabetical public-interface list (01 under `query::render`, 07 under `cli` or `diagnose`).
- `web/build.mjs`: 03 adds a sample function and its call; 09 (a later wave) adds one call to the site generator.
- `web/app/editor.js`: 04 adds one command registration; 06 (a later wave) owns the rest.
- `web/test/editor-query.test.mjs`: 04 and 08 each append tests at the end, in different waves.
- `web/app/app.js`, `toolbox.html`, `index.html`, `browser.test.mjs`: 05 and 06 first; 09 in the last wave.

## Waves

1. **01, 02, 03, 04, 07** together.
2. **05** (after 01, 03), **06** (after 03, 04), **08** (after 01, 04), each as soon as its blockers land.
3. **09** (after 03, 05, 06, 07).
4. **10**, then the external review, its vetted fixes, and the PR.

## Departures

- The spec's PR order put the sample folder before sample removal so the sample-file marking is built once. The marking depends only on the sample list the pages import, not on how it is produced, so 05 and 06 wait for 03 only to pick up its sample list.
