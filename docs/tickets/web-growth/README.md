# Tickets: web build, find it, use it, come back

Spec: [docs/specs/web-growth.md](../../specs/web-growth.md).
Branch: `feat/web-growth`.

| # | Ticket | Status | Blocked by | Files |
|---|---|---|---|---|
| 01 | [Engine: query export formats](01-engine-export.md) | done (a8a52a8c) | — | **`web/engine/src/api.rs`** (`query` fn only), `src/query/render.rs` (visibility), **`src/lib.rs`** (public-interface lines under `query`), **`web/test/engine.test.mjs`** (new tests at the end) |
| 02 | [Browser reads `turtle-lsp.json`](02-settings-file.md) | done (a949eb2b, 02b) | — | `src/server/embedded.rs`, `src/server/layers.rs`, `src/settings.rs` if needed, `web/app/files.js`, `web/app/lsp-worker.js` if needed, `web/test/editor-settings.test.mjs`, `web/test/app-modules.test.mjs` |
| 03 | [Sample workspace folder](03-sample-workspace.md) | done (7c8e5ac9) | — | `samples/workspace/**` (new), `web/app/samples.js`, **`web/build.mjs`** (one sample-generation function and its call), `.gitignore` (one line), `test/sample.test.mjs` (new), `web/test/editor-startup.test.mjs` only if the sample's startup state changes |
| 04 | [Editor: "▶ Run query" lens](04-run-query-lens.md) | done (2c7438ef) | — | `web/app/editor-lsp.js` (code lens provider), **`web/app/editor.js`** (one command registration beside the query pane), **`web/test/editor-query.test.mjs`** (one new test at the end) |
| 02b | Editor half of 02: root URI, warning toast, JSON language, nested `turtle-lsp.json` never analysed as RDF | done (f1a17c14) | 02 | `src/server.rs` and the kind routing it needs, `web/app/lsp-worker.js`, `web/app/editor-lsp.js` (`languageOf`, notifications), **`web/app/editor.js`** (`startServer` and the notification hook only), `web/app/samples.js` (the `WORKSPACE` filter), **`web/test/editor-settings.test.mjs`** (promote the `todo`) |
| 05 | [Toolbox: sample removal, Run SPARQL, export](05-toolbox.md) | done (e577a671) | 01, 03 | **`web/app/app.js`**, **`web/app/toolbox.html`**, `web/app/style.css`, `web/app/worker.js`, **`web/test/browser.test.mjs`** |
| 06 | [Editor: sample removal, confirmation, phone dialog](06-editor-workspace.md) | done (e5f2cd48) | 03, 04 | **`web/app/editor.js`**, **`web/app/index.html`** (dialogs only), `web/app/editor.css`, `web/app/workspace-store.js`, `web/test/editor-workspace.test.mjs` |
| 07 | [Code pages data and `codeDescription`](07-codes.md) | done (3f3b51ba) | — | `src/diagnose.rs`, `src/cli/output.rs` or `src/cli/codes.rs` (a public accessor), **`src/lib.rs`** (public-interface lines under `cli`/`diagnose`), **`web/engine/src/api.rs`** (a new `codes` arm and fn only), `data/codes/**` (new), `test/code-examples.test.mjs` (new), `test/code-description.test.mjs` (new) |
| 08 | [Editor: query results export](08-editor-export.md) | done (950e9e79) | 01, 04 | `web/app/query-pane.js`, `web/app/query.css`, **`web/test/editor-query.test.mjs`** (new tests at the end) |
| 09 | [Generated pages: tools and codes](09-site.md) | done (1faf3b1b) | 03, 05, 06, 07 | `web/site/**` (new), **`web/build.mjs`** (one call), **`web/app/index.html`** (head and phone card), **`web/app/toolbox.html`** (head), **`web/app/app.js`** (preselected tool only), `.github/workflows/pages.yml` if needed, `web/test/site.test.mjs` (new), `web/test/csp.test.mjs`, **`web/test/browser.test.mjs`** (the phone-redirect test) |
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
- 01: the export is cut at the query's row limit (`maxRows`), so it equals the CLI's output only under the limit. The fit rules (which format suits which answer) are in the CLI and in the engine; one shared function is a follow-up.
- 02: the settings document takes effect on open, save and close, not on each change, so a half-typed file does not warn on every keystroke. The Editor half needed files other slices owned, so it became 02b.
- 03: `ontology/legacy.rdf` imports `ontology/core.ttl` (the spec had the reverse), so the Toolbox sets that hold `core.ttl` alone show no unresolved import. An import between workspace files resolves in the browser when the target declares the ontology IRI; the browser never reads `catalog-v001.xml`. The sample added `.owl`, `.turtle`, `queries/friends.rq` and `queries/add-carol.ru` beyond the spec's table, and the SHACL-SPARQL mistake is in `data/people.nt`.
- 03: `queries/per-year.rq` (GRAPH) is removed: the query engine has no named graphs, so it gave no rows. Story 62's GRAPH query is out until it does.
- 07: the code table moved from `cli` to `diagnose::codes` (the browser engine has no `cli`); `diagnose` is public. CLI JSON and SARIF output are unchanged. The `shacl-missing-path` description was wrong and is fixed. `internal-error` has no example (only a panic reports it). Four examples (`io`, `encoding`, `import-truncated`, `unresolved-import`) give a different result in the browser engine than in `check`; 09 leaves out their "Try it" or gives them browser examples. `shacl-sparql-timeout`'s example runs 10 s, so its page gets no "Try it".
- Wave 1 merged: engine 3,778,450 bytes gzipped (budget 3,800,000; base 3,753,024): +4.2 KB from 01, +9.5 KB from 07, the rest from 02.
- 05: the run worker is a new module (`web/app/query-run.js`), partly a copy of the Editor's query pane; moving the pane onto it is a follow-up. A run's export runs the query again (the engine takes one format per request). The run worker downloads the engine at the first Run, and again after a Cancel or a time-limit stop. The Toolbox's time limit is a fixed 30 s.
- 06: the origin has three values, `sample`, `edited` and `own`, so Remove Sample Files can name the edited sample files after a reload. Remove All and Reset ask only when a file exists only in this browser; nothing to lose, no question. Replace / Keep both is a toast after the import (the files are in at once, so ignoring it keeps both), not a modal before it.
- 08: Copy is a menu of formats in the Editor; the Toolbox's Copy copies TSV (SELECT), SPARQL JSON (ASK) or Turtle. Both download SPARQL JSON as `.json`, as VS Code does.
- 02b: the Editor sends `didSave` after an import replaces an open file, so a replaced `turtle-lsp.json` (and SHACL on a replaced data file) applies at once. A `turtle-lsp.json` at any depth is settings, never analysed as RDF, in both servers. The sample's `turtle-lsp.json` now reaches the Editor, so two `editor.test.mjs` checks that import an ontology filter out its opt-in lint; the status bar names `turtle-lsp.json` "JSON".
- Review fixes: a `query` run answers `export`, now a list of formats, from the same run, so Copy and Download in the Editor and the Toolbox give the answer shown and no longer run the query again (05's note no longer holds). The browser engine (`batch`) never reads a `turtle-lsp.json` as RDF and layers the project's under the request's settings, so Run Query and Fix All in the Editor follow it (they read the buffer; the server reads the file on save). The Settings page sends only the values set. When every open document is in one folder at the top, that folder's `turtle-lsp.json` is the settings, in the browser's server and engine; the native server is unchanged. The "▶ Run query" lens shows only in `.rq` and `.sparql` files in the Editor, where Run runs.
- 09: the Toolbox analyses a code's example with the example's own `turtle-lsp.json` (only for `?code=`, shown in a note), so the 8 opt-in lints and `shacl-skipped` get "Try it". The site address is written in `index.html` and `toolbox.html` too (a test checks it equals the engine's). `robots.txt` lands under `/turtle-lsp/`, where crawlers do not read it until the site has its own domain; submit the sitemap in Search Console.

## External review (Astra 6.2, max effort, at cdd00268)

Each claim was vetted before any fix: a test that failed on the old code, or a code trace. 15 claims; 14 confirmed and fixed, 1 confirmed and left.

| # | Claim | Verdict | Outcome |
|---|---|---|---|
| 1 | "Export as zip first" removes before the user can save | confirmed | fixed: the dialog asks again after the export |
| 2 | a stale tab deletes a newer revision | confirmed, only without Web Locks | not fixed: rare (every current browser has Web Locks; with them the second tab is read-only) |
| 3 | a slow "Try it" example replaces new input | confirmed | fixed: the example is dropped, with a notice |
| 4 | Remove All removes files it did not count | confirmed | fixed: it counts again after the confirmation |
| 5 | Run Query and Fix All ignore the project file | confirmed | fixed in `batch` |
| 6 | an untouched Settings page overrides the file | confirmed | fixed: the page sends only set values |
| 7 | an imported project folder's settings are skipped | confirmed | fixed: one top folder's `turtle-lsp.json` is the settings (browser only) |
| 8 | a settings file adds triples to queries | confirmed | fixed in `batch` |
| 9 | an export runs the query again | confirmed | fixed: all formats from the shown run |
| 10 | an answer outlives its file | confirmed | fixed: removing a query drops its answer |
| 11 | Undo loses a file's disk state | confirmed (any Delete in a folder opened in place) | fixed |
| 12 | code links do not reach the browser | confirmed | fixed: markers and Problems link to the code page |
| 13 | a Run query lens that cannot run | confirmed | fixed: the lens shows only where Run runs |
| 14 | Save All leaves `turtle-lsp.json` unapplied | confirmed | fixed |
| 15 | a quadratic scan on each keystroke | confirmed (1.2 ms at 1,000 files) | fixed: a map (0.2 ms) |
