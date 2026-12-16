# Audit fix PR 05: clients and installers

Status: done. Tickets and validation:
[../tickets/audit-fix-05-clients-and-installers/](../tickets/audit-fix-05-clients-and-installers/README.md).
PR 05 of the 12 audit-fix PRs (issue #228), PR wave B: it is built at the
same time as PR 03 (`text-and-workspace`) and PR 04 (`protocol`), after PR
01 (`data-safety`) and PR 02 (`browser-save`). It is old PRs 12 and 26 of
[ROOT-CAUSE-PLAN.md](../audits/2026-12-15/ROOT-CAUSE-PLAN.md): foundations
F4c (the lifecycles of the VS Code, Neovim and JetBrains clients) and F12
(verified installers and the release matrix). It closes 25 findings of
[all-bugs.tsv](../audits/2026-12-15/all-bugs.tsv): 0 critical, 2 high, 23
medium, 0 low. Every finding was read again in the code at `8d0766c5`
before this spec; all 25 are still there (no commit since the audit touched
these files). It edits no Rust.

## Problem Statement

The editor clients and the installers sit between the user and the server.
They fail in two ways.

1. **A client acts on a result, a root or a state that is no longer
   current.** Asynchronous work completes in an order the code did not
   expect, and nothing ties the completion to what is on screen now.
   - VS Code: the graph keeps an error mark after the file is clean
     (`B2/T8/b2-T8-3`) and can show the answer to an older question
     (`B2/T8/b2-T8-4`). A failed older query closes the panel of a newer one
     (`B2/T8/b2-T8-12`), and Copy or Export can take a result that is not on
     screen (`B2/T8/b2-T8-13`). A document opened during activation leaves
     the server stopped (`B2/T8/b2-T8-5`). A folder added to the window is
     never indexed (`B2/T8/b2-T8-8`); in the browser its URI scheme is not
     served even after a restart (`B2/T8/b2-T8-7`). The browser's file sync
     leaves files of a removed folder in the server (`B2/T8/b2-T8-15`), drops
     a file that outgrew the limit without a word (`B2/T8/b2-T8-16`), and
     does not tell the graph when files arrive (`B2/T8/b2-T8-14`).
   - Neovim: after Save As into another project, rename edits the old
     project (`B2/T9/b2-T9-17`). Two unrelated files outside any project
     share one workspace, and a rename in one edits the other
     (`B2/T9/b2-T9-1`). An ontology buffer has no client after the server is
     disabled and enabled (`B2/T9/b2-T9-7`), and a slow root lookup starts a
     server that was just disabled (`B2/T9/b2-T9-8`).
   - JetBrains: a results tab closed during the server lookup still starts
     a query (`B2/T9/b2-T9-15`).
2. **An installer puts the wrong binary in place, or none.** Six places
   choose a release archive by hand and disagree: Neovim on Windows ARM64
   asks for Rust though a binary is published (`B2/T9/b2-T9-4`). `build.lua`
   installs a stale output after a good build (`B2/T9/b2-T9-5`), counts a
   build stopped by a signal as a success (`B2/T9/b2-T9-11`), replaces a
   working server with one that cannot run (`B2/T9/b2-T9-6`), and cannot
   unpack with Git's `tar` first on `PATH` (`B2/T9/b2-T9-12`). `install.sh`
   prints a cut path under `dash` (`B2/T9/b2-T9-9`) and refuses a correct
   checksum list with CRLF (`B2/T9/b2-T9-10`). The JetBrains plugin changes
   the mode of a user's file and skips a working server on `PATH`
   (`B2/T9/b2-T9-13`), one malformed `PATH` entry ends its discovery
   (`B2/T9/b2-T9-14`), and its tests cannot start on Windows
   (`B2/T9/b2-T9-16`).

## Solution

1. **A view acts only on the run it shows; a client serves the folders the
   window has now.** Each asynchronous completion is checked against what
   is current before it has an effect: the graph page's token, the results
   panel's run and view numbers, the listener installed before the await,
   the folder list compared on each change, the sync that tells the server
   what the last scan no longer found. In Neovim, the root of a buffer's
   name decides its client, at open, at Save As and at enable; a buffer
   outside any project shares its server with no other buffer. In
   JetBrains, "still wanted" is checked on the EDT in the same step that
   sends the query.
2. **A new binary replaces the old one only after it ran, and every
   selector is held to one list of targets.** `build.lua` takes the binary
   Cargo says it built, fails on a signal, runs `--version` on the staged
   file before the swap, and unpacks with the system `tar`. `install.sh`
   prints with `printf` and strips a CR. The JetBrains locator returns
   where a path came from: only the bundled copy is made executable, and a
   bad `PATH` entry is skipped. One fixture lists the published archive
   targets, and a parity test runs every selector against it.

Two class tests keep part 1 closed (every order of completions in VS Code;
a table of buffer and server events in Neovim), and one table per installer
keeps part 2 closed (only a server that ran replaces the installed one).

## User Stories

1. As a VS Code user, I want a node's error mark in the graph to go when I fix the file, so that the graph shows the workspace as it is.
2. As a VS Code user who hides and shows the graph, I want it to show the term I asked for, not an earlier one.
3. As a VS Code user who reruns a query, I want the newer result to stay on screen when the older run fails late.
4. As a VS Code user, I want Copy and Export to take the result I see, so that I never paste rows I did not check.
5. As a VS Code user who opens a Turtle file right after the window starts, I want the server to start, without a reload.
6. As a VS Code user who adds a folder to a multi-root workspace, I want its files in queries, references and rename, without a manual restart.
7. As a VS Code for the Web user who adds a folder from another file system, I want its documents served.
8. As a VS Code for the Web user who removes a folder, I want its files gone from the server after a restart.
9. As a VS Code for the Web user, I want a message when a file grows past the limit and is no longer checked, with the file's name.
10. As a VS Code for the Web user who opens the graph while the workspace loads, I want it to fill when the files arrive.
11. As a Neovim user who saves a buffer into another project, I want rename and references to work in the new project and never to edit the old one.
12. As a Neovim user who opens two files in unrelated folders outside any project, I want a rename in one never to edit the other.
13. As a Neovim user, I want one server per buffer or project, not one more each time the file type is set again.
14. As a Neovim user who disables and enables `turtle_lsp`, I want my open `.owl` buffer to get its client back without `:edit`.
15. As a Neovim user who disables the server, I want no client to start a moment later.
16. As a Neovim user, I want a plain XML file never to get the server.
17. As a JetBrains user who closes a results tab while the query starts, I want no query left running.
18. As a JetBrains user with a large result, I want the IDE to stay responsive while it is shown and exported.
19. As a Neovim user on Windows ARM64, I want the published binary, without a Rust toolchain.
20. As a Neovim user who builds with Cargo and has `CARGO_TARGET_DIR` set, I want the server I just built installed.
21. As a Neovim user who interrupts the build, I want my installed server left as it was.
22. As a Neovim user, I want an update that cannot run to leave my working server in place and to say so.
23. As a Neovim user on Windows with Git installed, I want the release to unpack.
24. As a CI user of the GitHub action, I want the installed path it reports to be the real path, whatever characters it has.
25. As a user behind a proxy or a Windows mirror, I want a correct `SHA256SUMS` accepted whatever its line ends.
26. As a JetBrains user who points the plugin at my own binary, I want its file mode left alone, and a clear error if it cannot run.
27. As a JetBrains user with a broken file named `turtle-lsp` early on `PATH`, I want the working one later on `PATH` found.
28. As a JetBrains user on Windows with a stray quote in `PATH`, I want the server found all the same.
29. As a contributor on Windows, I want `./gradlew test` to find the test server.
30. As a maintainer who adds a release target, I want one fixture to change and a failing test for each selector I forgot.
31. As a maintainer, I want Node tests that can load the VS Code extension's own files and control the order of its asynchronous work.
32. As a maintainer, I want the JetBrains tests run on Windows in CI, so that a Windows-only fault is seen.

## Implementation Decisions

### Part 1: client lifecycles (old PR 12, F4c)

- **VS Code graph.** The host sends every file of an answer with its list
  of diagnostics, empty included; the page replaces its map. The page makes
  one token per load, sends it with each request, and ignores an answer
  with another token.
- **VS Code Query Results.** Disposal after a failed or abandoned run is
  checked against the panel's run number, as `finish` is. Each shown view
  has a number; Copy and Export carry it, and the host acts only for the
  view on screen.
- **VS Code activation and roots.** The open-document listener is installed
  before the activation's file search. The desktop entry compares the
  ordered list of local folders on each folder change and restarts the
  server when it differs (a pure comparison beside `planWorkspace`). The
  document selector is a function, called per client and per check, in both
  entries.
- **VS Code for the Web file sync.** A full scan sends `deleted` for what
  the scan before had sent and this one did not find; no generation token
  is added, because the sync's queue already orders scans. A watched file
  that passes a cap is named in one message. The sync fires an event after
  each delivery, and the graph refreshes on it.
- **Neovim.** One helper gives the root of a buffer's name. The config has
  a `root_dir` function and a reuse rule (decision D6(a)). A `BufFilePost`
  autocommand moves a buffer to the client of its new root. `start_xml`'s
  guard is one function, called again after the asynchronous root lookup;
  the plugin wraps `vim.lsp.enable` to start ontology buffers again (open
  choice 05-B).
- **JetBrains.** The continuation after the server lookup runs on the EDT
  and checks "not disposed, newest run" before it sends. Separately (no
  finding), the answer is converted and serialised off the EDT, once.

### Part 2: installers and the release matrix (old PR 26, F12)

- **The fixture.** `test/fixtures/release-targets.json`: per target the
  operating system, the architecture spellings, the archive name and the
  binary name; archive targets apart from VSIX-only targets (`alpine-x64`
  has no server archive). It is test data.
- **`build.lua`.** `asset` lower-cases the machine name and knows Windows
  ARM64. `exec` fails on any signal. The build path reads the executable
  from Cargo's JSON messages (open choice 05-D). `install` probes the staged
  file with `--version` before the rename. Windows unpacks with
  `%SystemRoot%\System32\tar.exe`.
- **`install.sh`.** `printf '%s\n'` for the path; a final `\r` is stripped
  before the checksum's file name is compared.
- **JetBrains locator.** `find` returns the path with its source. The
  factory makes only the bundled copy executable. A `PATH` candidate must
  be executable. `InvalidPathException` is an error for the configured path
  and a skip for a `PATH` entry.
- **JetBrains on Windows.** The Gradle build computes the host's binary
  name once. CI gains a `jetbrains-windows` job in the gating list.

## Seams under test

The maintainer confirms these when approving the plan.

1. **The VS Code extension against a stand-in for the `vscode` module**
   (new, ticket 01): the extension's own source files, bundled with
   `vscode` replaced by a fake that records what crosses the boundary
   (clients started, notifications sent, webview messages, messages shown)
   and lets the test fire events and settle promises. The fake is at the
   editor's API, a system boundary; it holds none of the extension's logic.
2. **Real VS Code**: `editors/vscode/test/suite.cjs` (through
   `@vscode/test-electron`) for what a probe of the extension's public API
   (`TurtleApi`) can see, and `editors/vscode/test/web/suite.mjs` (headless
   Chrome) for the browser entry.
3. **Pure modules of the extension** that already have plain Node tests:
   `server.ts` (`planWorkspace`), `query-results-view.js` (`parseMessage`).
4. **Headless Neovim with the shipped plugin and the real server**:
   `test/nvim/spec.lua`, run by `test/nvim.test.mjs` on Neovim 0.12.6 and
   0.11.7.
5. **The installers as programs**: `nvim -l build.lua` against a local HTTP
   release and fake tools (`test/nvim-plugin.test.mjs`); `sh install.sh`
   and `install.ps1` against a local HTTP release (`test/install.test.mjs`).
6. **The JetBrains plugin**: `ServerLocator.find` in plain JUnit
   (`ServerLocatorTest.java`); the Query Results panel in a headless IDE
   with LSP4IJ and the real server (`IdeFeaturesTest.java`), with one new
   static hook to hold the server lookup, in the style of the existing
   `views` hook.
7. **CI as a seam**, for the one finding only a Windows run can show
   (`B2/T9/b2-T9-16`): the new `jetbrains-windows` job.

## Testing Decisions

- Every ticket that closes a finding starts with a test made from the
  audit's repro, at one of the seams above, that fails on `main` before the
  fix; the implementer shows it red. The audit's scripts point at a folder
  that is gone (`$SP/audit3-main`); point them at the tree first. Then the
  smallest fix. Then a class test:
  - VS Code (ticket 07): for each of five flows, every order in which its
    promises settle and its events fire (a seeded sample past 5,040
    orders), with the invariant checked at the end; one fixed order per
    finding; two recorded controls.
  - Neovim (ticket 09): a fixed table of sequences over open, Save As,
    disable, enable, delete, a delayed root and a stopped client, for a
    Turtle buffer, an ontology buffer and a file outside any project.
  - `build.lua` (ticket 13) and `install.sh` (ticket 14): a table of
    failure points and of input forms; the installed bytes change only in
    the row with no failure.
  - JetBrains (tickets 10 and 15): every order of lookup, answer, rerun and
    close; a table of configured path by bundled by `PATH`.
  - Release targets (ticket 12): every selector, for every target and
    every spelling of the architecture, against the fixture; the fixture
    against the release workflow's archive rows.
- `B2/T8/b2-T8-8` and `B2/T8/b2-T8-7` were confirmed by the audit with a
  stubbed `vscode` only. Ticket 04's first test runs `B2/T8/b2-T8-8` in
  real VS Code with a multi-root fixture; what it shows decides open choice
  05-C.
- Expected values are literals or come from an independent source (the
  release workflow for the fixture; bytes written by the test for an
  installed binary).
- Prior art the new tests sit beside:
  - `editors/vscode/test/virtual-workspace.test.mjs` ("a virtual window
    that gains a folder on disk runs the server, and loses it again"),
    `editors/vscode/test/query-results.test.mjs` ("the webview's messages
    are read at the edge"), `editors/vscode/test/find-server.test.mjs`
    ("restart stops the running client, then starts a new one"),
    `editors/vscode/test/web-files.test.mjs`, and in
    `editors/vscode/test/suite.cjs`: "a reveal from the graph opens the file
    at the range, and an edit refreshes the graph" and "the Run query lens
    opens one Query Results panel per query beside it, and a rerun reuses
    that panel".
  - `test/nvim/spec.lua`: "a file in data/ and one in shapes/ share one
    client; the nested prefixes.ttl is not a root", "a .owl buffer's client
    comes back after vim.lsp.enable's FileType handler detaches it", "a .owl
    buffer's client that exits or is stopped does not come back".
  - `test/nvim-plugin.test.mjs`: "build.lua asks for the win32-x64 zip on
    Windows", "a cargo build that produces no binary is an error, not a
    silent success", "a failed update leaves the installed server in
    place", "build.lua installs the release's server in bin/, and
    vim.lsp.enable attaches it".
  - `test/install.test.mjs`: "installs the release's binary, checked
    against SHA256SUMS, and prints its path last", "a wrong checksum, a
    missing download or a SHA256SUMS without the archive installs nothing".
  - `ServerLocatorTest.java` (`onlyAbsolutePathEntriesCount`,
    `aConfiguredPathThatIsMissingOrRelativeIsAnErrorNotAFallBack`,
    `platformsAreNamedAsTheReleaseNamesThem`), `IdeFeaturesTest.java`
    (`testRunQueryLensShowsTheResultsPanel`).
- Tests that install or build work in a temp folder and against a local
  listener; none reaches the internet. `test/nvim-plugin.test.mjs` keeps its
  last test, "no turtle-lsp installed by these tests is left running".
- Guards that stay green: `test/harness.test.mjs` (the Neovim run reports
  every check), the existing real-editor suites, `test/versions.test.mjs`.

## Budgets

Pass or fail, checked in the tickets and again in the close-out.

- One server restart per folder change: three folder events in one tick
  start one client.
- One server per Neovim buffer or project: setting the file type again
  starts no second server for a buffer.
- Two file batches in a row cause one graph request (the graph's 500 ms
  debounce is kept).
- JetBrains, a result of 100,000 rows: a no-op posted to the EDT every 10
  ms never waits more than 100 ms while the result is shown or exported
  (ticket 11; the wait on `main` is recorded first).
- `build.lua` leaves no staged file behind in any failure row, and the
  installed binary's bytes change only on full success.
- Every local test run stays under 120 s. The Gradle test run is CI's (it
  downloads an IDE); the new Windows job's time is recorded.
- After the suites, no `turtle-lsp`, `nvim` or VS Code test process is
  left running.

## Decisions this spec depends on

The maintainer took the recommended option of each decision and open
choice below.

- **D6(a) (Neovim buffers with no root)**, ticket 08. Decided: per-buffer
  isolation, as recommended. Neovim's `reuse_client` gets no buffer, so the
  config's `root_dir` function does not start again for a buffer that has
  a client, and its reuse rule never shares a client of no root. Neovim
  0.11.7 and 0.12.6 both start a client with no root, so the parent-folder
  fallback was not needed.
- D6(b) (nested linked folders in the browser Editor) is PR 02's. D1 to D5,
  D7 and D8: none.

Open choices that are local to this PR, as decided:

- **05-A**, ticket 01: a stand-in for `vscode` in Node tests
  (`editors/vscode/test/host.mjs`).
- **05-B**, ticket 09: the plugin wraps `vim.lsp.enable`.
- **05-C**, ticket 04: real VS Code shows `B2/T8/b2-T8-8` in a window of
  several folders, and the fix closes it there. In a window of one folder
  the test window does not show it either way (no folder-change event
  fires); the tickets README's Departures say what was seen. The
  changelog says "in a workspace of several folders".
- **05-D**, ticket 13: `build.lua` reads the built binary's path from
  Cargo's JSON messages.

## Principles

- **fix-root-causes:** each lifecycle fault is fixed where the completion
  takes effect, by asking "is this still current", not by suppressing the
  symptom later; the installers check the thing itself (the binary Cargo
  named, the staged file's own `--version`), not a path or an exit code
  that stands for it. The pattern is closed for every flow of the same
  shape (ticket 07), not only the reported orders.
- **test-behavior-not-implementation:** tests assert what crosses the
  editor's boundary, what a headless editor shows, and the bytes an
  installer leaves; the stand-in fakes the editor, never the extension.
- **subtract-before-you-add:** no generation token is added where one
  exists (`ResultsPanel.runs`, `Panel.runs`) or where the queue already
  orders the work (the file sync); the plugin's two extension guards become
  one function; `ServerLocatorTest`'s own target list goes for the fixture.
  The documented Neovim limit (~:35-36 of the plugin) is removed with its
  cause.
- **model-the-domain, foundational-thinking:** "which result is on screen"
  is a number carried by the message that acts on it; "where a server path
  came from" is part of the locator's result, so the caller cannot treat a
  user's file as the bundled one; the release targets are one list.
- **boundary-discipline:** paths from the environment (`PATH`, the
  configured path, a checksum list from the network, Cargo's output folder)
  are checked where they enter; inside, a path is valid and its source is
  known.
- **make-operations-idempotent:** an install converges: a failed or
  interrupted run leaves the working binary and no staged file, and a rerun
  starts clean; a file-sync scan sends the difference from the scan before,
  so a rescan after a crash or a restart reaches the same server state.
- **build-the-lever, encode-lessons-in-structure:** the release-target
  fixture and its parity test, the `vscode` stand-in, and the
  `jetbrains-windows` job are the tools that make the next fault of each
  class fail a test; each class test has a control or a made-up row that
  shows it can fail.
- **sequence-verifiable-units:** the harness and the fixture come first
  and block what uses them; red test, fix, class test in each ticket; the
  close-out is last.
- **type-system-discipline:** the JetBrains locator's result carries its
  source in its type; the selector in `ClientSetup` is a function, so a
  stale array cannot be passed.
- **separate-before-serializing-shared-state:** tickets own files or named
  hunks; the three places where another PR's hunk touches are listed in the
  ticket README.
- **explain-the-number:** the EDT budget records the `main` figure and the
  spread before it claims a gain; ticket 04 does not claim a high-severity
  fix until real VS Code shows the fault.
- **laziness-protocol:** every source change of this PR is under about 60
  lines; where the plan asked for more (generation tokens across four
  clients, a "(owner, generation)" scheme in JetBrains), the existing state
  is used.

## Out of Scope

- The browser Editor and Toolbox pages (`web/app/`), their persistence and
  the optional shared `WorkerHost` (PR 02, its ticket 13).
- File-kind lists in the clients: the Neovim extension lists, the VS Code
  graph menus, `.json` contexts in the browser sync (PR 03).
- Run query in the browser, the settings scope and the browser's
  `turtle-lsp.json` reader (PR 04).
- The numeric sort of Query Results cells (`B2/T8/b2-T8-2`) and the
  TextMate grammars (`B2/T8/b2-T8-17`): singletons, PR 12.
- Workspace-folder change support in the server (a restart is used); a
  field error in the JetBrains settings dialog; a JetBrains macOS job; `xml`
  in the Neovim `filetypes`. All are follow-ups in the ticket README.

## Audit bugs closed

25 distinct bugs (0 critical, 2 high, 23 medium, 0 low); no merged
duplicate rows.

- **Old PR 12, client lifecycles (15):** `B2/T8/b2-T8-8` (high),
  `B2/T9/b2-T9-17` (high), `B2/T8/b2-T8-3`, `B2/T8/b2-T8-4`,
  `B2/T8/b2-T8-5`, `B2/T8/b2-T8-7`, `B2/T8/b2-T8-12`, `B2/T8/b2-T8-13`,
  `B2/T8/b2-T8-14`, `B2/T8/b2-T8-15`, `B2/T8/b2-T8-16`, `B2/T9/b2-T9-1`,
  `B2/T9/b2-T9-7`, `B2/T9/b2-T9-8`, `B2/T9/b2-T9-15`.
- **Old PR 26, installers (10):** `B2/T9/b2-T9-4`, `B2/T9/b2-T9-5`,
  `B2/T9/b2-T9-6`, `B2/T9/b2-T9-9`, `B2/T9/b2-T9-10`, `B2/T9/b2-T9-11`,
  `B2/T9/b2-T9-12`, `B2/T9/b2-T9-13`, `B2/T9/b2-T9-14`, `B2/T9/b2-T9-16`.

Also delivered, with no TSV row: plan item P8 for JetBrains (ticket 11), CI
gaps 9 and 10 (the JetBrains Windows job; installer and `build.lua` fault
tables), and deduplication item O16 (the release-target list).

## Further Notes

What the plan or the audit says that the code at `8d0766c5` contradicts:

- **`B2/T8/b2-T8-8` (high) may be narrower than reported.** The audit ran
  it against a stubbed `vscode`. The API documentation of
  `updateWorkspaceFolders` says the extension host may restart when a window
  goes from one folder to several or its first folder changes; that restart
  reads every folder. The trigger in the row ("one folder, add a second") is
  then not a fault in a real editor. Ticket 04 tests it in real VS Code
  first. `B2/T8/b2-T8-7` has the same caveat.
- **"Generation-bound `workspaceFileSync`"** (F4 item 3): not needed. The
  sync's queue (`editors/vscode/src/web/files.ts` ~:50, ~:128) runs the old
  scan to its end before the new one; sending `deleted` for what the new
  scan did not find closes `B2/T8/b2-T8-15`.
- **"`(ownerId, runGen)` tokens across … JetBrains"**: the run number
  exists (`Panel.runs`, `QueryResults.java` ~:193). The fault is that the
  check and the send are not one step on the EDT.
- **"XML re-enable scan"** in Neovim: no plugin event fires when
  `vim.lsp.enable` is called, and the autocommand group it uses is cleared
  each time it is made. The plan names no hook; ticket 09 wraps the
  function.
- **F12 "six copies"**: five selectors choose by architecture, and a sixth
  is a test helper. Seven more places name the binary or a target without
  choosing by architecture (listed in the ticket README's follow-ups); a
  parity test over "all six" does not cover VS Code packaging.
- **The fixture "derived from `release.yml:138-145`"**: those rows hold
  `alpine-x64`, which has no server archive (~:270). The fixture lists
  archive targets apart from VSIX-only targets.
- **`B2/T9/b2-T9-16`, "host `.exe` sandbox naming"**: the sandbox name
  already ends in `.exe` (`build.gradle.kts` ~:179-182). The fault is the
  default test-server path (~:147).
- **"JetBrains unit tests on Windows CI"**: there is no such job to edit;
  it is new CI work (ticket 16). `B2/T9/b2-T9-14` does not need it: a NUL
  character shows the fault on Linux.
- **"fail `exec` on any non-zero signal (`build.lua` & `install.sh`)"**:
  `install.sh` has no `exec`; the signal fault is in `build.lua` only.
- **Old PR 12 "depends on PR 8 and PR 11"** in the plan: in the 12-PR
  shape, old PR 8 is in PR 03 of the same wave, so this PR cannot wait for
  it. It does not need to: this PR edits other lines of the two files they
  share (`plugin/turtle_lsp.lua`, `editors/vscode/src/web/files.ts`).

Lock files, ticket waves and the files shared with PRs 03 and 04 are in the
ticket README.
