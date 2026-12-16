# 05: The manifest offers a setting only where the server reads it

**What to build:** `B2/T8/b2-T8-9`. Thirteen settings in
`editors/vscode/package.json` have `"scope": "resource"` (~:238 to ~:343:
`inlayHints.labels`, the three `shacl.*`, the three `reasoning.*`,
`lint.undescribedTerms`, `lint.ignore`, `lint.enable`, `imports.unresolved`,
`format.lineWidth`, `codeLens.references`). VS Code then offers them per
folder, but `settingsFor` (`editors/vscode/src/activate.ts` ~:49-59) reads
`getConfiguration("turtle")` with no resource and the server has one
settings object per session. A value set for one folder of a multi-root
workspace is ignored.

**Decision D5** (not yet approved). Recommended: the thirteen become
`"scope": "window"`, and `editors/vscode/test/manifest.test.mjs` (~:80),
which pins `resource`, is changed. No code changes. If the maintainer wants
settings per folder, this ticket is not built: the work is per-root settings
in the server and a scoped configuration request in the client (a new spec),
and the finding stays open with that note.

**Blocked by:** 04 (lock only: adjacent lines of `package.json`).
**Status:** done (43bc0169). **Size:** S (13 manifest lines).

Files: `editors/vscode/package.json` (the 13 `scope` lines), `editors/vscode/test/manifest.test.mjs` (~:75-91 and one new test near ~:235).

- [ ] Red first: `editors/vscode/test/manifest.test.mjs`, "every setting the server reads once per session is offered per window, not per folder", beside "the manifest declares exactly the settings the server applies" (~:235): for every key the server applies, the scope is `window` (or `machine` for `server.path`). Fails on `main` before the fix (13 keys are `resource`). Repro: `$SP/audit3/repro/b2-T8/desktop.mjs`.
- [ ] The assertion at ~:80 ("lint.ignore and lint.enable are lists of codes…") expects `window`.
- [ ] The new test is the class test: it reads the key list from the manifest and the server's setting list (as ~:235 does), so a new setting with a `resource` scope fails.
- [ ] `(cd editors/vscode && timeout 120 node --test test/*.test.mjs)`.
