The browser and desktop clients share the Rust analysis engine, and the browser clients also share the LSP host. The release workflow pins its actions, tests packaged binaries, and gives only the Marketplace publish job access to the publish secret. The most serious defects are in the transitions between copies of a document. A tab can overwrite newer disk text, a failed handover can discard pending changes, and a stale rename can reach VS Code with a current version number. This assessment is based on static inspection of commit `e45b2821`.

### A10-1 — A read-only tab can overwrite the owner's disk file

**Bug · high severity · high confidence · Effort M**  
**Location** `web/app/editor.js:711`, `web/app/editor.js:1066`, `web/app/editor.js:1475`, `web/app/editor.js:1521`, `web/app/diff.js:127`, `web/app/search.js:177`

**Problem and evidence.** Both tabs recover the directory handle. Open an in-place folder in tab A, open tab B read-only, then change and save a file in A. Pressing Save in B writes B's old snapshot through the same handle when permission is available. Save does not check ownership or even require a dirty model. Search replacement and Compare with Saved can also change the live model in B despite the main editor's read-only setting.

**Suggested fix.** Enforce ownership at the disk-write and model-mutation entry points, including search and diff. Recheck it after asynchronous permission requests. Cover the two-tab save with a shared test directory handle.

### A10-2 — Save silently overwrites external disk edits

**Bug · high severity · high confidence · Effort M**  
**Location** `web/app/editor.js:115`, `web/app/editor.js:695`, `web/app/editor.js:722`

**Problem and evidence.** Open a folder in place, edit a file in the browser, then save a different change from a native editor. Browser Save writes its entire buffer without comparing the current file to the disk baseline it already holds. The native edit disappears. This also affects a newly created browser file when another program creates the same path before the first save.

**Suggested fix.** Compare the current disk contents or a reliable revision with the baseline before replacement. On a mismatch, keep the buffer and let the user compare the versions or explicitly overwrite.

### A10-3 — A workspace handover acknowledges a failed or incomplete save

**Bug · high severity · high confidence · Effort M**  
**Location** `web/app/editor.js:1502`, `web/app/editor.js:1518`, `web/app/workspace-store.js:48`, `web/app/workspace-store.js:149`, `web/app/workspace-store.js:182`

**Problem and evidence.** With a browser-only edit pending, request ownership from a second tab while IndexedDB is over quota. The failed flush restores the dirty paths and returns false. Handover ignores that return, clears the paths in setReadOnly, and acknowledges the transfer. The second tab reloads the old text. The same loss can occur on a successful but slow write if the first tab accepts another edit after the flush takes its snapshot. Closing the first tab loses the only copy of those edits.

**Suggested fix.** Freeze editing before the final flush, drain all pending writes, and acknowledge only a successful commit. Distinguish an explicit save failure from an unresponsive owner so a refused transfer can offer recovery or export.

### A10-4 — VS Code Web can accept stale rename offsets as current

**Bug · high severity · high confidence · Effort M**  
**Location** `editors/vscode/src/web/handler.ts:231`, `editors/vscode/src/web/handler.ts:244`, `editors/vscode/src/web/layers.ts:148`, `src/ide/navigation.rs:204`, `src/server.rs:835`

**Problem and evidence.** Suppose one worker batch contains an RDF/XML rename request followed by a change that inserts text above a rename target. Rust processes the rename first and returns offsets and a document version for the old text. The JS layer has processed the later notification by the time its promise callback translates the result. It replaces the returned version with the latest client version regardless of the supplied server version. The client version check can therefore admit an edit at the old offsets.

**Suggested fix.** Translate the specific returned server revision to its corresponding client revision, or reject an edit whose revision has been superseded. Test a rename followed by a didChange in one batch.

### A10-5 — A stale tab can delete a newer IndexedDB revision

**Bug · high severity · high confidence · Effort M**  
**Location** `web/app/workspace-store.js:24`, `web/app/workspace-store.js:143`, `web/app/store.js:91`, `web/app/store.js:99`

**Problem and evidence.** When Web Locks are unavailable, both tabs can write. Let both load revision 1 of a file, let A commit revision 2, then delete or rename the old copy in B. Writes check revisions, but the delete contains only a path. B removes revision 2. A rename can also remove its source even if the transaction detects a conflict at the destination.

**Suggested fix.** Send expected revisions for deletes. Check both sides of a move in the same transaction before changing either record, and retain any conflicting versions for resolution.

### A10-6 — Conflicting edits acquire a clean status without being saved

**Bug · medium severity · high confidence · Effort M**  
**Location** `web/app/store.js:94`, `web/app/store.js:101`, `web/app/workspace-store.js:133`, `web/app/workspace-store.js:149`, `web/app/editor.js:84`, `web/app/editor.js:716`

**Problem and evidence.** If two writers update the same file, IndexedDB skips the stale put and returns success with a conflict list. The caller clears the dirty path, shows a temporary toast, and sets the workspace to clean. Later edits still use the stale revision and conflict again. Browser-only Save also reports success without checking or flushing storage. A user can close the tab after seeing “Kept in this browser” and lose the local text.

**Suggested fix.** Keep a persistent unsaved/conflict state until the user reloads, merges, or saves a separate copy. Make explicit Save await the actual persistence result.

### A10-7 — A Fix All trap disables the running language server

**Bug · medium severity · high confidence · Effort S**  
**Location** `web/app/lsp-worker.js:111`, `web/app/engine.js:52`, `web/app/lsp-host.js:172`, `web/engine/src/api.rs:55`, `web/engine/src/api.rs:81`

**Problem and evidence.** Fix All uses the same Wasm instance as the LSP session but calls the engine directly. If that call traps, the engine creates a fresh instance and rejects Fix All. The host misses the restart, so the next LSP request reaches an instance whose SERVER is empty. The resulting ordinary error does not trigger replay. Diagnostics and requests can stay broken until reload.

**Suggested fix.** Route out-of-band calls through the same crash recovery, or run batch fixes in a separate instance. Inject a failed Fix All followed by a hover on an already-open file.

### A10-8 — Replace All silently leaves matches unchanged

**Bug · medium severity · high confidence · Effort S**  
**Location** `web/app/search.js:9`, `web/app/search.js:87`, `web/app/search.js:121`, `web/app/search.js:185`

**Problem and evidence.** In a file with 2,001 occurrences of a term, the results contain at most 2,000. Replace All uses that display list as its edit list and reports 2,000 replacements. One occurrence survives. The workspace-wide display limit can also leave entire files untouched.

**Suggested fix.** Keep the cap for display. Compute replacements across the requested scope in batches, or explicitly label and confirm a partial operation.

### A10-9 — Fetch Import introduces a syntax error into valid NT and NQ files

**Bug · medium severity · high confidence · Effort S**  
**Location** `web/app/editor.js:793`, `web/app/editor.js:825`, `web/app/editor.js:827`, `src/syntax/parser.rs:461`

**Problem and evidence.** Fetch a valid N-Triples or N-Quads ontology. The editor keeps that format's extension, then inserts an ontology declaration with Turtle's abbreviated predicate `a`. Both line formats require a full predicate IRI, so the generated file gains a diagnostic on a line the editor added.

**Suggested fix.** Use the full RDF type IRI in the generated declaration for all four formats.

### A10-10 — Toolbox quick fixes address the wrong text after a lone CR

**Bug · medium severity · high confidence · Effort S**  
**Location** `web/app/text.js:5`, `web/app/text.js:12`, `web/app/text.js:39`, `web/app/app.js:595`, `src/analysis.rs:1299`

**Problem and evidence.** Import a CR-only document with a quick fix on its second line. The engine counts the CR as a line break. The toolbox indexes LF only, so both endpoints on the second line fall back to the end of the file. A replacement can append its new text and leave the original error in place. A mixed-ending document can instead modify another line.

**Suggested fix.** Use the engine's LF, CRLF, and CR rules for line indexing, line slicing, and textarea selection offsets.

### A10-11 — Late-line edits rescan the document on the UI thread and worker

**Performance · medium severity · high confidence · Effort M**  
**Location** `web/app/editor-lsp.js:138`, `web/app/lsp-host.js:9`, `web/app/lsp-host.js:18`, `web/app/lsp-host.js:62`, `web/app/lsp-host.js:110`

**Problem and evidence.** Every range update maintains a crash-recovery text copy on the page and another in the worker. Each copy locates both range endpoints by scanning line breaks from the start. A one-character insertion on line 100,000 therefore takes roughly 400,000 successful newline matches across both copies, about half on the UI thread, before counting engine analysis. Multi-cursor edits multiply that work.

**Suggested fix.** Read open Monaco models on worker recovery, and use an indexed text representation for any recovery copy updated on every keystroke.

### A10-12 — Import limits still admit almost 10 GiB at once

**Performance · medium severity · high confidence · Effort S**  
**Location** `web/app/files.js:9`, `web/app/files.js:92`, `web/app/app.js:648`, `web/app/app.js:653`, `web/app/app.js:130`, `web/app/engine.js:45`

**Problem and evidence.** A toolbox import accepts up to 1,000 files of 10 MiB each and starts all reads with Promise.all. Even 100 files of 5 MiB admit 500 MiB of input before decoded strings, the worker copy, JSON serialization, and Wasm allocation. Subsequent imports start with a count of zero again. A large project can exhaust browser memory while opening.

**Suggested fix.** Apply an aggregate workspace byte budget before reading and limit concurrent reads. Count previously imported files and report the skipped inputs.

### A10-13 — Pages can skip the newest successful commit indefinitely

**Bug · medium severity · high confidence · Effort M**  
**Location** `.github/workflows/pages.yml:14`, `.github/workflows/pages.yml:23`, `.github/workflows/pages.yml:76`, `.github/workflows/ci.yml:25`

**Problem and evidence.** With a Pages run in progress, the newest commit's CI can finish first and queue its deployment. If an older commit's CI then finishes, its Pages run replaces the pending one in the shared concurrency group. The older run eventually fails the tip comparison and skips deployment. The newest commit passed CI but stays unpublished until another trigger.

**Suggested fix.** Keep runs independent through the stale-commit check. Serialize publication only for eligible candidates and recheck the tip at deployment, or reconcile the latest successful main tip when the publisher becomes free.

### A10-14 — The release smoke test accepts a server that exits before initialization

**Quality · medium severity · high confidence · Effort S**  
**Location** `.github/workflows/release.yml:201`, `.github/workflows/release.yml:219`, `.github/workflows/release.yml:230`

**Problem and evidence.** The stdio probe resolves on any exit with code zero. If a packaged binary works for version and check but returns success immediately in its default server mode, the probe can pass and print that the entire round trip succeeded without receiving an initialize or shutdown response.

**Suggested fix.** Track the protocol stage. Require both validated responses, the outgoing exit notification, and a clean process exit in order.

### A10-15 — VS Code Web does not reconcile added and removed workspace folders

**Bug · medium severity · high confidence · Effort M**  
**Location** `editors/vscode/src/web/extension.ts:80`, `editors/vscode/src/web/extension.ts:160`, `editors/vscode/src/web/extension.ts:176`, `editors/vscode/src/web/files.ts:120`, `editors/vscode/src/web/handler.ts:169`

**Problem and evidence.** Add a second existing folder while the browser client is running. Only a server start triggers the full scan. Adding a folder does not create its existing files, so its unopened RDF files can be absent from references. Removing a secondary folder likewise does not delete its files from disk or from the worker's disk layer. The scheme selector is also fixed at activation.

**Suggested fix.** On folder changes, rebuild the selector and URI mapping and reconcile the complete disk set, including removals. A fresh worker plus a full scan is a simpler implementation.

### A10-16 — Neovim skips the published Windows ARM64 binary

**Bug · medium severity · high confidence · Effort S**  
**Location** `build.lua:64`, `build.lua:70`, `build.lua:192`, `.github/workflows/release.yml:130`, `.github/workflows/release.yml:265`

**Problem and evidence.** On native Windows ARM64, the installer recognizes the ARM architecture but the Windows branch selects an archive only for x64. It falls back to Cargo, and installation fails on a machine without Rust, although the release contains the native archive.

**Suggested fix.** Select the win32-arm64 ZIP for ARM64 and cover it in the installer platform table tests.

### A10-17 — The web builder and Neovim fallback can copy stale Cargo output

**Bug · medium severity · high confidence · Effort S**  
**Location** `web/build.mjs:63`, `web/build.mjs:64`, `build.lua:200`, `build.lua:202`

**Problem and evidence.** With a custom CARGO_TARGET_DIR, Cargo can build successfully outside the source tree. Both hosts then copy from a fixed in-tree target directory. A clean checkout fails; an old build left there can instead be packaged or installed. Neovim's version probe at `build.lua:223` prints its output without checking it against the checkout.

**Suggested fix.** Get the actual artifact path from Cargo build messages or pass an explicit target directory consistent with the copy operation. Verify the staged server version before replacing the installed one.

### A10-18 — Pages rebuilds the web artifact that CI just tested

**Performance · low severity · high confidence · Effort S**  
**Location** `.github/workflows/ci.yml:484`, `.github/workflows/ci.yml:489`, `.github/workflows/pages.yml:45`, `.github/workflows/pages.yml:56`

**Problem and evidence.** Each successful main push builds and uploads web-app for the browser tests. Pages installs Rust and Node dependencies and builds the same site again, even for completed runs it will later reject as stale. This costs one additional browser build per successful push and publishes the second set of bytes.

**Suggested fix.** On a successful main push, obtain the tested artifact by the triggering CI run ID after verifying its event, repository, and SHA. Retain an explicit build path for manual runs with no eligible artifact.
