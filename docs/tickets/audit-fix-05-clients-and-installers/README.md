# Tickets: audit fix PR 05, clients and installers

Spec: [docs/specs/audit-fix-05-clients-and-installers.md](../../specs/audit-fix-05-clients-and-installers.md).
Findings: [all-bugs.tsv](../../audits/2026-12-15/all-bugs.tsv), by `audit/report/id`;
plan: [ROOT-CAUSE-PLAN.md](../../audits/2026-12-15/ROOT-CAUSE-PLAN.md) (old PRs 12 and 26: F4c, F12).
Lock files in **bold**. Integration branch: `fix/audit-05-clients-and-installers`.
PR wave B (built at the same time as PRs 03 and 04, after PRs 01 and 02).
No ticket of this PR edits Rust.

| # | Ticket | Findings | Status | Blocked by | Files |
|---|---|---|---|---|---|
| 01 | [A stand-in for the vscode module](01-vscode-host-stand-in.md) | — (test harness) | done | — | `editors/vscode/test/host.mjs` (new), `editors/vscode/test/host.test.mjs` (new) |
| 02 | [The graph view shows the answer to the question it asked](02-graph-answers.md) | `B2/T8/b2-T8-3`, `B2/T8/b2-T8-4` | done | 01 | **`editors/vscode/src/graph.ts`** (~:124-156), `editors/vscode/src/graph-webview.js`, `editors/vscode/test/graph.test.mjs` (new), **`editors/vscode/test/suite.cjs`** |
| 03 | [The Query Results panel acts on the run it shows](03-query-results-panel.md) | `B2/T8/b2-T8-12`, `B2/T8/b2-T8-13` | done | 01 | `editors/vscode/src/query-results.ts`, `editors/vscode/src/query-results-view.js`, `editors/vscode/test/query-results.test.mjs`, `editors/vscode/test/query-results-panel.test.mjs` (new), **`editors/vscode/test/suite.cjs`** |
| 04 | [A changed set of workspace folders reaches the server](04-workspace-roots.md) | `B2/T8/b2-T8-8`, `B2/T8/b2-T8-7` | done | 01 | `editors/vscode/src/extension.ts`, `editors/vscode/src/server.ts`, **`editors/vscode/src/activate.ts`** (~:15-30, ~:70-92, ~:161-172), **`editors/vscode/src/web/extension.ts`** (~:80-82, ~:159-161), `editors/vscode/test/virtual-workspace.test.mjs`, `editors/vscode/test/roots.test.mjs` (new), `editors/vscode/test/suite-roots.cjs` (new), `editors/vscode/test/run.mjs`, `editors/vscode/test/fixtures/roots.code-workspace` (new) |
| 05 | [A document opened during activation starts the server](05-activation-open.md) | `B2/T8/b2-T8-5` | done | 01 | **`editors/vscode/src/activate.ts`** (~:215-224), `editors/vscode/test/activation.test.mjs` (new) |
| 06 | [The browser's file sync leaves the server with the files that exist](06-web-file-sync.md) | `B2/T8/b2-T8-15`, `B2/T8/b2-T8-16`, `B2/T8/b2-T8-14` | done | 01, 04 (lock) | `editors/vscode/src/web/files.ts`, **`editors/vscode/src/web/extension.ts`** (~:153-161), **`editors/vscode/src/activate.ts`** (~:15-30, ~:183), **`editors/vscode/src/graph.ts`** (~:33-37, ~:89-102), `editors/vscode/test/web-sync.test.mjs` (new) |
| 07 | [Every order of completions](07-vscode-lifecycle-orders.md) | — (class test of 02 to 06) | done | 02-06 | `editors/vscode/test/lifecycle-orders.test.mjs` (new) |
| 08 | [In Neovim, a buffer's client is the client of the buffer's project](08-nvim-roots.md) | `B2/T9/b2-T9-17`, `B2/T9/b2-T9-1` | done | — (decision D6(a)) | `lsp/turtle_lsp.lua`, **`plugin/turtle_lsp.lua`** (after ~:96), **`test/nvim/spec.lua`** |
| 09 | [An XML ontology buffer follows vim.lsp.enable](09-nvim-xml-lifecycle.md) | `B2/T9/b2-T9-7`, `B2/T9/b2-T9-8` | done | 08 (lock) | **`plugin/turtle_lsp.lua`** (~:35-70, and after ~:96), **`test/nvim/spec.lua`** |
| 10 | [A closed JetBrains results tab starts no query](10-jetbrains-query-lifecycle.md) | `B2/T9/b2-T9-15` | done | — | **`QueryResults.java`**, **`IdeFeaturesTest.java`** |
| 11 | [A large query result does not freeze the JetBrains UI](11-jetbrains-edt-offload.md) | — (plan item P8) | todo | 10 (lock) | **`QueryResults.java`**, `JcefResultsView.java`, **`IdeFeaturesTest.java`** |
| 12 | [One list of release targets](12-release-targets.md) | `B2/T9/b2-T9-4` | done | — | `test/fixtures/release-targets.json` (new), `test/release-targets.test.mjs` (new), **`build.lua`** (~:61-73), `test/nvim-release.mjs`, **`test/nvim-plugin.test.mjs`**, **`ServerLocatorTest.java`**, **`editors/jetbrains/build.gradle.kts`** (~:192) |
| 13 | [build.lua replaces the server only with one that runs](13-build-lua-staged-install.md) | `B2/T9/b2-T9-11`, `B2/T9/b2-T9-5`, `B2/T9/b2-T9-6`, `B2/T9/b2-T9-12` | done | — | **`build.lua`** (~:32-46, ~:128-134, ~:174, ~:200-224), **`test/nvim-plugin.test.mjs`** |
| 14 | [install.sh prints the path it installed to](14-install-sh-output.md) | `B2/T9/b2-T9-9`, `B2/T9/b2-T9-10` | done | — | `install.sh`, `test/install.test.mjs` |
| 15 | [The JetBrains plugin knows where its server came from](15-jetbrains-server-locator.md) | `B2/T9/b2-T9-13`, `B2/T9/b2-T9-14` | todo | 12 (lock) | `ServerLocator.java`, `TurtleLanguageServerFactory.java`, **`ServerLocatorTest.java`** |
| 16 | [The JetBrains tests run on Windows](16-jetbrains-windows-tests.md) | `B2/T9/b2-T9-16` | todo | 12, 15 (lock) | **`editors/jetbrains/build.gradle.kts`** (~:146-158, ~:179), `.github/workflows/ci.yml`, **`ServerLocatorTest.java`** |
| 17 | [Close-out, PR 05](17-close-out.md) | — | todo | 01-16 | `CHANGELOG.md`, `README.md`, `editors/vscode/README.md`, `docs/specs/web-extension.md`, `ARCHITECTURE.md`, `AGENTS.md`, the spec, this README |

The Java files are in
`editors/jetbrains/src/main/java/io/github/abhishekkundu25/turtlelsp/` and
`editors/jetbrains/src/test/java/io/github/abhishekkundu25/turtlelsp/`.

Sizes (source lines only): S: 02, 03, 04, 05, 08, 09, 10, 12, 13, 14, 15,
16. S to M: 06, 11. No ticket is M or L. 01 and 07 are test code only
(about 200 and 300 lines). The plan rated F4c as large; the code needs
less, because the tokens it asks for mostly exist (`ResultsPanel.runs`,
`Panel.runs`, the sync queue).

## How the lock files stay apart

- **`editors/vscode/src/activate.ts`**: 04 changes `ClientSetup`'s
  selector into a function (~:15-30) and its three readers (~:70-92,
  ~:161-172); 05 edits the end of `activate` (~:215-224); 06, after 04, adds
  one optional field to `ClientSetup` and passes it to the graph (~:183).
- **`editors/vscode/src/web/extension.ts`**: 04 edits `schemes` and the
  selector (~:80-82, ~:159-161); 06, after 04, edits the file-sync wiring
  (~:153-158).
- **`editors/vscode/src/graph.ts`**: 02 edits `answer` and `diagnosticsOf`
  (~:124-156); 06 edits `Host` and the listeners (~:33-37, ~:89-102).
- **`editors/vscode/test/suite.cjs`**: 02 and 03 each add one test beside
  the named neighbour. 04 does not edit it: its real-editor test is in a new
  suite file with its own launch and fixture, so the workspace the existing
  suite opens does not change.
- **`plugin/turtle_lsp.lua`** and **`test/nvim/spec.lua`**: 08, then 09.
- **`QueryResults.java`** and **`IdeFeaturesTest.java`**: 10, then 11.
- **`build.lua`** and **`test/nvim-plugin.test.mjs`**: 12 edits `asset`
  (~:61-73); 13 edits `exec`, `run`, `install`, the unpack line and `build`.
  New tests beside separate neighbours.
- **`ServerLocatorTest.java`**: 12 changes one test to read the fixture;
  then 15 (the helper and new tests); then 16 (one Windows test).
- **`editors/jetbrains/build.gradle.kts`**: 12 adds one system property
  (~:192); 16, after it, edits the host binary name (~:146-158, ~:179).

## Files that other PRs of wave B also edit

Made from the Files columns and the tickets' Files lines of the three
READMEs (`$SP/waveb/check2.py`). The numbers are ticket numbers.

| File | This PR | PR 03 | PR 04 |
|---|---|---|---|
| `plugin/turtle_lsp.lua` | 08, 09: `start_xml` (~:35-70) and new code after ~:96 | 17: the two extension lists (~:1-22) | — |
| `test/nvim/spec.lua` | 08, 09: new checks | 17: new checks | — |
| `editors/vscode/src/web/files.ts` | 06: `sendAll` (~:68-97), `changed` (~:99-111), the delivery event | 16: two call sites inside the same two functions (~:74-79, ~:101-104) and one watcher (~:120-126) | — |
| `editors/vscode/src/web/extension.ts` | 04: `schemes` (~:80-82) and the selector (~:159-161); 06: the file-sync wiring (~:153-158) | — | 07: the lens filter (~:1-19, ~:164-171); 06: `settingsFileLayer` (~:85-147) |
| `editors/vscode/src/activate.ts` | 04: the selector in `ClientSetup` (~:15-30) and its readers (~:70-92, ~:161-172); 05: ~:215-224; 06: one field of `ClientSetup` and ~:183 | — | 06: `baseSettings` (~:24-29, inside `ClientSetup`) and `settingsFor` (~:49-59) |
| `docs/specs/web-extension.md` | 17 | 19 | — |
| `README.md`, `editors/vscode/README.md` | 17 | — | 23 |
| `CHANGELOG.md`, `ARCHITECTURE.md`, `AGENTS.md` | 17 | 19 | 23 |

Where hunks touch, and who rebases: `files.ts` (`sendAll` and `changed`,
with PR 03's two call lines); `ClientSetup` in `activate.ts` (~:15-30: this
PR changes one field's type and adds one; PR 04 removes `baseSettings`);
`activate` in `web/extension.ts` (~:149-178: this PR edits ~:153-161; PR 04
deletes ~:164-171). The PR that merges second rebases those hunks. No file
of this PR is a Rust file, so `src/server.rs` is not shared.

## Waves

The machine has 12 cores; each wave runs at most 8 slices.

1. **A:** 01, 08, 10, 12, 13, 14 (the harness, the fixture, and what
   blocks others).
2. **B:** 02, 03, 04, 05, 09, 11, 15.
3. **C:** 06, 16.
4. **D:** 07.
5. **E:** 17, after the full validation.

## Decisions and open choices in the tickets

Decision of ROOT-CAUSE-PLAN.md section 6 (not yet approved): **D6(a)** in
ticket 08 (recommended: a file outside any project never shares a server).
The ticket says what changes with the other answer, and what it does if
Neovim cannot start a client with no root. D6(b) (nested folders in the
browser Editor) is PR 02's.

Open choices that are local to this PR:

- **05-A (ticket 01):** a stand-in for `vscode` in Node tests; pure
  functions only where one already fits.
- **05-B (ticket 09):** the plugin wraps `vim.lsp.enable` to bring XML
  buffers back.
- **05-C (ticket 04):** whether `B2/T8/b2-T8-8` shows in real VS Code for
  a single-folder window; the ticket's first test settles it.
- **05-D (ticket 13):** the built binary's path comes from Cargo's JSON
  messages.

## Departures

- **05-C, tested by ticket 04 in real VS Code (test windows).** In a
  window that already has several folders, `B2/T8/b2-T8-8` shows: after
  `updateWorkspaceFolders` adds a local folder,
  `ASK { <urn:b> <urn:p> <urn:c> }` stays false on `main` (VS Code
  1.151.0); with the fix it is true (`test/suite-roots.cjs`, 1.144.0 and
  1.151.0). The fix is the same; the finding is "in a multi-root
  workspace". In a window of one folder it is **not determined**: in the
  test window (1.151.0) the extension sees two folders at once, but no
  `onDidChangeWorkspaceFolders` fires, the extension host does not restart,
  and the ASK stays false with the fix too (polled for 10 s). VS Code's API
  documentation says the host restarts when a window turns into a
  workspace; the test window does not show that. So the listener does not
  reach this case in the test window; whether it happens in a normal
  window is open. The one-folder case is not kept as a test.
- **04:** the `05/04` commit alone fails `editors/vscode/test/manifest.test.mjs`
  (a source match on the old field name); the next commit fixes it.
- **04:** a folder change in a window whose server never started (activated
  by a JSON file, no RDF file) starts none. On `main`, a window of only
  virtual folders that gained a folder on disk before any start ran
  Restart, which started the server; now it starts when an RDF document
  opens. No test covers that case.
- **07, controls.** With the source changes of one ticket reverted in the
  working tree, `editors/vscode/test/lifecycle-orders.test.mjs` fails: 03
  reverted, the class test and `b2-T8-12`, `b2-T8-13`; 06 reverted, the
  class test and `b2-T8-14`, `b2-T8-15`, `b2-T8-16`. The same for 02
  (`b2-T8-3`, `b2-T8-4`), 04 (`b2-T8-7`, `b2-T8-8`) and 05 (`b2-T8-5`).
  Every flow has under 5,040 orders, so all of them run (2,853 in all,
  about 20 to 35 s on a loaded machine); the seeded sample is for a flow
  that grows past that.
- **07, file sync:** the invariant that a file dropped past the caps is
  named holds when the file's own watcher event drops it. When a rescan
  drops it instead, the message says "too large" without the name, and
  only if the session has shown no such message yet (`told`, as on
  `main`); a file deleted between its stat and its read is counted "could
  not be read as UTF-8 text". Both are left as they are: rare, and a
  message only.
- **02:** the page's request matching is in a new
  `editors/vscode/src/graph-requests.js`, which the page imports, instead
  of an export of `graph-webview.js` under an `acquireVsCodeApi` guard: the
  page script stays as it was, and the test loads the small file alone.

## Follow-ups

- `xml` in the Neovim config's `filetypes` with the name guard in a
  `root_dir` function would delete `start_xml` and its autocommands; a user
  who sets `root_dir` would lose the guard. To try after this PR.
- The other places that name the server binary or a target and are not
  selectors by architecture (`editors/vscode/scripts/package.mjs` ~:25-27,
  `editors/vscode/src/extension.ts` ~:16, `test/lsp-client.mjs` ~:15,
  `lsp/turtle_lsp.lua` ~:5, `.github/actions/build-native/action.yml` ~:21):
  ticket 12's fixture could feed them; none has a finding.
- `TurtleLspConfigurable.apply` (~:41-49) saves a server path before any
  check; a field error in the settings dialog needs it to throw
  `ConfigurationException`. Ticket 15 gives the error when the server
  starts.
- A JetBrains job on macOS.
- One builder for the two webview pages (`editors/vscode/src/graph.ts`
  ~:165-184 and `editors/vscode/src/query-results.ts` ~:242-261: the nonce,
  the content security policy and the HTML shell, about 20 lines each, which
  differ in the policy and the script name). The plan lists a
  `webview.ts` for old PR 12. No finding needs it, and the two copies are
  short and stable; it is not in scope.
- The browser suite (`test/web/suite.mjs`) has one folder and no graph
  check; a multi-root browser fixture would let ticket 04's scheme case run
  in a real browser too.

## Coverage

25 distinct bugs: 0 critical, 2 high, 23 medium, 0 low; no merged
duplicate rows. They are the 15 and 10 bugs of old PRs 12 and 26; the
other 19 bugs of F4 are PR 02's.

Checked with the script below (run from the repository root): each ledger
ID is in exactly one Findings cell of this table, and no other ID is.

<details><summary>Coverage script</summary>

```python
import csv, re
from collections import Counter
LEDGER = ["B2/T8/b2-T8-" + n for n in "8 3 4 5 7 12 13 14 15 16".split()] + \
         ["B2/T9/b2-T9-" + n for n in "17 1 7 8 15 4 5 6 9 10 11 12 13 14 16".split()]
rows = {f"{r['audit']}/{r['report']}/{r['id']}": r for r in csv.DictReader(
    open("docs/audits/2026-12-15/all-bugs.tsv"), delimiter="\t", quoting=csv.QUOTE_NONE)}
seen = Counter()
for line in open("docs/tickets/audit-fix-05-clients-and-installers/README.md"):
    if re.match(r"^\| \d\d \|", line):
        seen.update(re.findall(r"`((?:A1|B1|B2)/[^/`]+/[^/`]+)`", line.split("|")[3]))
assert len(LEDGER) == 25 and all(k in rows for k in LEDGER)
assert set(seen) == set(LEDGER) and set(seen.values()) == {1}, (set(LEDGER) ^ set(seen), seen.most_common(3))
print(len(LEDGER), dict(Counter(rows[k]["severity"] for k in LEDGER)))   # 25 {'high': 2, 'medium': 23}
```
</details>

The whole plan (all 12 PRs, each open bug in exactly one ticket) is checked by
`python3 -I docs/audits/2026-12-15/coverage.py`; its last output, the PR waves
and the files shared between PRs are in [the map](../audit-fix/README.md).
