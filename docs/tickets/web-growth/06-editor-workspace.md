# 06: Editor: sample removal, confirmation, phone dialog

**What to build:** spec stories 8–21; Implementation Decisions "Sample files" (Editor) and "Confirmation". The workspace store keeps each file's origin; stored workspaces without it load as own. "Remove sample files" in the Explorer title and the command palette; "Open my files…" and an import into an untouched sample replace it (the import asks Replace / Keep both). One confirmation dialog for Remove All, Reset to the Sample and Remove Sample Files with edited sample files: counts, browser-only count, named destructive button, "Export as zip first", Cancel, Escape. The first-visit dialog fits a phone.

**Blocked by:** 03, 04. **Status:** ready

- [ ] `web/test/editor-workspace.test.mjs`: Remove Sample Files keeps imported files; the origin survives a reload; an old stored workspace loads with every file kept; the confirmation counts files, and Cancel and Escape change nothing; "Export as zip first" exports, then removes; "Open my files…" replaces the untouched sample; a read-only tab still refuses; at 375 px the first-visit dialog has no horizontal overflow.
- [ ] `node web/build.mjs`, `web/test/editor-workspace.test.mjs`, `web/test/editor-startup.test.mjs`, `web/test/editor.test.mjs`.
