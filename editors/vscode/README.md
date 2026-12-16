<p align="center"><img src="https://raw.githubusercontent.com/abhishekkundu25/turtle-lsp/main/assets/logo.png" alt="turtle-lsp" width="640"></p>

# Turtle RDF Language Server for VS Code

Language support for Turtle (`.ttl`), TriG (`.trig`), N-Triples (`.nt`),
N-Quads (`.nq`), JSON-LD (`.jsonld`), SPARQL (`.rq`, `.sparql`, `.ru`) and
OWL files (`.owl`, `.rdf`, `.ofn`, `.owx`). The language server,
[turtle-lsp](https://github.com/abhishekkundu25/turtle-lsp), is written in
Rust. After a keystroke in a 30,000-line file, new diagnostics arrive in about
5 ms.

Try it in your browser first, with nothing to install: [RDF Editor](https://abhishekkundu25.github.io/turtle-lsp/).

<p align="center"><img src="https://raw.githubusercontent.com/abhishekkundu25/turtle-lsp/main/assets/demo.gif" alt="Editing RDF in the browser: SHACL errors as you type, completion from the shapes, rename across files, a quick fix, and a SPARQL query with its results" width="900"></p>

It passes the W3C test suites: Turtle, TriG, N-Triples and N-Quads 1137/1137,
SPARQL 1.1 and 1.2 syntax 425/426, SHACL Core 98/98, SHACL-SPARQL 23/23.

## Features

- **Error checking as you type.** Syntax errors with recovery, so one mistake does not hide the rest of the file. Undeclared, unused and duplicate prefixes, invalid IRIs and language tags.
- **Vocabulary checks.** Unknown or deprecated terms in 80+ vocabularies (rdf, rdfs, owl, skos, sh, dcterms, foaf, schema.org, prov, sosa, qudt and more), with "did you mean" fixes. The check matches the namespace IRI, not the prefix, so your own `ex:` is never checked against the wrong vocabulary. It also flags terms in your own namespaces that nothing describes, which are often typos.
- **SHACL validation** against the shapes in your workspace, about a second after you stop typing and on save. SHACL Core and SHACL-SPARQL. It also reports mistakes in the shapes themselves.
- **Completion** of prefixes and terms. Type `Pers` to get `foaf:Person`. Classes come first after `a`, and properties that your shapes require or whose `rdfs:domain` fits come first. Accepting a term adds its `@prefix` line.
- **`owl:imports`** from the workspace, a `catalog-v001.xml` or the cache, so imported terms complete, hover and validate. A quick fix fetches an unresolved web import and caches it.
- **Hover** with label, comment and types, and label inlay hints for opaque IRIs.
- **Navigation.** Go to definition, type definition, implementations, type hierarchy, references and document highlight.
- **Rename across files**, including a prefix shared through `prefixes.ttl`.
- **Formatting** that keeps comments and statement order and never changes the graph.
- **Quick fixes.** Add one or all missing prefixes, remove an unused prefix, fix a misspelled term, organise prefixes, shorten or expand an IRI.
- **Highlighting** of RDF 1.2 (triple terms, reifiers, annotations), and semantic highlighting of classes, properties, individuals, datatypes and deprecated terms.
- **Outline, workspace symbol search and folding.**
- **Workspace graph.** "Turtle: Show Workspace Graph" draws the workspace as one graph, with filters, search and a class tree. Click a node to go to its definition.

  <img src="https://raw.githubusercontent.com/abhishekkundu25/turtle-lsp/main/assets/graph-view.gif" alt="The workspace graph of a small class hierarchy: rdf:type edges turned on, zoom and pan, a search that selects ex:rex and lists its links, its focus view, and the class tree" width="760">

## Reasoning

[TurbOWL](https://github.com/abhishekkundu25/turbowl), an OWL 2 RL reasoner,
reasons over your workspace in the background. It is on by default.

- Hover on a resource lists its inferred types. Each type has a proof with one W3C rule per step, and each triple in the proof links to its line.
- With `turtle.reasoning.diagnostics` on, contradictions such as a member of two disjoint classes show as diagnostics.
- **▶ Run query** can include inferred triples.

<p align="center"><img src="https://raw.githubusercontent.com/abhishekkundu25/turtle-lsp/main/assets/hover-proof.gif" alt="Hovering ex:rex in a Turtle file: its inferred types ex:Mammal and ex:Animal, each proved by the W3C rule cax-sco from triples linked to their lines; then ex:alice, an ex:Person by the domain of ex:owns, and a click on a proof's link that goes to its line" width="760"></p>

## SPARQL

Queries and updates (SPARQL 1.1 and 1.2) get the same checks, completion,
hover, navigation, rename, formatting and quick fixes as Turtle. The editor
also reports a projected variable that the `WHERE` clause never binds. Renaming a term in a
Turtle file renames it in your queries too, and the other way round.

**▶ Run query** above a query runs it over your workspace files, unsaved edits
included. The results open in a panel beside the query, where you can sort
them, copy them or export them as CSV or JSON. The Inferred choice reruns the
query with or without TurbOWL's inferred triples. A query stops at a time
limit and a row limit. The extension never contacts an endpoint and never runs
updates.

<p align="center"><img src="https://raw.githubusercontent.com/abhishekkundu25/turtle-lsp/main/assets/sparql-reasoning.gif" alt="A SPARQL query for the resources of type ex:Animal: with Inferred off it returns no rows, as no file says so; with TurbOWL's default rules it returns ex:polly, ex:rex and ex:tom, and the results say they include 12 inferred triples" width="760"></p>

## Other formats

- **N-Quads** files get what N-Triples files get: syntax errors per line, hover, navigation, an outline grouped by graph, and formatting.
- **JSON-LD** files keep VS Code's JSON highlighting and add `@context` errors, undefined keys, SHACL results, completion from the context, hover, navigation, rename and formatting. Common contexts (schema.org, ActivityStreams, Verifiable Credentials, DID) come with the extension. It fetches other remote contexts only with `turtle.imports.network` on.
- **RDF/XML, OWL Functional syntax and OWL/XML** files join the workspace. Their triples count in your other files, in queries, validation, reasoning and the graph. They get hover, navigation, the outline, folding, problems, completion (press Ctrl+Space inside an attribute value) and rename, but no formatting or quick fixes. When a rename cannot rewrite every use exactly, it stops and names the file, line and reason.
- `.owl`, `.rdf` and `.owx` files keep VS Code's XML language. The extension maps `*.owx` to XML by default, and your own `files.associations` entry replaces that. Open the folder, not the single file: the extension does not start for one of these files opened on its own.

## Project prefixes

Put a shared prefix header in a `prefixes.ttl`. Every Turtle file and SPARQL
query in that folder or below can use its prefixes. You can also set
`turtle.prefixes`.

## Settings

The settings you are most likely to change:

- `turtle.prefixes`: prefixes for every file, such as `{ "ex": "http://example.org/" }`.
- `turtle.shacl.enabled`, `turtle.shacl.onType`: SHACL validation, and validation while you type. Both are on by default.
- `turtle.reasoning.rules`: `off`, `default` (the default) or `complete` (every W3C OWL 2 RL rule, slower).
- `turtle.reasoning.diagnostics`: show reasoning findings as diagnostics. Off by default.
- `turtle.lint.ignore`, `turtle.lint.enable`: turn checks off, or turn on the ones that are off by default, such as `missing-label`.
- `turtle.imports.network`: fetch `owl:imports` and JSON-LD contexts over the network. Off by default, and always off in untrusted workspaces. See [Network access](https://github.com/abhishekkundu25/turtle-lsp#network-access).
- `turtle.query.reasoning`: where the Inferred choice of **▶ Run query** starts.
- `turtle.diagnostics.workspace`: also check the files that are not open. Off by default.
- `turtle.format.lineWidth`: line width for formatting. 100 by default.
- `turtle.server.path`: run another `turtle-lsp` binary. User settings only.

The Settings editor lists every `turtle.` setting with its description.
The settings apply to the whole window: in a multi-root workspace, set them
in your user or workspace settings, not per folder.

A project can set the same options in a
[`turtle-lsp.json`](https://github.com/abhishekkundu25/turtle-lsp#settings-file-turtle-lspjson),
and your own settings override it. That file cannot turn on network access or
raise the query, SHACL and reasoning limits. VS Code completes and checks the
file against the extension's JSON schema. In an untrusted workspace,
`turtle.server.path`, `turtle.imports.network`, `turtle.query.*`,
`turtle.shacl.maxTriples`, `turtle.reasoning.maxTriples` and
`turtle.diagnostics.workspace` come from your user settings only.

## In the browser (vscode.dev, github.dev)

Press `.` on a GitHub repository, or open a folder in vscode.dev, and the
server runs in the browser tab as WebAssembly. Your files stay in the browser.
The language features, SHACL validation, the workspace graph and **▶ Run query** work there,
with these limits:

- The extension does not fetch `owl:imports` from the web.
- It reads at most 2,000 files and 50 MB of RDF, and says how many files it read.
- It reads `turtle-lsp.json` only at the root of the first folder (with the same limits and warnings as on the desktop).
- It reads a folder you add after the start only after **Turtle: Restart Language Server**, which also drops the files of a folder you removed.
- `turtle.server.path` does not apply.

## Other editors

Install this extension from the VS Code Marketplace or from Open VSX
(VSCodium, Cursor, Windsurf). The same server works in Neovim and any other
editor with Language Server Protocol support. See the
[project README](https://github.com/abhishekkundu25/turtle-lsp#readme) for
setup.
