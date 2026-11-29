# Web build: find it, use it, come back (Toolbox iteration 2)

Status: implemented on `feat/web-growth`; Convert is #159.

## Problem Statement

People who search for an online Turtle validator, a SHACL validator or a SPARQL formatter do not find the turtle-lsp web build, and the ones who do find it hit gaps that send them elsewhere:

- **The site is invisible to search.** The front page is the RDF Editor, an app with almost no text a crawler can read, no description, no OpenGraph preview, no sitemap and no `robots.txt`. The Toolbox tools are `#hash` routes on one page, so no tool has an address that can rank. On a phone-sized viewport the front page redirects to the Toolbox, which is likely what a phone-first crawler sees, so the Editor may never be indexed.
- **The Toolbox stops short of what people come for.** Its SPARQL tab lints and formats a query but cannot run it, although the engine can.
- **Query results cannot leave the page.** The Editor shows a results table but offers no copy or export; VS Code already has CSV, TSV and JSON export.
- **The sample files get in the way.** Both pages open on sample files so first-time visitors see what they do. Once a user brings their own files, the samples stay mixed in with them. In the Toolbox each sample file has to be removed with its own ×; in the Editor the only bulk action is "Workspace: Remove All Files", hidden in the command palette, which also removes the user's own files.
- **Destructive commands have no safety net.** "Workspace: Remove All Files" and "Workspace: Reset to the Sample" erase the Editor workspace at once, with no confirmation and no undo, and the browser's storage is often the user's only copy.
- **Diagnostic codes explain nothing beyond their message.** No diagnostic links anywhere, and the site has no page that explains a code, so a user who wants to know why `undeclared-prefix` fired, or how to turn it off, has to search elsewhere.
- **The first-visit dialog in the Editor is wider than a phone screen** and gets clipped.
- **The sample shows a fraction of what turtle-lsp does.** The Editor's sample workspace is JavaScript strings in the app code, and it has six file types (`.ttl`, `.trig`, `.nq`, `.jsonld`, `.rq`, `.ru`). It has no N-Triples, RDF/XML, OWL Functional, OWL/XML, `.sparql` or `turtle-lsp.json` file, no `owl:imports` between files, no SHACL-SPARQL constraint, and no ASK, CONSTRUCT, DESCRIBE or `GRAPH` query. VS Code and Neovim users have no sample folder to open at all, and nothing checks that the sample's deliberate mistakes still give the problems the sample promises.
- **The browser ignores `turtle-lsp.json`.** The browser server has no folders and reads the settings file from disk only, so a project brought into the Editor runs on the defaults and the settings panel.
- **The Editor has no "▶ Run query" lens.** VS Code shows "▶ Run query" above a query; the browser Editor drops that lens on purpose and offers only its Run button, so the two editors feel different for no reason.

## Solution

Make the web build a place people find from search, get their task done in, and come back to — without giving up "nothing is uploaded, nothing uses the network by default".

1. **Remove the sample in one step.** The Toolbox and the Editor know which files are sample files. Both offer one visible action that removes all of them and keeps the user's own. When a user brings their own files while the input is still the untouched sample, their files replace the sample, with an Undo.
2. **Confirm before erasing.** "Remove All Files" and "Reset to the Sample" ask first, say how many files they remove and how many exist only in the browser, and offer to export the workspace as a zip before going ahead. The first-visit dialog fits a phone screen.
3. **Run SPARQL in the Toolbox.** The SPARQL tab gets a Run button per query: a results table for SELECT, a yes/no for ASK, Turtle for CONSTRUCT and DESCRIBE, with the Inferred choice that the Editor already has. Results can be copied and downloaded as CSV, TSV or SPARQL JSON (and CONSTRUCT results as Turtle). The Editor's query pane gets the same export.
4. **Give each tool an address that ranks.** The build generates static pages, one per tool (for example "Turtle validator", "Turtle formatter", "SHACL validator", "SPARQL formatter", "SPARQL playground"). Each page is the Toolbox opened on that tool, with a heading, a short explanation and a few questions and answers a crawler can read, plus a description, a canonical address, OpenGraph and Twitter tags, a preview image and structured data. The build also writes a sitemap and a `robots.txt`. The front page gets the same metadata and stops redirecting phones: it offers the Toolbox instead.
5. **A page for each diagnostic code.** The build generates one page per code turtle-lsp reports: what it means, an example that triggers it, the fix, and how to turn it off. Diagnostics from the language server — in VS Code, Neovim and the browser — link to their code's page, so every Problems panel leads people to the site.
6. **One sample workspace that shows everything.** The sample becomes a real folder in the repository: a guided tour over one small, consistent domain, with every file type turtle-lsp reads, `owl:imports` between files, SHACL core and SHACL-SPARQL shapes, every query form, reasoning, and a `turtle-lsp.json`. The web build generates the Editor's sample and the Toolbox's sample sets from that folder; VS Code and Neovim users open the same folder. A test checks that the sample gives exactly the problems it promises.
7. **The browser reads `turtle-lsp.json`.** A `turtle-lsp.json` at the top of the Editor's workspace is a settings layer, as it is in VS Code and Neovim.
8. **"▶ Run query" above queries in the Editor**, as in VS Code. The lens runs the query in the query pane, exactly as the Run button does.

## User Stories

### Removing the sample

1. As a first-time Toolbox visitor, I want the page to open on a sample, so that I see what the tools do before I give them my data.
2. As a Toolbox user, I want one "Remove sample files" action next to the file chips, so that I do not have to click × on every sample file.
3. As a Toolbox user who pastes, opens or drops my own files while the input is still the untouched sample, I want my files to replace the sample, so that the results show only my data.
4. As a Toolbox user whose sample was just replaced, I want a notice with Undo, so that I can get the sample back if I wanted both.
5. As a Toolbox user who has edited a sample file, I want my edited file to count as mine, so that adding another file does not silently throw my edits away.
6. As a Toolbox user, I want a "Remove all" action, so that I can start from an empty input.
7. As a Toolbox user who removed all files, I want an empty state that tells me how to add files or reload a sample, so that the page is not a blank screen.
8. As an RDF Editor user, I want a visible "Remove sample files" action in the Explorer, so that I can clear the sample workspace without hunting in the command palette.
9. As an RDF Editor user, I want "Remove sample files" to keep every file and folder I created or imported, so that I lose none of my work.
10. As an RDF Editor user who edited a sample file, I want the confirmation to name the edited sample files, so that I can decide whether to keep them.
11. As an RDF Editor user who picks "Open my files…" in the first-visit dialog, I want my files to replace the sample, so that my workspace starts with only my files.
12. As an RDF Editor user who imports files or a folder while the workspace holds only the untouched sample, I want to be asked whether my files should replace the sample, so that I choose without deleting files one by one.
13. As an RDF Editor user, I want the sample/own distinction to survive a reload, so that "Remove sample files" still works in a later visit.
14. As an RDF Editor user with no sample files left, I want "Remove sample files" to be hidden or disabled, so that the Explorer does not offer an action that does nothing.

### Safety

15. As an RDF Editor user, I want "Workspace: Remove All Files" to ask before it erases anything, so that a mis-click does not lose my only copy.
16. As an RDF Editor user, I want "Workspace: Reset to the Sample" to ask first too, so that it does not replace my work without warning.
17. As an RDF Editor user, I want the confirmation to say how many files go and how many of them exist only in the browser, so that I know what is at stake.
18. As an RDF Editor user, I want the confirmation to offer "Export as zip first", so that I can keep a copy before erasing.
19. As an RDF Editor user, I want Escape or Cancel to leave the workspace unchanged, so that backing out is always safe.
20. As an RDF Editor user in a read-only tab (the workspace is open in another tab), I want these actions to stay refused as today, so that two tabs cannot fight over the workspace.
21. As a phone user who opens the Editor, I want the first-visit dialog to fit the screen, so that I can read it and press its buttons.

### Running SPARQL in the Toolbox

22. As a Toolbox user, I want a Run button for each query in the SPARQL tab, so that I can see the answer without opening the Editor.
23. As a Toolbox user, I want a SELECT query's answer as a table with its variables as columns, so that I can read it.
24. As a Toolbox user, I want the table to say how many rows there are and when it shows only the first ones, so that I know whether I see everything.
25. As a Toolbox user, I want an ASK query's answer as a clear yes or no, so that I do not have to read a table for a boolean.
26. As a Toolbox user, I want a CONSTRUCT or DESCRIBE answer as formatted Turtle with the input's prefixes, so that I can read and reuse it.
27. As a Toolbox user, I want the query to run over every RDF file in the input, so that a query can join data, ontology and shapes.
28. As a Toolbox user, I want an Inferred choice, so that I can see the answer with reasoning, as in the Editor.
29. As a Toolbox user with Inferred on, I want the note on what reasoning added (or why it skipped), so that I understand why rows appear.
30. As a Toolbox user, I want a syntax error in my query to show its message and jump to its line, so that I can fix it.
31. As a Toolbox user, I want a query that runs too long to stop at the time limit with a message, so that the page never hangs.
32. As a Toolbox user, I want to cancel a running query, so that I can change it without waiting.
33. As a Toolbox user who opens a `.ru` update, I want a message that updates are checked and formatted but not run, so that a missing Run button is not a mystery.
34. As a Toolbox user, I want to copy the results, so that I can paste them into a chat or a document.
35. As a Toolbox user, I want to download SELECT results as CSV, TSV or SPARQL JSON, so that I can use them in a spreadsheet or a program.
36. As a Toolbox user, I want to download CONSTRUCT results as Turtle, so that I can load them elsewhere.
37. As a Toolbox user, I want an answer to go stale (marked, not removed) when I edit the input, so that I know to run it again.
38. As an RDF Editor user, I want the same copy and download actions in the query results pane, so that I can take results out of the Editor too.
39. As a keyboard user, I want Ctrl/Cmd+Enter to run the selected query in the Toolbox, as it does in the Editor, so that I do not need the mouse.

### Search and sharing

40. As someone searching "turtle validator online", I want a page with that name that validates Turtle right there, so that I get my answer in one click.
41. As someone landing on a tool page, I want a short explanation and a few questions and answers (Is my data uploaded? Which formats? Does it work offline?), so that I trust the tool.
42. As someone landing on a tool page, I want the tool ready with a small example, so that I see it work before I paste.
43. As someone sharing a tool page in a chat or on social media, I want a preview card with a title, description and image, so that the link looks trustworthy.
44. As a search engine, I want a sitemap, `robots.txt`, canonical addresses and structured data, so that I index every page under one address.
45. As a phone user opening the front page, I want to be offered the Toolbox instead of being redirected, so that I choose, and the Editor page stays indexable.
46. As a visitor on any tool page, I want links to the RDF Editor, the VS Code extension and the CLI, so that I can move to a fuller tool when I need one.
47. As the maintainer, I want the site's base address in one place in the build, so that moving to a custom domain later changes one value.
48. As the maintainer, I want every generated page to run under the same content security policy as the Toolbox, so that the new pages keep the same guarantees.

### Diagnostic code pages

49. As someone who sees a code such as `undeclared-prefix` in the Problems panel, I want to click it and read a page about it, so that I understand the problem.
50. As a reader of a code page, I want an example that triggers the code, the fixed version, and how to turn the code off, so that I can act on it.
51. As a VS Code or Neovim user, I want the same link on diagnostics from the native server, so that I get the explanation outside the browser too.
52. As someone searching the text of a diagnostic, I want its code page to rank, so that the search lands on turtle-lsp.
53. As the maintainer, I want a test to fail when a code has no page or its example no longer triggers it, so that the pages never drift from the server.
54. As a code page reader, I want a button that opens the example in the Toolbox, so that I can see the problem and its quick fix live.

### The sample workspace

55. As a first-time Editor visitor, I want a `start-here.ttl` that lists what to try, in order, with the file to open for each step, so that I discover the features without reading docs.
56. As a first-time visitor, I want a file in every format turtle-lsp reads (Turtle, TriG, N-Triples, N-Quads, JSON-LD, RDF/XML, OWL Functional, OWL/XML), so that I see my format is supported before I bring my own files.
57. As a visitor, I want the files to describe one small domain (people, organisations, equipment), so that terms, rename, references and queries connect across files and formats.
58. As a visitor, I want hover, completion and go-to-definition to work across formats (a Turtle file using a class defined in OWL Functional, a query using terms from RDF/XML), so that I see turtle-lsp treats the workspace as one graph.
59. As a visitor, I want an ontology that imports another file with `owl:imports`, so that I see imported terms are known.
60. As a visitor, I want a few deliberate mistakes, each named in a comment above it with how to fix it, so that I can try a quick fix on each.
61. As a visitor, I want SHACL core shapes and a SHACL-SPARQL constraint, with data that breaks each once, so that I see live validation of both kinds.
62. As a visitor, I want a SELECT, an ASK, a CONSTRUCT, a DESCRIBE and a `GRAPH` query over the named graphs, so that I see every query form run.
63. As a visitor, I want a query in a `.sparql` file, so that I see both SPARQL extensions are known.
64. As a visitor, I want a SPARQL update that explains it is checked and formatted but not run, so that I know what updates do in the Editor.
65. As a visitor, I want the existing reasoning tour kept, so that the proof hovers and inferred answers are still shown.
66. As a visitor, I want a `turtle-lsp.json` that sets one visible thing (for example an opt-in lint), with a comment in `start-here.ttl` that says what to change, so that I see project settings work.
67. As a visitor, I want headless `prefixes.ttl` inheritance kept, so that I see fragments without `@prefix` lines check cleanly.
68. As a VS Code or Neovim user, I want to open the same sample folder from the repository, so that I can try turtle-lsp in my own editor.
69. As a Toolbox visitor, I want an "All formats" sample set beside the existing small sets, so that I can see every format in the Toolbox too.
70. As the maintainer, I want the sample to be real files, not strings in the app code, so that I edit it with turtle-lsp itself.
71. As the maintainer, I want a test that fails when the sample's problems differ from the list it promises, so that a server change never leaves the tour showing wrong or missing problems.
72. As the maintainer, I want the sample to keep to neutral names (`example.org`, `ex:`), so that it follows the fixture rules.

### Settings file in the browser

73. As an Editor user who imports a project with a `turtle-lsp.json` at its top, I want its settings applied, so that the browser checks my files as my editor does.
74. As an Editor user, I want an edit to `turtle-lsp.json` to apply when I save it, so that I can tune settings in the browser.
75. As an Editor user, I want an invalid `turtle-lsp.json` reported as in VS Code, so that I know why it is ignored.
76. As an Editor user, I want the settings panel to win over `turtle-lsp.json`, in the same order as VS Code (file, then editor settings), so that the browser behaves like the other editors.
77. As an Editor user, I want `turtle-lsp.json` to be importable and shown in the Explorer, so that I can open and edit it.

### Run query lens

78. As an Editor user, I want "▶ Run query" above a query, as in VS Code, so that I see at once that the file can run.
79. As an Editor user, I want the lens to run the query in the query pane with the current Inferred choice, so that it does the same as the Run button.
80. As an Editor user, I want no lens on a SPARQL update, so that the Editor does not offer to run what it cannot run.
81. As an Editor user in a read-only tab, I want the lens to run queries still, so that reading and querying work in a second tab.

## Implementation Decisions

### Sample files

- A file carries an origin: it came from a sample, or it is the user's. A sample file becomes the user's when the user edits it. The Toolbox keeps this in its in-memory input state; the RDF Editor keeps it in the workspace store with each file, so it survives a reload. Workspaces stored before this change load with every file treated as the user's (nothing is removed that might be theirs).
- "Untouched sample" means every file in the input is a sample file and none has been edited.
- Toolbox: a "Remove sample files" action and a "Remove all" action sit with the file chips. Adding files (paste, open, drop, folder) to an untouched sample replaces the sample; the existing Toolbox undo stack gets an entry for it, and the notice offers Undo.
- RDF Editor: "Remove sample files" sits in the Explorer's title actions and in the command palette as "Workspace: Remove Sample Files". It asks first when sample files were edited, naming them. "Open my files…" in the first-visit dialog replaces the untouched sample. Importing into an untouched sample asks "Replace the sample with your files?" (Replace / Keep both).

### Confirmation

- One confirmation dialog in the Editor serves Remove All, Reset to the Sample and Remove Sample Files (when edited sample files are involved). It states the number of files removed and how many exist only in the browser, and has three buttons: the destructive action (named, not "OK"), "Export as zip first" (runs the existing zip export and asks again, since the page cannot tell whether the browser saved the zip), and Cancel. Escape cancels. It reuses the existing modal dialog styling of the first-visit dialog.
- The first-visit dialog's width is limited to the viewport with its side gutter.

### Engine API (the JSON request/response the pages send to the engine worker)

- The `query` op gains an optional export format. When it is given, the response carries the exported text alongside the display rows: `csv` and `tsv` for SELECT, `json` (SPARQL 1.1 Query Results JSON) for SELECT and ASK; `turtle` for CONSTRUCT and DESCRIBE. The exports come from the native query renderers the CLI and VS Code already use, so every front end exports the same bytes. The row limit for export is the query's row limit.

### Toolbox UI

- The SPARQL tab's query view gains Run, Cancel and the Inferred choice; the answer view reuses the Editor's results table rendering where the code allows, with Copy and a Download menu.
- Queries run in a worker that can be stopped, as the Editor's query pane does, so Cancel and the timeout work.
- Ctrl/Cmd+Enter runs the selected query.

### Static site generation

- The site build (the existing web build step) generates the pages from one template and a list of page definitions. A page definition is data: address, title, description, the tool to open, an optional example input, and its questions and answers. Adding a page is adding a definition.
- Each generated page is the Toolbox page with the tool preselected from the page definition and a text section the crawler reads. The tool works the same as on the Toolbox page.
- Every page has a title, a meta description, a canonical address, OpenGraph and Twitter card tags with one shared preview image, and `SoftwareApplication` structured data. The build writes `sitemap.xml` and `robots.txt`.
- The site's base address is one build constant.
- The front page (RDF Editor) gets a description, canonical address and preview tags. The phone redirect goes: on a narrow viewport the Editor shows a card that offers the Toolbox (primary) and "Use the Editor" (secondary). `?editor` keeps opening the Editor directly.
- Every generated page uses the Toolbox content security policy; nothing on them uses the network.
- The deploy workflow publishes the generated pages with the rest of the app; no new host is needed.

### Diagnostic code pages

- Each code page comes from the codes table the CLI already has (code and one-line description) plus an examples file: for each code, an example input that triggers it, the fixed input, an explanation, and how to turn it off (the setting or `lint.ignore`). The examples file lives with the other data files, not in product code.
- Diagnostics from the language server set `codeDescription.href` to the code's page, built from the same base address. In the server this is one place where diagnostics are encoded, not a change in each feature.
- A code page's "Try it" button opens the Toolbox with the example as input.

### Sample workspace

- The sample is a folder of real files in the repository, beside (not inside) the Rust `examples/`. It is the only source of sample text: the web build generates the Editor's sample workspace and the Toolbox's sample sets from it, and the sample strings leave the app code. The Toolbox sample sets become a short list of the folder's paths per set (label and paths), plus a new "All formats" set.
- The existing sample text may be rewritten freely; nothing outside the sample depends on its wording. The reasoning tour is kept as it is.
- One domain runs through every file (people, organisations, equipment), so that the same terms appear in several formats. The target layout:

  | Path | Shows |
  |---|---|
  | `start-here.ttl` | The tour: numbered steps, each naming the file to open and what to try. |
  | `turtle-lsp.json` | One visible setting (an opt-in lint), so project settings show an effect. |
  | `catalog-v001.xml` | An import IRI mapped to a local file. Read by VS Code and Neovim only; the browser does not fetch imports (see Out of Scope). |
  | `prefixes.ttl` | Prefixes for every headerless file below it. |
  | `ontology/core.ttl` | Turtle ontology with `owl:imports` of `legacy.rdf`; one deliberate mistake. |
  | `ontology/labels.ttl` | Labels for the Labels toggle. |
  | `ontology/legacy.rdf` | RDF/XML. |
  | `ontology/units.ofn` | OWL Functional. |
  | `ontology/equipment.owx` | OWL/XML. |
  | `shapes/person.ttl` | SHACL core. |
  | `shapes/rules.ttl` | A SHACL-SPARQL constraint. |
  | `data/people.ttl` | Data that breaks each shape once. |
  | `data/people.nt` | N-Triples. |
  | `data/graphs.trig` | TriG, one named graph per year. |
  | `data/hr.nq` | N-Quads. |
  | `data/carol.jsonld` | JSON-LD. |
  | `queries/people.rq` | SELECT. |
  | `queries/anyone-idle.rq` | ASK. |
  | `queries/org-chart.rq` | CONSTRUCT. |
  | `queries/alice.sparql` | DESCRIBE, in the `.sparql` extension. |
  | `queries/move-to-acme.ru` | An update: checked and formatted, not run. |
  | `reasoning/…` | The existing twelve reasoning files. |

- Each deliberate mistake has a comment above it that names the problem and the fix, in formats that have comments. JSON-LD has none, so the JSON-LD file stays free of mistakes.
- The sample has a list of the problems it promises: for each file, the diagnostic codes it must report and how many of each. Every other file must report none. The list lives in the sample folder as data.
- The sample marks its files as sample files for the "Remove sample files" decisions above.

### `turtle-lsp.json` in the browser

- The browser server takes the settings file from the open document named `turtle-lsp.json` at the workspace top, instead of reading it from disk. The layer order stays as it is: the file, then the editor's settings. A change to the document (save, import, removal) goes through the same relayer-and-commit step as a change on disk, and an invalid file gives the same warning.
- The Editor's import filter accepts `turtle-lsp.json`, and the Explorer shows it. Other `.json` files stay out.
- The Toolbox does not read `turtle-lsp.json`; its settings stay in its own panel.

### Run query lens

- The Editor keeps the server's "▶ Run query" lens instead of dropping it, and maps the lens's run-query command to the query pane's run, with the pane's Inferred choice. It is the same action as the Run button and Ctrl/Cmd+Enter, so the three cannot disagree. Updates get no lens, as on the server today.
- VS Code for the Web keeps Run query off; this changes only the browser Editor.

## Testing Decisions

- A good test drives the product through its outside: a request to the engine and its JSON answer, a page in headless Chrome and what the user sees and can click, a file the build writes. No test reads internal state of a module, and none asserts on markup it does not need (look for the role, label or text the user sees).
- **Seam 1: the engine API**, tested in Node through the built wasm, as the existing engine tests do. Covers: `query` with each export format matching the CLI's output for the same query. Prior art: the engine tests and the JSON-LD engine tests.
- **Seam 2: the pages in headless Chrome**, as the existing Toolbox and Editor browser tests do. Toolbox: remove sample files, own files replace an untouched sample and Undo brings it back, an edited sample file is kept, Run shows a table / yes-no / Turtle, Cancel stops a slow query, export downloads, a `.ru` shows its message. Editor: Remove Sample Files keeps imported files, the origin survives a reload, an old stored workspace loads with all files kept, the confirmation counts files and Cancel and Escape change nothing, "Export as zip first" exports then removes, the first-visit dialog fits a phone viewport, a phone gets the Toolbox card instead of a redirect, query results export. Prior art: the Toolbox browser tests, the Editor workspace and query tests, and the phone-viewport test.
- **Seam 3: what the site build writes.** Every page definition produces a page with its title, description, canonical address, preview tags and structured data; the sitemap lists exactly the generated pages; every generated page passes the content security policy test. Each code in the codes table has an examples entry, and running each example through the engine reports that code while its fixed input does not. Prior art: the content security policy tests and the tests that check one table against another (the file extension table against the watcher glob).
- The native `codeDescription.href` is checked with the existing LSP client test harness: one diagnostic's link names its code's page.
- **The sample's promised problems** are checked at the CLI: `check` on a copy of the sample folder (in a temp folder, never in place) reports exactly the codes and counts the sample's list promises, file by file. This also proves VS Code and Neovim users get the same problems. Prior art: the CLI tests.
- **The sample in the browser** (seam 2): the Editor opens on a workspace that holds every file type in the sample; the Toolbox "All formats" set loads every format; the generated sample matches the folder, file for file.
- **`turtle-lsp.json` in the browser** (seam 2): importing a workspace whose `turtle-lsp.json` turns on an opt-in lint shows that lint's problem; editing the file to turn it off removes the problem on save; an invalid file shows the warning; the settings panel overrides the file.
- **Run query lens** (seam 2): the Editor shows "▶ Run query" above a query and none above an update; clicking it opens the results pane with the answer the Run button gives.

## Budgets (pass/fail)

- The engine's gzip size stays within `WASM_GZIP_BUDGET`; the web build fails over it, and the budget is not raised.
- `npm run test:latency` passes unchanged: no keystroke or diagnostics latency row moves past its budget.
- The Toolbox, the Editor and every generated page make no request outside the site's own origin (the content security policy tests).
- Opening the Toolbox or a tool page fetches the engine once; the Run SPARQL worker adds no engine download before the first Run.

## Principles

- **redesign-from-first-principles**: the settings layer reads `turtle-lsp.json` from a document source designed in, not a browser special case bolted onto the disk path (ticket 02); the sample is a data folder, not strings (03).
- **subtract-before-you-add**: the sample strings leave the app code (03); the Editor's lens filter goes (04).
- **foundational-thinking, model-the-domain**: a file's origin is one field (sample or own, and "untouched" is derived), not a second boolean to keep in step (05, 06).
- **type-system-discipline**: the export format and the settings source are enums parsed once at the boundary (01, 02).
- **boundary-discipline**: the engine's JSON requests, `turtle-lsp.json` text and the page definitions are validated where they enter (01, 02, 07, 08).
- **experience-first**: the confirmation, the empty states and the Run results get finished details: named buttons, counts, Escape, focus (05, 06).
- **separate-before-serializing-shared-state**: slices own disjoint files; the lock files and their hunks are named in the tickets README.
- **build-the-lever, encode-lessons-in-structure**: the sample's promised-problems test (03), the code examples test (07) and the page generator (08) are levers, not hand checks.
- **explain-the-number**: the engine size delta and the latency rows are reported with what limits them (close-out).

## Out of Scope

- **Links that carry the files (state in the URL).** Decided against; not part of this work.
- Any feature that uses the network: import from a URL or a gist, queries against public endpoints.
- **Converting between RDF formats** (a Convert tab, a `convert` engine op, a general N-Triples/N-Quads writer). It needs exploration first; tracked in its own issue, #159.
- N-Triples export of CONSTRUCT results: it waits on the same N-Triples writer.
- Offline use as an installable app (service worker, manifest), an embeddable widget, an examples gallery, graph image export, prefix lookup.
- Load-time work on the engine (streaming compile, sharing the compiled module with the query worker, hashed engine file names).
- Editor gaps not named above: Go to Type Definition and Go to Implementation, the missing settings in the settings panel.
- `catalog-v001.xml` in the browser: the browser loads no imports, so a catalog has nothing to map there.
- The "▶ Run query" lens in VS Code for the Web.
- Richer SHACL reports (shape, path, value, `sh:ValidationReport` export).
- A custom domain or a different host.
- Running SPARQL updates.

## Further Notes

- Suggested order, each its own PR: (1) the "▶ Run query" lens in the Editor; (2) `turtle-lsp.json` in the browser; (3) the sample workspace folder, its generation and its promised-problems test; (4) sample removal, confirmation and the phone dialog; (5) Run SPARQL and export in the Toolbox, with Editor export; (6) generated tool pages, metadata, sitemap and the phone card; (7) code pages and `codeDescription`.
- (3) comes before (4) so that the sample-file marking is built once, on the generated sample.
- Every generated page and the front page keep the "Private by design" promise visible: nothing leaves the tab.
- The engine file is at its gzip size budget. Export should add little code, since it reuses the query renderers; the build's size budget check stays as it is.
