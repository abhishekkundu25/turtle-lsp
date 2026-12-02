# Triage: A10 — Web, VS Code, Neovim, and CI

| ID | Verdict | Verified | Corrected Severity | One-line reason | Effort |
| --- | --- | --- | --- | --- | --- |
| A10-1 | MUST | yes | high | Read-only tab keeps the directory handle and lets Save, Search replace, and Diff edit/overwrite disk files. | M |
| A10-2 | MUST | yes | high | In-place Save overwrites disk without checking `f.disk`, clobbering external edits or newer files after reload. | M |
| A10-3 | MUST | yes | high | Handover flushes before locking edits, ignores flush failure, clears dirty paths, and confirms transfer anyway. | M |
| A10-4 | MUST | yes | medium | Same-batch `didChange` advances `Layers` before rename translates `documentChanges`, stamping stale offsets with the new version. | S |
| A10-5 | SHOULD | yes | medium | `store.js` deletes ignore revisions and renames drop sources on conflict; rare with Web Locks, cheap to harden. | M |
| A10-6 | SHOULD | yes | medium | Conflict state resets to clean, and browser-only Save toasts "Kept" without awaiting `ws.flush()` or checking error state. | M |
| A10-7 | SHOULD | yes | low | Direct `engine.call("fix_all")` bypasses `EmbeddedServer` recovery, so a trap/OOM leaves LSP unstarted until reload. | S |
| A10-8 | SHOULD | yes | medium | Replace All uses the 2,000/file (10,000 total) display cap with no truncation notice, leaving matches unreplaced in medium RDF files. | S |
| A10-9 | SHOULD | yes | low | `fetchImport` prepends Turtle's `a` predicate to `.nt` and `.nq` files, adding a syntax error; one-line fix to full `rdf:type` IRI. | S |
| A10-10 | SHOULD | yes | low | `web/app/text.js` indexes LF only while Rust and `lsp-host.js` split on lone CR; very rare input, tiny fix for parity. | S |
| A10-11 | MUST | yes | medium | Every keystroke rescans from line 0 twice on both UI thread and worker; large files lag and multi-edit/replace freezes the tab. | M |
| A10-12 | SHOULD | yes | low | Browser import lacks an aggregate byte cap, Toolbox passes `have: 0`, and `Promise.all` reads all files at once; cheap guardrail fix. | S |
| A10-13 | SHOULD | yes | medium | Shared `pages` concurrency group lets a late older CI run cancel a pending tip deployment, leaving Pages stale until next trigger. | S |
| A10-14 | SHOULD | yes | low | Release stdio probe resolves on any exit code 0 without requiring `initialize`/`shutdown` replies; two-line hardening fix. | S |
| A10-15 | SHOULD | yes | medium | VS Code Web ignores `onDidChangeWorkspaceFolders`, leaving added/removed folders' disk layers, schemes, and `turtle-lsp.json` stale. | M |
| A10-16 | SHOULD | yes | low | `build.lua` omits `turtle-lsp-win32-arm64.zip` despite `release.yml` publishing it and `install.ps1` using it; one-line fix. | S |
| A10-17 | SHOULD | yes | low | `web/build.mjs` and `build.lua` copy from fixed `target/` paths, breaking or copying stale artifacts when `CARGO_TARGET_DIR` is set. | S |
| A10-18 | SKIP | yes | low | Small CI cost (cached build on `main` pushes only); adding a `workflow_run` artifact-download path beside `workflow_dispatch` adds complexity and trust surface, and checking `tip` first (A10-13) already avoids stale builds. | S |

## MUST FIX Details

### A10-1 — Read-only tab can overwrite the owner's disk file
- **Problem:** A second tab labeled read-only still restores `FileSystemDirectoryHandle` entries from IndexedDB and allows `Ctrl+S` / `Save All` (even on clean buffers), Search replacements, and `Compare with Saved` edits to mutate models and overwrite newer disk files saved by the owning tab.
- **Evidence:** `web/app/editor.js:711`, `web/app/editor.js:738`, `web/app/editor.js:1475`, `web/app/diff.js:127`, `web/app/search.js:177`.
- **Fix:** Gate `save()`, `saveAll()`, `discard()`, and Search replacement actions on `writable()`, recheck `!W.readOnly` after awaiting `fileHandle()`, pass `!W.readOnly` for `editable` in `compareWithSaved()`, and close or lock any open diff view in `handOver()`.

### A10-2 — Save silently overwrites external disk edits
- **Problem:** Saving a file in a folder opened in place writes the full Monaco buffer directly without comparing the current disk file against the recorded `f.disk` baseline (or checking whether a new file already exists on disk), silently wiping external edits or newer files after a browser reload restores stale IndexedDB buffers.
- **Evidence:** `web/app/editor.js:114-119`, `web/app/editor.js:695-707`, `web/app/editor.js:721-728`.
- **Fix:** Before `createWritable()`, check whether the target exists when `f.disk === null` and read/compare current disk text against `f.disk` when non-null; on mismatch, prompt with `ask()` to compare, overwrite, or cancel, and skip disk writes when the file is clean and unchanged.

### A10-3 — Workspace handover acknowledges a failed or incomplete save
- **Problem:** When another tab clicks "Edit here instead", the current owner runs `ws.flush()` while editing is still enabled, ignores a `false` return on storage/quota failure, drops any edits made mid-flush because `flush()` only schedules a timer before returning `true`, clears `dirty` in `setReadOnly(true)`, and still posts `"handed-over"`.
- **Evidence:** `web/app/editor.js:1518-1526`, `web/app/workspace-store.js:47-50`, `web/app/workspace-store.js:149-163`, `web/app/workspace-store.js:182-190`.
- **Fix:** Lock `W.readOnly` and the Monaco editors (plus close/lock diff) before flushing, loop `flush()` until no dirty entries remain, and only clear dirty state and post `"handed-over"` when the commit succeeds; on failure, keep an explicit unsaved-error notice offering download/export.

### A10-4 — VS Code Web can accept stale rename offsets as current
- **Problem:** When a worker batch contains a `textDocument/rename` touching RDF/XML (`documentChanges` with server version, on by default) followed by a `textDocument/didChange`, Rust computes edits against the old text while `Layers` advances the client version synchronously before the promise callback runs; `layers.forClient()` then overwrites the server version with the latest client version, defeating VS Code's version check so stale offsets can be applied.
- **Evidence:** `editors/vscode/src/web/handler.ts:231-250`, `editors/vscode/src/web/layers.ts:148-153`, `src/ide/navigation.rs:204-223`, `src/server.rs:835-865`.
- **Fix:** Map each server revision to its client revision (or snapshot client versions when queuing each request in `batch()`) so `layers.versioned()` emits the client version that actually produced the edits, letting VS Code reject superseded edits.

### A10-11 — Late-line edits rescan the document on the UI thread and worker
- **Problem:** Every `textDocument/didChange` runs `track()` synchronously on the UI thread (`LspClient.notify`) and again in the worker (`EmbeddedServer.notify`, plus twice in VS Code Web via `Layers` and `EmbeddedServer`), running `/\r\n?|\n/g` from offset 0 twice per range edit; on large RDF files (50k–100k lines) typing lags and multi-cursor/Replace All edits hit quadratic scans that freeze the tab.
- **Evidence:** `web/app/editor-lsp.js:138-141`, `web/app/lsp-host.js:9-24`, `web/app/lsp-host.js:59-64`, `web/app/lsp-host.js:110-112`, `editors/vscode/src/web/layers.ts:60-63`.
- **Fix:** Remove per-keystroke shadow text copying on the UI thread by reading live Monaco models only on worker crash recovery, and replace full-document regex rescans in `lsp-host.js`'s `track()` with an incremental line-offset index (or cached line starts updated per edit).
