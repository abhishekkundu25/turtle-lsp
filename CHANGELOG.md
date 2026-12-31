# Changelog

## Unreleased

### Changed

- **`check` and a save no longer walk every folder for XML catalogs when all
  imports are ontologies of the workspace.** `check` of 5,000 folders with
  such imports takes about half the time (176 to 94 ms).
- **Completion in a SHACL query takes the same time however long the query
  is**: 0.3 ms for 200 items in a 12 KB `sh:select`, from 1.3 ms. The string
  literal is checked once, not once for each item. A literal with a bad escape
  takes no edit now, also one that would replace the escape.
- **Opening and editing an OWL Functional or OWL/XML document does less
  work**: the axioms are read in one pass, and an OWL/XML edit makes about a
  fifth fewer allocations. A `Declaration` past a size limit no longer takes
  the definition from an axiom before it.
- **The index holds each fact of a file once**, in less memory.
- **Answers are written in the order of their types, not sorted by key.** The
  files of a rename can come in another order each time; neither JSON nor LSP
  gives them one.
- **The browser clients update one copy of a text less for each keystroke.** A
  page that uses `LspClient` of `web/app/editor-lsp.js` now passes a function
  that gives its open documents.
- **TurbOWL 0.2.4.** The reasoner is TurbOWL 0.2.4 (was 0.2.3). 0.2.4
  repairs a closure after a removal instead of reasoning again, for an
  embedder that keeps a reasoner between runs; the editor makes a new one
  for each run, so its results and speed are unchanged.

### Fixed

- **The VS Code extension bundles minimatch 11.0.25**, which fixes the
  denial-of-service advisory GHSA-p9q2-3w37-w9wr (slow compile of some
  patterns) in minimatch before 11.0.25.

## 0.27.1 — 2026-12-24

The server is the same as in 0.27.0. This release brings it to JetBrains
Marketplace, which refused the 0.27.0 plugin. If you update from 0.26.0, read
the upgrade notes of 0.27.0 first:
https://github.com/abhishekkundu25/turtle-lsp/releases/tag/v0.27.0

### Fixed

- **The JetBrains plugin can be published again.** Its change notes held the
  whole changelog section of the version, 97,491 characters for 0.27.0, and
  the Marketplace accepts 65,535. They now hold the first 10,000 and a link
  to the release. CI checks the plugin against the Marketplace's rules on
  every pull request.

## 0.27.0 — 2026-12-23

Fixes from a second audit of the whole code: rename, `check --fix`, SHACL,
completion, imports and the editor plugins. `check` of a workspace with
shapes takes about 15% less time.

### Upgrade notes

These changes can alter the result of a CI run or a script that worked with
0.26.0. The details are under Changed.

- **`check` and `format` exit with 2 when a file you name is not RDF or
  SPARQL** (`check notes.txt`). They exited with 0. If a hook passes every
  changed file, pass only the RDF and SPARQL files. A folder scan still
  skips other files.
- **With `reasoning.diagnostics` on, `check` reports the contradictions the
  editor shows** and exits with 1. To leave them out, turn the setting off or
  give `--ignore` their `turbowl/` codes.
- **`check --fix` no longer adds a prefix to a JSON-LD `@context`.** Add
  `--unsafe-fixes` for that. `--select`, `--ignore` and `--min-severity` now
  limit the fixes too.
- **Some files that passed now get an error or a warning**: a SHACL
  parameter or path that cannot be read (`shacl-failure`,
  `shacl-invalid-path`), attributes on `rdf:RDF`, and
  `rdf:Description` as an attribute.
- **`shacl.maxTriples: 0` and `reasoning.maxTriples: 0` mean no limit.** They
  skipped the run. Use `shacl.enabled` or `reasoning.rules` to turn it off.
- **VS Code: 13 server settings are per window, not per folder.** The value
  of one folder in a multi-root workspace had no effect. Set them in the
  user or workspace settings.
- **Only a file named exactly `prefixes.ttl` supplies prefixes**, also on
  macOS and Windows.
- **A cached JSON-LD import is fetched again.** Offline, it is unresolved
  until then.
- **`turtle/graph` gives blank nodes and literals other ids.** A client that
  stores the ids has to read them again.
- **The Rust crate no longer exports `cli::USAGE` and
  `features::refactor::apply`.**

### Changed

- **A SHACL query gets SPARQL completion while its string is not yet
  closed.** In `sh:select """SELECT $this WHERE { $this ex:p ?o . FI`, with
  no closing quotes yet, `FILTER` is offered first, as in a closed string.
  The query is read from the opening quotes to the cursor, so the Turtle
  after it is not taken for the query; a short string still ends at its
  line. Before, such a string got no completion.

- **The server and `check` are faster than before the fixes of this
  release.** The workspace index is ready about 20% sooner (the threads of
  a parallel parse no longer wait on one lock for the IRIs every statement
  repeats), a keystroke in a big file is answered 12 to 21% sooner,
  JSON-LD key completion over a large workspace is 13 to 19% faster, and
  `check` of a workspace takes 15% less time. `--version` and `--help` no
  longer start the thread pool.

- **Neovim gives a file outside any project a server of its own.** A file
  with no `turtle-lsp.json`, `.git` or `prefixes.ttl` above it shared one
  server with every other such file, so a rename in one edited the others.
  The server of such a file stops when its last buffer leaves it: when you
  close the buffer, or save it into a project.
  <!-- B2/T9/b2-T9-1 -->
- **In Neovim, a buffer saved into another project (`:saveas`, `:file`)
  moves to that project's server.** It stayed with the server of the old
  project, so a rename edited the old project and missed the new one.
  <!-- B2/T9/b2-T9-17 -->
- **Neovim's `build.lua` replaces the server only with one that runs.** It
  runs the new binary's `--version` before it moves the binary into `bin/`,
  and prints the version it installed. A binary that fails stays out, the
  old server stays, and the install fails. It used to replace the server
  and report success.
  <!-- B2/T9/b2-T9-6 -->
- **Neovim on Windows ARM64 downloads the published server.** `build.lua`
  asked for Rust to build one, though the release has a Windows ARM64
  archive. It also reads the machine name in any letter case.
  <!-- B2/T9/b2-T9-4 -->
- **A rerun in the JetBrains Query Results tab cancels the run before it.**
  Only the newest run's result is shown, as before; the older query no
  longer runs on in the server.
- **A configured JetBrains server path that cannot run is an error** that
  names the path, as a path that does not exist already was. The plugin
  made such a file executable; it now changes the mode only of the server
  it bundles. A `turtle-lsp` on `PATH` that is not executable is skipped,
  so a working one later on `PATH` is used.
  <!-- B2/T9/b2-T9-13 -->
- **`install.sh` prints the whole path it installed to.** Under `dash`
  (the `sh` of Debian and Ubuntu), a `\c` in the path cut the line short.
  <!-- B2/T9/b2-T9-9 -->
- **`format` and `check --fix` no longer sync each file to disk** before
  they rename the new text over it. The rename still replaces a file in
  one step, so a reader sees the old text or the new; only a power loss
  just after the run can lose the new text. Rewriting many files is much
  faster.
- **A `file:` URI with a query or a fragment is a view of its file**, such
  as the `a.ttl?revision=1` an editor opens for a diff. A view gets its own
  diagnostics, hover and formatting from its own text, and adds nothing to
  the workspace: rename, references, reasoning and SHACL read the file, not
  the view. Rename is not offered in a view, and a rename never edits
  one. Find References that starts in a view still finds the uses in the
  workspace's files.
- **Graph focus and layout now stay with blank nodes and literals** when
  you add another document or change the file filter. Their `turtle/graph`
  ids have changed. The first time you reopen a graph saved by an older
  version, the view cannot restore focus or positions for those nodes.
  <!-- A1/S10/S10-4 -->
- **JSON-LD parses faster.** On a 30,000-line document a parse takes about
  15% less time and makes 18% fewer allocations, and a keystroke about 11%
  less time. An object with no duplicate key is read without a copy of its
  member list, a node skips the type-scoped contexts when no term has one,
  and the references of a document in the usual layout need no sort. The
  line index of a file in any format is built about 40% faster.
- **`shacl.maxTriples: 0` and `reasoning.maxTriples: 0` mean no limit**, as
  the settings' descriptions and the README said. A `0` skipped every
  validation and every reasoning run. In `turtle-lsp.json` a `0` counts as
  past the default, like any value that would raise the limit: the default
  stays, and the warning names the key.
  <!-- B1/S9/B1-S9-2 -->
- **The thirteen server settings of the VS Code extension are per window.**
  VS Code offered `inlayHints.labels`, the `shacl.*`, `reasoning.*` and
  `lint.*` settings, `imports.unresolved`, `format.lineWidth` and
  `codeLens.references` per folder, but the server has one set of settings
  for its session, so a value set for one folder of a multi-root workspace
  was ignored. Set them in your user or workspace settings.
  <!-- B2/T8/b2-T8-9 -->
- **▶ Run query works in VS Code for the Web.** The lens was hidden there,
  though the server answers the run with the result object that the Query
  Results panel shows.
  <!-- B2/T8/b2-T8-1 -->
- **VS Code for the Web reads `turtle-lsp.json` with the server's own
  reader**, so the browser has the desktop's limits, merges and warnings.
  The extension's own copy of the reader is gone. It kept only one of the
  lint lists when a file had both the nested form and the dotted one
  (`"lint": {"ignore": […]}` and `"lint.ignore"`), and diagnostics that
  the file turned off came back.
  <!-- B2/T8/b2-T8-11 -->
- **A client that cannot take code actions as literals gets no code
  actions.** It declares no `codeActionLiteralSupport` and runs commands
  only, so the actions it got did nothing. The server now offers no
  code-action provider to it and answers `textDocument/codeAction` with an
  empty list. VS Code, Neovim and the browser editor take literals and see
  no change.
  <!-- B2/T6/b2-T6-4 -->
- **SHACL results and reasoning findings move with the text.** A run reads
  the text at its start; when you type before the next run, each result now
  moves with the text before and after your edit, and a result inside the
  edited part is left out until the next run. They were published at their
  old ranges, on another statement's line or past the end of the document.
  The related-information links and the line numbers in a reasoning
  message stay where the run put them until the next run.
  <!-- B1/S10/S10b-5, B1/S7/B1-S7-10 -->
- **Requests sent beside a hover on a term still being proved are answered
  at once.** The server waited up to 200 ms for the proofs before it read
  them; the hover itself still comes when the proofs do.
- **An edit of a SPARQL query no longer starts a SHACL validation.** A
  query adds no triples to validate.
- **A line ends at `\n`, `\r\n` or a lone `\r`, everywhere.** The lexers
  already read a lone CR as a line end; the N-Triples line rule, comments,
  the syntax sniffer, the position of a `query` syntax error, formatting,
  folds and the outline now read it so too, in Turtle and in SPARQL. A
  file with CR-only line ends gets the same results as the same file with
  `\n`. The fixes this brings are listed under Fixed.
- **A `didChange` with a lower version than the document's is refused.**
  It used to replace the newer text. A change with the same version is
  still taken, and the result ID of pulled diagnostics counts the changes
  the server took since the open, so the second change gets new
  diagnostics, not `unchanged`.
  <!-- B2/T6/b2-T6-8 -->
- **A position past the end of its line is the end of the line.** A
  ranged change whose column is past its line, up to 4294967295, applies at
  the line's end. The server dropped such a change without a word, and its
  text was no longer the editor's.
  <!-- A1/S9/S9-3 -->
- **SPARQL files are read in any letter case of their extension**, as
  every other kind of file already was: `q.RQ`, `q.Sparql` and `u.RU` are
  queries for the server, `check` and the browser. Only
  `catalog-v001.xml` is matched as written.
- **Only a file named exactly `prefixes.ttl` supplies prefixes**, on every
  volume. On macOS and Windows a `Prefixes.ttl` supplied prefixes, but no
  change to it reached any file, and `check` gave other results than on
  Linux. A link named `prefixes.ttl` still counts.
  <!-- B1/S9/B1-S9-1 -->
- **Files that are not open take the prefixes of the saved
  `prefixes.ttl`.** An open document takes the prefixes of an open
  `prefixes.ttl` as you type; a save reads the file. A closed file indexed
  again while `prefixes.ttl` had unsaved edits took the unsaved prefixes,
  and the closed files beside it kept the saved ones.
  <!-- B1/S9/B1-S9-5 -->
- **Neovim attaches to every file turtle-lsp reads, in any letter case,
  and reads no modeline in any of them.** `.ru` stays Ruby, as before.
  `data.NQ` or `a.OFN` got no file type and no server. A literal such as `"see ex:Book"` in a `.nt`,
  `.nq` or `.jsonld` file raised E518 on open, and so did `@prefix ex:` in
  a `.OWL` file. A file type you set yourself for a lower-case extension
  still wins.
  <!-- B2/T9/b2-T9-2, B2/T9/b2-T9-3 -->
- **VS Code for the Web reads the JSON-LD contexts its documents name.**
  A document with `"@context": "ctx.json"` reported `jsonld-context` and
  `jsonld-undefined-term` in the browser and nothing on the desktop. The
  extension now reads the local `@context` and `@import` files that a
  document names, within the same file and size limits, and reads one
  again when it changes. A `.json` file is read only as such a context; its
  own diagnostics are not shown.
  <!-- B2/T8/b2-T8-10 -->
- **The browser Editor gives a file the kind the Toolbox gives it.** It
  opens a `.json` file as JSON and `catalog-v001.xml` as XML, where it
  used to open both as Turtle, and `q.RQ` is a query on both pages.
  <!-- B2/T10/b2-T10-15 -->
- **A clean `check` of many files takes time in proportion to their
  number.** Each file looked at every other for changes, twice for JSON and
  SARIF output. On 16,000 one-comment files `check` took 1.0 to 1.45 s and
  now takes 0.3 to 0.45 s.
  <!-- B2/T5/b2-T5-9 -->
- **Edits are applied in time in proportion to the batch.** A batch of
  replacements on one long line (what Replace All sends) took time
  quadratic in its size with UTF-16 positions, and an edit that keeps the
  length moved every later line start.
  <!-- B2/T4/b2-T4-1, B2/T4/b2-T4-2 -->
- **A rename is checked before it is returned.** The server applies the
  rename to a copy of each document it edits, and of each document that
  reads a prefix or a JSON-LD context through one it edits, and reads the
  copies again. When one of them would say something other than before,
  with the new name in place of the old, or would get a new syntax error,
  the whole rename is refused with the file, the line and the reason, and
  no file changes. Before, a JSON-LD rename could turn another node's
  literal into a resource, make an ordinary term a prefix, or change an
  unrelated property, with no message.
  <!-- B2/T1/b2-T1-8, B2/T1/b2-T1-9, B2/T1/b2-T1-2 -->
- **A rename of an IRI that a document says with no text is refused**, and
  the message names that document. Such an IRI is RDF's or XSD's: `a` for
  `rdf:type`, the datatype of a plain or numeric literal, `rdf:first`,
  `rdf:rest` and `rdf:nil` of a collection, `rdf:reifies` of a reified
  triple, JSON-LD's `@type` and native values. A rename edited the
  written uses and left these. In a query the rule reads tokens, so a
  rename of `xsd:integer` is refused while any query of the workspace
  holds a number (`LIMIT 10` too), and a rename of `rdf:first` while any
  query holds a parenthesis.
  <!-- B1/S8/B7 -->
- **A SHACL parameter that cannot be read is a `shacl-failure`, and a
  path that cannot be read is a `shacl-invalid-path`.** The validator
  dropped such a parameter without a word, or read it as another one.
  `sh:maxCount -0` and a count past 2^64 turned the constraint off; they
  are now zero and the largest count. A count that is no integer (`1.0`,
  `"five"`) is a failure. `sh:in "a"` (not a list) made every value a
  violation. `sh:nodeKind sh:NodeShape`, `sh:datatype "xsd:integer"`,
  `sh:closed "true"`, a literal `sh:qualifiedValueShape` and a literal
  member of `sh:and`, `sh:or` or `sh:xone` were dropped. Each is now one
  `shacl-failure` warning on its triple, and the shape is not fully
  validated. A path list of one member, a list that does not end, or a
  path node with two operators was checked as another path and gave data
  violations. It is now a `shacl-invalid-path` error, as other paths that
  cannot be read already were.
  <!-- A1/A4/A4-11, A1/S7/S7-9, B1/S7/B1-S7-2, B1/S7/B1-S7-3, A1/A4/A4-03 -->
- **A class with an explicit target gets no implicit class target unless
  it is typed as a shape.** An `owl:Class` or `rdfs:Class` with, for
  example, `sh:targetNode` and a constraint, but no `sh:NodeShape` or
  `sh:PropertyShape` type, also validated every instance of the class. As
  SHACL says, the implicit class target needs a node that is a class and
  a shape by its type.
  <!-- A1/S7/S7-3 -->
- **A SHACL result's message is the shape's `sh:message`, else the SPARQL
  constraint's or validator's, else the component's** (SHACL 2.1.5). A
  SPARQL constraint with no `sh:message` did not use the shape's, and the
  `sh:message` of a SPARQL-based component was never used. A SPARQL
  constraint with its own message, under a shape with one too, now gives
  the shape's message; it gave the constraint's.
  <!-- B1/S7/B1-S7-6, A1/S7/S7-5 -->
- **The SHACL step budget no longer stops a large valid workspace.** Since
  0.8.0 each shape check counted as one step of the 40 million that one
  validation has. A million valid nodes with 45 property shapes used them
  up: validation stopped with a `shacl-failure`, and the shapes after it
  were not validated. Shape checks now count per focus node of a shape
  with a target: each focus node has its own 40 million. A focus node
  that uses them up is a `shacl-failure` warning on its shape, which
  stops there; the next shape is validated. Property path steps and the
  constraints that can cost more than their values keep the one budget of
  the validation. On the million nodes, validation now reports the one
  violation the data has.
  <!-- B1/S7/B1-S7-5 -->
- **`check` reports the reasoning findings the editor shows.** With
  `reasoning.diagnostics` on, the editor showed `turbowl/…` errors and
  `check` passed with exit 0. `check` now runs TurbOWL once over the
  workspace when the settings ask for its findings, and reports them with
  their `turbowl/<rule>` codes. A reasoning run cut short by
  `reasoning.maxTriples` or by its time limit is one `reasoning-skipped`
  warning, as a skipped SHACL run is `shacl-skipped`: `--min-severity`
  does not hide it, and it is on the same file in every `check` of the
  workspace. `--select` and `--ignore` take any `turbowl/` code, and
  `codes` lists `reasoning-skipped`, `turbowl/more` and
  `turbowl/internal`. With `reasoning.diagnostics` off, `check` does no
  reasoning, as before.
  <!-- B1/S10/S10b-3 -->
- **The note at the end of a long list of syntax problems has the
  severity of what it hides**, and says how many it hides: "500 more
  syntax problems are not shown". Past the first 1,000 problems, a
  document with only warnings got the error "More than 1000 syntax
  errors". `check` reports every problem, as before.
  <!-- B2/T5/b2-T5-6 -->
- **A SHACL-SPARQL target that selects nodes outside the data graph, or a
  `sh:target` with no query, is a `shacl-failure`.** The nodes outside
  the graph were dropped without a word, and a target with no `sh:select`
  of its own (a SHACL-AF target type) selected nothing. The failure says
  how many nodes were not validated.
  <!-- A1/A4/A4-10, A1/S7/S7-14 -->
- **SHACL compiles many qualified sibling shapes in linear time.** Each
  qualified child with `sh:qualifiedValueShapesDisjoint true` walked
  every property shape of every parent again, so the compile was cubic:
  0.14 s for 1,600 children, 0.85 s for 3,200. The siblings of a parent
  are now found once. On 3,000 qualified children, `check` retires 35
  times fewer instructions than before (0.44e9, not 15.3e9).
  <!-- A1/A4/A4-12 -->
- **SHACL compiles the shared shapes once for all TriG and N-Triples
  datasets.** Each dataset file built the shape model and compiled every
  shared shape again, and asked every shared document whether it has
  shapes. A dataset now reuses the shared compile unless it adds a shape
  triple. On 400 TriG datasets over 300 shared shapes, `check` retires
  2.9 times fewer instructions (0.93e9, not 2.70e9).
  <!-- A1/S7/S7-11, A1/S7/S7-12 -->
- **SHACL validation of large inputs does a little less work.** On 20,000
  nodes against 300 property shapes, `check` retires 2.8% fewer
  instructions; on 64,000 nodes against 45 property shapes, 1.2% fewer.
- **A term's kind comes from the meta-classes of its types, not from how a
  type's name ends.** An instance of `ex:BusinessClass` or of
  `ex:RentalProperty` was shown as a class or a property in the outline,
  workspace symbols, the type hierarchy, completion and the graph view. A
  term's kind now comes only from the RDF, RDFS, OWL, SKOS and SHACL
  meta-classes among its types and from its `rdfs:subClassOf` and
  `rdfs:subPropertyOf` statements; an instance of any other class is an
  individual. A term with no type that is the subject of `rdfs:subClassOf`
  is a class, also in OWL Functional and OWL/XML completion.
  <!-- B1/S8/B6, A1/S10/S10-6 -->
- **`sh:datatype` accepts a vocabulary term only when its vocabulary types
  it `rdfs:Datatype`.** `sh:datatype foaf:Person` was accepted, as was every
  vocabulary class; it is now flagged. `geo:wktLiteral` and
  `rdf:PlainLiteral` are accepted. The schema.org list has no datatypes, so
  `sh:datatype schema:Date` is flagged too.
  <!-- A1/S7/S7-15 -->
- **The outline of a subject with many types stays small.** A subject's
  detail is its label, or else its first three types and `, … (+N)` for the
  others. Every statement of the subject repeated the whole type list: the
  outline of a 24 KB file that gives one subject 1,000 types, one per
  statement, was 11 MB of JSON, and is now 248 KB.
  <!-- A1/A4/A4-20 -->
- **Completion writes IRIs with many prefixes faster.** The shortener
  looks a namespace up, where it tried every prefix for every IRI. A word
  completed as an object with 40 more prefixes declared takes 9 ms where
  it took 23 to 30 ms (the median of ten benchmark runs each).
  <!-- B2/T2/T2-14 -->
- **`check --fix` and `check --format json` take linear time on many uses of
  an undeclared prefix** after an `@prefix` declaration. The keyword of the
  fix was searched for in all tokens, once per fix. On 40,000 uses,
  `check --format json` took about 6 s and now takes about 1 s.
  <!-- A1/S1/S1-5 -->
- **SPARQL diagnostics, the rewrite code actions and the SPARQL part of a
  term rename take linear time.** They built the prefix scope again from
  every earlier `PREFIX` line for each reference, so an update with a
  prologue before each of many operations, or a query with many prefixes
  and IRIs, took seconds.
  <!-- A1/S2/S2-1, A1/A1/A1-11, B2/T1/b2-T1-7 -->
- **More requests take linear time in their input**: Organise prefixes on
  thousands of declarations; OWL Functional completion with hundreds of
  OBO-style (`…/GO_`) prefixes, which now reads each namespace's terms once;
  Go to Implementation on a class with many instances; predicate completion
  and the semantic tokens of one token on a subject with thousands of
  types (the class limit of completion now applies to the direct types
  too); a CONSTRUCT result with many predicates on one subject; and a
  `turtle/query` over thousands of files, which is now accepted at once,
  so that a cancel can run.
  <!-- B2/T3/b2-T3-11, A1/A3/A3-10, A1/A5/A5-8, B2/T2/T2-15, B2/T4/b2-T4-5, A1/A1/A1-15, B2/T6/b2-T6-15 -->
- **A JSON-LD default language that is no language tag is a warning**
  (`invalid-language-tag`) at the tag, in a context or a term definition.
  Every string the language applied to left the graph without a word. The
  strings are still dropped, as JSON-LD 1.1 requires.
  <!-- A1/A2/A2-16 -->
- **Two different `@index` values for one JSON-LD node are an error**:
  `jsonld-context`, "conflicting indexes", at the second value, as JSON-LD
  1.1 says. They were accepted.
  <!-- A1/A2/A2-17 -->
- **The IRIs a JSON-LD parse makes have a budget**: 16 bytes per byte of
  text plus 1 MiB, as in RDF/XML and OWL. Past it, a value that needs a
  new IRI gives no triple, and the first one is a `jsonld-context` error.
  `check` on 160 KB of text (8,000 ids under an 8,000-byte namespace) held
  158 MB of memory; it holds 30 MB. An index or language map no longer
  copies an IRI for each item: 2,000 items under an 8 KiB namespace
  allocated 87 MB, against 5 MB under a short namespace.
  <!-- A1/A2/A2-14 -->
- **RDF/XML refuses `rdf:Description` as an attribute, and attributes on
  `rdf:RDF`.** `rdf:Description="…"` made a triple, with an `unknown-term`
  warning; it is now an error, as `rdf:li`, `rdf:RDF` and the withdrawn
  terms already were. On `rdf:RDF`, every `rdf:` attribute but
  `rdf:version`, and every property attribute, is now an error; they were
  accepted without a word. An error in a file blocks a rename there.
  <!-- A1/S4/S4-3, A1/S4/S4-4, A1/A2/A2-10 -->
- **An RDF/XML XML literal keeps its comments**, in their place, and
  writes a processing instruction in canonical form. Comments were
  dropped, so the literal's value changes.
  <!-- B1/S4/S4b-2 -->
- **RDF/XML text takes the `its:dir` in scope**, from the element or an
  ancestor, and `its:dir=""` takes it away, as RDF/XML 1.2 says. Only the
  element's own `its:dir` counted. oxrdfxml does not do this; the
  difference is listed in `src/rdfxml/grammar.rs`.
  <!-- A1/S4/S4-2 -->
- **RDF/XML reads elements nested up to 16,384 deep**, so a list of nested
  `rdf:rest` elements with more than 126 items is read whole. Elements past
  256 levels were skipped with an error. `rdf:parseType="Triple"` nests at
  most 128 levels; one deeper is an error. OWL/XML keeps the limit of 256.
  The `xml:base`s now count against the budget for IRIs (16 bytes per byte
  of text plus 1 MiB), as in OWL/XML, so nested ones cannot fill the memory:
  past it there is one error, and what needs a new IRI, or a base from a
  later `xml:base`, gives no triple.
  <!-- B1/S4/S4b-1 -->
- **An RDF/XML value with an entity reference left as written gives no
  IRI.** An undeclared, external or refused reference (`&ex;`) made an IRI
  with `&ex;` in it, as a subject or an object. The value now gives no
  triple, and the reference's error is the report. An external entity is
  reported where it is used ("the external entity &e; is not read"), so
  one that is declared and not used is no longer an error. An `xml:base`
  or `xmlns` with such a reference is not applied. The first declaration
  of an entity binds, external or not.
  <!-- A1/S4/S4-5 -->
- **An empty SPARQL query is refused as empty** by `query` and Run query:
  "there is no query to run". A text with nothing, a comment or only a
  prologue was refused as "SPARQL UPDATE is not supported".
  <!-- A1/S2/S2-6 -->
- **A project prefix whose namespace SPARQL refuses** (from `prefixes.ttl`
  or the `prefixes` setting) is a syntax error at each use, in the editor
  and in `check`, with the message `query` gives. `check` accepted such a
  query, and Run query refused it with the parser's raw message. One set-up
  of the parser serves the diagnostics, the formatter and `query`.
  <!-- A1/S2/S2-8 -->
- **OWL `rdf:langString` keeps its language.** In OWL/XML, with an
  `xml:lang` in scope, it is a string with that language. With none
  (always so in Functional syntax) it is an error at the string, and the
  axiom gives nothing. It became a string with no language.
  <!-- B1/S6/S6-N2, B1/S5/S5b-4 -->
- **`check --fix` fixes only what the run reports.** `--select`,
  `--ignore` and `--min-severity` now limit the fixes as they limit the
  report. `check --fix --ignore unused-prefix` removed the unused prefixes
  all the same, and `--unsafe-fixes --ignore unknown-term` still renamed
  terms.
  <!-- B1/S10/S10b-2 -->
- **A prefix added to a JSON-LD `@context` is an unsafe fix.** A plain
  `check --fix` no longer adds it. In a valid document, a compact IRI whose
  prefix the context does not define is an IRI with the prefix as its
  scheme, and the new prefix gives it another IRI. Use
  `check --fix --unsafe-fixes`, or the quick fix in the editor.
  <!-- B1/S10/S10b-8 -->
- **`check --fix` applies every fix that does not conflict in one round.**
  Two prefix declarations at one place counted as a clash, so a file with
  more than 20 undeclared prefixes kept some of them after the run, with no
  message. A Turtle, TriG or SPARQL file now gets all its declarations in
  one run. A JSON-LD `@context` still takes one new member per round, so a
  context with more than 20 undefined prefixes stops at the round limit.
  When a run ends with fixes still offered, it says so on stderr:
  `3 fixable problems left; run check --fix again`.
  <!-- A1/S10/S10-2 -->
- **`check --fix` with many fixes takes time in proportion to the file.**
  Each fix was compared with every other fix of its round, and each edit
  moved the rest of the file. On 40,000 labels with spaces at the ends,
  `check --fix --unsafe-fixes` runs a sixth of the instructions it ran,
  and takes 0.2 to 0.5 s in place of 1.5 to 5.3 s.
  <!-- B2/T3/b2-T3-12 -->
- **SPARQL quick fixes cost the same for each diagnostic.** The fixes of a
  query rebuilt the query's findings and "Add all missing prefixes" for
  each diagnostic. On a query with 20,000 findings, `check --format json`
  runs a thirty-fifth of the instructions it ran, and takes 0.3 to 0.5 s
  in place of 5 to 18 s.
  <!-- B2/T3/b2-T3-10 -->
- **The import quick fixes of a document take time in proportion to its
  imports.** Each unresolved import searched the triples from the start.
  The fixes of 8,000 unresolved imports took 2.3 s, and now take a few
  milliseconds.
  <!-- B2/T7/b2-T7-14 -->
- **A JSON-LD rename takes time in proportion to the uses in a file.** Each
  edit was compared with every edit before it. A rename of a term with
  20,000 uses in one file took 0.24 s, and now takes 8 ms. A rename that
  would write two texts at one place is refused; it kept the first one
  without a word.
  <!-- A1/A2/A2-15, A1/S3/S3-08 -->
- **An HTTP answer outside 2xx is not a document.** An import or a
  JSON-LD context that a server answered with, for example, a 300 was
  cached and read as the document, and the import was "loaded" with no
  terms. Such an answer is now an error, as a 404 is. The import stays
  unresolved, and nothing is cached. An empty `204 No Content` is still a
  document.
  <!-- B2/T7/b2-T7-7 -->
- **A JSON-LD import is read against the URL it came from, with its
  contexts.** A redirected JSON-LD import resolved its relative IRIs
  against the URL it was asked for, fresh and from the cache; it now uses
  the URL it was finally read from, as a Turtle import does. An import
  whose `@context` is a remote URL or a local file was "loaded" with no
  terms. It is now read with a context loader, as a workspace document
  is. The loader reads the import cache, the bundled contexts, then the
  web when the network is on. A relative context of a file that a catalog maps is
  found beside that file. A context that still fails makes
  the import an `import-truncated` warning with the context's message, or
  unresolved when no triple is left. Go to definition on a term of a
  cached JSON-LD import opens a copy whose terms keep their web IRIs.
  <!-- A1/S9/S9-4, A1/A5/A5-5, B1/S9/B1-S9-3, B2/T7/b2-T7-12 -->
- **A cached JSON-LD context has a file name of its own.** A context and
  an import of the same URL shared one cache file, so a cached context
  stood in for the ontology. A context is now cached as
  `<hash>.context.jsonld`; an import keeps `<hash>.jsonld`, and its `.url`
  file marks it as an import's copy. From a cache written by 0.26.0 or
  earlier, a context is still found under its old name, and a JSON-LD
  import is fetched again. Offline, it is unresolved until then.
  <!-- B2/T7/b2-T7-10 -->
- **A workspace ontology is imported with its project prefixes.** An
  import of a workspace Turtle or TriG file that uses the prefixes of
  `prefixes.ttl` or the `prefixes` setting was refused with syntax errors.
  The file is now read with the settings prefixes and the `prefixes.ttl`
  of its folder, as the workspace reads it. A change of the settings
  prefixes resolves the imports again.
  <!-- B2/T7/b2-T7-9 -->
- **A failed import of an import is shown on the import that leads to
  it.** When `A` imports `B` and `B`'s own import fails, the editor and
  `check` said nothing. `A` is now an `import-truncated` warning whose
  message names each failed import once, also through a cycle or past the
  depth limit.
  <!-- B2/T7/b2-T7-13 -->
- **The import statuses are matched in linear time.** Each import was
  compared with every status before it, so 20,000 local ontologies took
  0.6 s per pass. They now take about 1.4 ms.
  <!-- A1/A5/A5-13 -->
- **A file named on the command line that `check` or `format` skips makes
  the run exit 2**, as the help of both commands says. A named file that
  is not RDF or SPARQL (`check notes.txt`) exited 0. A file that a folder
  scan finds and skips is still left out without a word.
  <!-- A1/S10/S10-5 -->
- **`"x"@base`, `"x"@prefix` and `"x"@version` are language tags** in
  Turtle, TriG, N-Triples and N-Quads, also while you type. After a
  string they were read as a directive. After the version of a `VERSION`
  directive, which needs no dot, `@prefix` is still a directive.
  <!-- B1/S1/b1-S1-1 -->
- **`~ []` is a reifier.** An empty anonymous reifier (`ex:s ex:p ex:o
  ~ [] .`) was a syntax error, and the formatter refused it. Both accept
  it now. A reifier with properties in the brackets is still an error, as
  RDF 1.2 Turtle says.
  <!-- A1/S1/S1-4 -->
- **A reasoning contradiction is one finding, drawn on the term.** One
  contradiction gave four or five findings, some at the same place, and a
  finding could name one term twice ("x and x"). Findings are now one per
  rule and set of terms, and a finding with one term twice is dropped.
  In OWL Functional and OWL/XML, a finding on an axiom after the first of
  a statement is drawn on its term, not on the statement's subject.
  <!-- B1/S10/S10b-4, B1/S10/S10b-6 -->
- **OWL/XML warns when it removes dot segments from an absolute IRI.**
  `IRI="http://example.org/a/../E"` is read as `http://example.org/E`, as
  before, now with a warning that names both IRIs. The OWL API keeps the
  segments, so the two tools read different IRIs.
  <!-- B1/S6/S6-N3 -->
- **A label or comment is shown as text, not run as Markdown.** Hover,
  completion documentation and SPARQL hover rendered a `*`, `#`, `[x](y)`
  or `<b>` in a document's `rdfs:label` or `rdfs:comment` as Markdown. The
  text is now escaped, and a client that takes plain text gets it as
  written. The built-in vocabularies' comments stay Markdown.
  <!-- A1/S8/S8-8 -->

### Fixed

- **`check --fix` writes no fix that leaves its problem.** In broken
  JSON-LD, a prefix fix could add a `@context` the parser does not read
  (a second `"@context"` key wins), so the warning stayed and each new run
  of `check --fix` added the same member again. A fix whose problem is
  still there after it is now left out, and the problem is counted as
  left.
- **Removing an unused prefix no longer turns the next `@prefix` into a
  language tag.** After a statement that ends in a string with no dot, a
  `PREFIX` line was all that kept the next `@prefix` a directive; removing
  it made that `@prefix` the string's language tag. That removal is no
  longer offered.
- **The VS Code graph drops an error mark when its file is clean.** The
  extension left out the files with no problems, and the view kept their
  last marks.
  <!-- B2/T8/b2-T8-3 -->
- **The VS Code graph shows the answer to the question it asked.** After
  the graph tab was hidden and shown again, the answer to a request made
  before could replace the new graph.
  <!-- B2/T8/b2-T8-4 -->
- **A failed query no longer closes the Query Results panel of a later
  run** in VS Code.
  <!-- B2/T8/b2-T8-12 -->
- **Copy and Export in the VS Code Query Results panel take the result on
  screen.** A click handled while a new result arrived could copy or export
  the other one.
  <!-- B2/T8/b2-T8-13 -->
- **VS Code reads a local folder added to a workspace of several
  folders.** Its triples were left out of queries, references and rename.
  The extension now restarts the server when the list of local folders
  changes, once for several changes at a time.
  <!-- B2/T8/b2-T8-8 -->
- **A Turtle document opened while the VS Code extension starts starts the
  server.** The server could stay stopped until another document opened.
  <!-- B2/T8/b2-T8-5 -->
- **In VS Code for the Web, Restart Language Server serves a folder added
  with a new kind of URI** (such as a `memfs:` folder in a `vscode-vfs:`
  window). The extension read the URI schemes once, at its start.
  <!-- B2/T8/b2-T8-7 -->
- **In VS Code for the Web, a scan of the workspace removes from the server
  the files it no longer finds.** After Restart Language Server, the files
  of a removed folder, or a file deleted meanwhile, could stay in the
  workspace.
  <!-- B2/T8/b2-T8-15 -->
- **In VS Code for the Web, a file that grows past the workspace limit is
  named in a message.** It left the workspace without a word.
  <!-- B2/T8/b2-T8-16 -->
- **The graph in VS Code for the Web refreshes when the workspace's files
  have reached the server.** It could stay empty after the files were
  read.
  <!-- B2/T8/b2-T8-14 -->
- **In Neovim, an `.owl`, `.rdf` or `.owx` buffer gets its client back when
  `turtle_lsp` is disabled and enabled again.** An ontology buffer open
  before `vim.lsp.enable("turtle_lsp")` now gets its client too; it needed
  `:edit`.
  <!-- B2/T9/b2-T9-7 -->
- **In Neovim, disabling `turtle_lsp` while the root of an ontology buffer
  is looked up** no longer starts the server when the lookup ends.
  <!-- B2/T9/b2-T9-8 -->
- **`build.lua` installs the server Cargo built**, also when
  `CARGO_TARGET_DIR` or a Cargo config puts it outside `target/release`.
  It copied `target/release/turtle-lsp`, which could be an old build.
  <!-- B2/T9/b2-T9-5 -->
- **A Cargo build stopped by a signal fails `build.lua`.** It counted as a
  success, and an old output replaced the installed server.
  <!-- B2/T9/b2-T9-11 -->
- **On Windows, `build.lua` unpacks the release with Windows' own
  `tar.exe`**, so the install works when Git's `tar` comes first on `PATH`.
  <!-- B2/T9/b2-T9-12 -->
- **`install.sh` accepts a `SHA256SUMS` file with CRLF line ends.** It
  refused a matching checksum.
  <!-- B2/T9/b2-T9-10 -->
- **A JetBrains Query Results tab closed while the plugin looks up the
  server starts no query.**
  <!-- B2/T9/b2-T9-15 -->
- **A large query result no longer holds up the JetBrains IDE.** The
  answer is read and turned into the page's data once, off the UI thread,
  and an export is written off it too. In a test with a stand-in server
  that answers 100,000 rows (the server's default limit is 1,000), the
  longest wait of the UI thread went from about 120 ms to about 30 ms.
- **One malformed folder on `PATH` no longer stops the JetBrains plugin's
  search for `turtle-lsp`:** the plugin skips it. A malformed configured
  path is an error that names it.
  <!-- B2/T9/b2-T9-14 -->
- **The JetBrains plugin's tests run on Windows.** They looked for the
  server without `.exe`. CI runs them on Windows now.
  <!-- B2/T9/b2-T9-16 -->
- **`format` and `check --fix` keep a save made while they write.** They
  compared the file with the text they had read only before they wrote
  their temporary file, so a save in the editor during the write was
  overwritten without a word. They now compare as the last step before the
  rename, and leave and report a file that changed after it was read.
  <!-- B2/T3/b2-T3-5 -->
- **Accepting a JSON-LD key completion keeps the member's value.** A key
  typed without quotes before its value (`na:123`, `na:true`) was read as
  one word with the value, and the item replaced both.
  <!-- B2/T2/T2-01 -->
- **One message the server cannot read no longer ends the server.** A lone
  UTF-16 surrogate escape, such as half of an emoji in pasted text, made
  the message invalid, and the server exited with every language feature.
  The server now reads such an escape as U+FFFD at the same position, so
  the text keeps its length. Any other body that is not a message gets an
  error answer (`-32700` or `-32600`, with a null id), and the server reads
  the next message.
  <!-- B1/S3/X-1, B1/S8/X1 -->
- **Two revisions of one file are two documents.** An editor that opens
  `a.ttl?revision=1` and `a.ttl?revision=2` side by side got one document
  for both: formatting one could replace its whole text with the other's,
  and closing one closed both.
  <!-- B2/T6/b2-T6-7 -->
- **A rename no longer writes into a file open as SPARQL.** When the
  language of a `.ttl` file was set to SPARQL and a query typed into it,
  the workspace kept the file's saved triples, and a rename elsewhere put
  edits at their offsets into the query. The open buffer is now the one
  source of its file, whatever its language; closing it brings the saved
  triples back.
  <!-- B2/T1/b2-T1-11 -->
- **A failed `format` leaves a file it did not make.** When a file already
  had the name of the temporary file, the error path deleted it. Only a
  temporary file the run made is removed.
  <!-- A1/A5/A5-1 -->
- **Run query runs a closed query file that starts with a UTF-8 byte order
  mark**, as it does when the file is open.
  <!-- A1/S2/S2-7 -->
- **A `turtle-lsp.json` that starts with a byte order mark is read.** All
  its settings were dropped, in the editor and in `check`.
  <!-- A1/S9/S9-2 -->
- **Completion of the first word of an OWL Functional file** works when the
  file starts with a byte order mark.
  <!-- A1/S5/S5-5 -->
- **`check - --stdin-filename` through a symbolic link** checks the text
  from standard input in place of the file the link points at. The old text
  of the file was validated beside the new.
  <!-- A1/A5/A5-12 -->
- **Reasoning reads the unsaved text of a file that another file imports**
  by its `file:` IRI, and not also the saved one. It reported
  contradictions between the two versions of one file.
  <!-- A1/A5/A5-10 -->
- **An import that is a workspace file is listed once.** Go-to-definition
  gave the same place twice, and hover named the file twice. The exception
  is a file that a catalog maps and that names its terms by relative IRIs
  (`<#Pump>`) with no base of its own: the importing file uses the names
  under the import IRI, so both are read, the import as last saved.
  <!-- A1/S9/S9-1 -->
- **SHACL gives the same violations whether a data file is open or
  closed.** With `shacl.maxTriples` set, which files fitted in the limit
  depended on which were open, so saving one file could hide a violation
  in another.
  <!-- B2/T5/b2-T5-8 -->
- **A JSON-LD document that names its context file in another letter
  case** follows that file's changes, on a file system that ignores case.
  <!-- B1/S3/X-2 -->
- **A notification between the `initialize` answer and `initialized`**
  (such as `$/setTrace`) no longer ends the server: it is dropped. A
  request there gets an error answer (`ServerNotInitialized`).
  <!-- B2/T6/b2-T6-11 -->
- **The server exits when the client process is gone** (Linux and macOS).
  It checks every three seconds for the process that `initialize` names in
  `processId`. Behind a bridge that keeps the server's input open, such as
  a remote shell or a container, the server stayed up for ever after the
  editor ended.
  <!-- B2/T6/b2-T6-16 -->
- **JSON-LD completion offers no key that the object already has**, so
  accepting an item can no longer hide a value under a duplicate key.
  <!-- B2/T2/T2-10 -->
- **No completion inside a `@json` literal.** Accepting an item there
  could add a prefix declaration inside the JSON data.
  <!-- A1/A2/A2-12 -->
- **A JSON-LD value object is offered only the keys it can have**:
  `@type`, `@language`, `@direction`, `@index` and their aliases. It was
  offered properties, which make it invalid.
  <!-- B2/T2/T2-11 -->
- **JSON-LD key completion on the line after a member with no comma.** It
  offered nothing there, and after `@type` it offered classes for the key.
  <!-- A1/S3/S3-09 -->
- **JSON-LD key completion for a compact IRI typed without quotes**
  (`foaf:na`). It offered nothing; the item is written in quotes.
  <!-- A1/S3/S3-14 -->
- **JSON-LD key completion in a key that holds a JSON escape** offers what
  it offers for the same key without the escape.
  <!-- B1/S3/S3-N4 -->
- **The prefix that a JSON-LD completion adds goes to the `@context` in
  force.** A `@context` key written with an escape (`"\u0040context"`)
  was not found, and a second `@context` was added.
  <!-- A1/A2/A2-11 -->
- **With two `@context` members in one object,** the prefix goes to the
  last one, which JSON-LD reads, not the first.
  <!-- A1/S3/S3-15 -->
- **A prefix completed in a child object** goes to a context that reaches
  it. When the parent's context does not propagate, the prefix went to the
  parent, and the child stayed unbound.
  <!-- B2/T2/T2-07 -->
- **One quick fix for each place a JSON-LD prefix is missing.** When two
  sibling contexts lacked the same prefix, one fix hid the other.
  <!-- B2/T3/b2-T3-8 -->
- **Trimming a JSON-LD label's whitespace edits its `@value`**, not an
  `@index` or another string with the same text. The trim is still an
  unsafe fix: `check --fix --unsafe-fixes`, or the quick fix in the editor.
  <!-- B2/T3/b2-T3-4 -->
- **Completion no longer offers the reference you are typing as a term**,
  in Turtle, RDF/XML, OWL/XML and OWL Functional. The half-typed IRI, or
  the base of an empty value, came back as a term of the document, often
  first. It is still offered when another statement, another file or a
  bundled vocabulary names it.
  <!-- A1/S6/S6-4, B1/S4/S4b-4, A1/S4/S4-7 -->
- **An item is no longer joined to the word at the cursor.** In Turtle,
  with nothing typed before a word, the item was written against it:
  `ex:since true2020`. It now gets a space after it.
- **RDF/XML and OWL/XML: an attribute accepted right after a closing quote
  gets a space before it.** It was written against the quote
  (`rdf:about="x"rdf:type=""`), which the reader refuses. An attribute
  name is now offered only after white space.
  <!-- A1/S6/S6-1, A1/A2/A2-08 -->
- **RDF/XML and OWL/XML: IRIs are offered in a value that holds an escape
  or a relative reference.** A typed `&amp;`, `&#58;` or relative `#Pu`
  matched nothing in `rdf:about`, `rdf:resource`, `rdf:type`,
  `rdf:datatype` or an OWL/XML `IRI`. The typed text is now read as the
  reader reads it, a relative reference against `xml:base` or the file's
  URL, and the item keeps the text as you typed it.
  <!-- A1/S4/S4-6, B1/S6/S6-K1, A1/S6/S6-2, B1/S4/S4b-3 -->
- **RDF/XML offers no attribute that gives a property a second object.**
  Beside a child node no attribute that sets the object is offered; beside
  text only `rdf:datatype`. `rdf:resource` and `rdf:nodeID` come only on
  an empty element.
  <!-- A1/A2/A2-07 -->
- **RDF/XML offers no attribute that adds a triple inside
  `rdf:parseType="Triple"`**: no `rdf:type` on the node element, no
  `rdf:ID` on the property element. Each broke the triple term.
  <!-- A1/A2/A2-09 -->
- **RDF/XML offers no reserved name as a property element**, such as
  `rdf:Description` or `rdf:ID`, also when the workspace uses it.
  <!-- B2/T2/T2-04 -->
- **RDF/XML offers `rdf:li` as a property element**, as it offers
  `rdf:Description` as a node element.
  <!-- B1/S4/S4b-5 -->
- **OWL/XML gives no item in an `<IRI>` text that a comment, a CDATA
  section or a processing instruction continues.** The reader joins the
  pieces into one IRI, and the item replaced only the first piece, so the
  IRI was not the one you chose.
  <!-- A1/A3/A3-1, A1/S6/S6-3, B1/S6/S6-K2, B2/T2/T2-05 -->
- **OWL/XML offers `versionIRI` only on an `Ontology` that has
  `ontologyIRI`**, as the reader requires.
  <!-- B2/T2/T2-16 -->
- **The `<Prefix>` that OWL/XML completion adds goes where it belongs.**
  When the last `<Prefix>` came from an entity reference, the new one went
  after the axioms of that entity; it now goes before the reference. A
  comment on the line of the last `<Prefix>` stays beside it.
  <!-- A1/A3/A3-11, B1/S6/S6-N4 -->
- **OWL Functional completion follows the order of the ontology.**
  `Import` is no longer offered after an annotation or an axiom, nor an
  ontology annotation after an axiom.
  <!-- A1/A3/A3-3, A1/S5/S5-2 -->
- **OWL Functional offers nothing after the `)` that closes the
  ontology.** It offered `Prefix` and `Ontology`, which the grammar refuses
  there. `Ontology` is also not offered when the ontology header follows
  the cursor.
  <!-- B1/S5/S5b-2 -->
- **OWL Functional offers nothing right after a `<`.** A prefixed name
  went inside the full IRI being typed.
  <!-- A1/A3/A3-12, A1/S5/S5-4 -->
- **An OWL Functional snippet sees a `(` after a comment.** A keyword
  accepted before a comment and its `(` wrote its operands a second time.
  <!-- B2/T2/T2-17 -->
- **On an OWL Functional constructor's name, only keywords are offered.**
  A term accepted there left the operands behind:
  `SubClassOf(:Pump :Hose(:feeds :Hose))`.
- **OWL Functional offers nothing right before a string.** Each term
  offered there was one operand too many.
- **OWL Functional completion offers the project's prefixes.** A `.ofn`
  file got only its own and the well-known prefixes; the prefixes of the
  project's `prefixes.ttl` and of the `prefixes` setting were not offered.
  They are now, with their namespaces' terms, and accepting one adds its
  `Prefix(…)` line.
  <!-- B1/S5/S5b-5 -->
- **Turtle offers nothing in a comment or in a string not yet closed.** It
  offered terms there, and could add a `@prefix` line. An `sh:select`
  string not yet closed now gets no completion either; before, it got
  Turtle terms, not SPARQL.
  <!-- A1/A4/A4-08, A1/S8/S8-4, B2/T2/T2-02 -->
- **Turtle completion in a prefix declaration** offers prefix names on
  the name, then the well-known namespace of that name, and nothing else.
  It offered terms, and an accepted item added a second declaration.
  <!-- B1/S8/B4 -->
- **A SHACL `sh:in` value accepted at the start of a string replaces the
  literal**, with its language tag or datatype. It was written beside the
  old string. A value that would span lines is not offered.
  <!-- B2/T2/T2-12 -->
- **Turtle completion after a `PREFIX`, `BASE` or `VERSION` line** offers
  subjects. It offered predicates or objects.
  <!-- A1/S8/S8-1 -->
- **Turtle completes the second and later items of a collection, and the
  object after a predicate with an undeclared prefix, as objects.** It
  offered predicates.
  <!-- A1/S8/S8-5 -->
- **Turtle completion around `<< … >>` finds the right slot**: subject,
  predicate and object inside it, and a predicate after it.
  <!-- B1/S8/B5 -->
- **TriG offers no directive inside a graph block**, and none between a
  graph name and its `{`.
  <!-- B2/T2/T2-18 -->
- **Turtle offers no `true` or `false` after `^^`**, where a datatype IRI
  goes.
  <!-- B2/T2/T2-03 -->
- **Turtle and TriG offer nothing after a complete object**, before `;`,
  `.`, a language tag or `>>`. They offered predicates and `a`.
- **A two-word SPARQL keyword accepted before its own second word writes
  the first word only.** `ORD| BY` gives `ORDER BY`, not `ORDER BY BY`.
  This holds in `sh:select` strings too.
  <!-- B2/T2/T2-19 -->
- **Completion on a SPARQL `PREFIX` label offers prefix names**, with no
  term and no second declaration. It rewrote the label and added a
  `PREFIX` line.
  <!-- B2/T2/T2-06 -->
- **SPARQL variable completion works right after an IRI.** `$` always
  starts a variable; `?` does unless it makes a path optional.
  <!-- A1/A1/A1-06 -->
- **SPARQL completion in a property path** reads the place after `/`,
  `|`, `^`, `!` or a path's `(` as a predicate: `a` and the properties
  come first again.
  <!-- B1/S2/S2b-4 -->
- **SPARQL offers pattern keywords only where a pattern can start**: not
  after `GRAPH` or `SERVICE`, and not inside a collection or a triple
  term.
  <!-- B1/S2/S2b-5 -->
- **SPARQL offers no keyword where the IRI of a `PREFIX` or `BASE` line
  goes.** It offered every query and update keyword there.
- **SPARQL offers `SELECT`'s keywords in order.** Right after `SELECT`,
  before the projection, it no longer offers `WHERE`, `FROM` or `NAMED`.
  `NAMED` comes only after `FROM` or `USING`.
- **SPARQL offers no function after `AS`**, where only a variable goes,
  and `IN` and `NOT IN` only after an operand.
- **SPARQL offers no aggregate inside an aggregate**, which the reader
  refuses (`COUNT(AVG …)`).
- **SPARQL offers `UNION` only after a group**, not after `{`, a triple,
  `OPTIONAL { }` or `GRAPH ?g { }`.
- **Open Folder in Place keeps unsaved edits** when you choose the same
  folder again in the browser editor. Files you did not edit refresh from
  disk. If both copies changed, Save asks before overwriting the disk copy.
  <!-- B2/T10/b2-T10-7 -->
- **Save All reports a failed browser save** and tells you how to keep a
  copy. The editor asks before you leave or reload with edits at risk.
  <!-- B2/T10/b2-T10-8 -->
- **A linked folder moved inside another linked folder** still saves to
  its own folder on disk, including after a reload.
  <!-- B2/T10/b2-T10-11 -->
- **Replace All in the browser editor** replaces every match, including
  those beyond the 2,000 results shown per file or 10,000 in all. A `+`
  marks a count that reached the limit.
  <!-- B2/T10/b2-T10-4 -->
- **Fetched N-Triples and N-Quads files** now have a valid header. The
  editor used to insert the Turtle shorthand `a`, a syntax error in both.
  <!-- B2/T10/b2-T10-9 -->
- **Relative IRIs in fetched Turtle and TriG files** resolve against the
  final address after redirects. They used to point into the workspace.
  <!-- B2/T10/b2-T10-10 -->
- **Open Folder in Place** keeps reading the rest of the folder when one
  branch is too deep. The editor tells you if it skipped part of the tree.
  <!-- B2/T10/b2-T10-19 -->
- **Dropping a large folder** stops reading directory entries at the scan
  limit. The browser used to keep asking for batches it would discard.
  <!-- B2/T10/b2-T10-20 -->
- **The browser editor restarts the language server after a crash in
  Fix All.** Hover and diagnostics used to stop working until a reload.
  <!-- B2/T10/b2-T10-12 -->
- **The browser editor recovers if its first worker stops at startup.**
  It used to show an error even after a successful retry.
  <!-- B2/T10/b2-T10-13 -->
- **The browser editor and VS Code for the Web** release diagnostics for
  closed files. They could accumulate with every file opened in a session.
  <!-- B2/T10/b2-T10-21 -->
- **The Outline in the browser editor** updates when you pause typing.
  Clicking a symbol goes to its new line.
  <!-- B2/T10/b2-T10-3 -->
- **Deleting a query in the browser editor** cancels a running query and
  clears its results. A new file with the same name starts with no result.
  <!-- B2/T10/b2-T10-2 -->
- **Removing a file from the Toolbox** removes its problems immediately.
  Clicking a problem as its file disappears no longer disables the input.
  <!-- B2/T10/b2-T10-5 -->
- **The graph view lists a triple only once** when its subject and object
  are the same node.
  <!-- B2/T10/b2-T10-16 -->
- **Expanding a cycle in the class hierarchy** stops at the repeated
  class. It used to crash the graph view.
  <!-- B2/T10/b2-T10-17 -->
- **Graph search reveals a class on any page** of the hierarchy. It
  used to leave matches beyond the first page out of view.
  <!-- B2/T10/b2-T10-18 -->
- **The graph view marks problems on large graphs faster.** It used to
  check every problem in a file for every node in that file.
  <!-- B2/T10/b2-T10-22 -->
- **A cancelled or replaced query run no longer overwrites the newer
  result** after the editor has opened it. Each run writes its Markdown to
  a temporary file of its own, which takes the result document's place
  only when the server accepts the run; a stale run's file is removed.
  <!-- A1/A1/A1-14 -->
- **A query run whose thread cannot start is answered once.** The server
  answered the error but kept the run, so a cancel or shutdown answered it
  a second time, and its progress and lens stayed on "running".
  <!-- A1/A1/A1-17 -->
- **A `$/cancelRequest` that comes after its request was answered no longer
  cancels the next request that reuses the ID.** A cancel now reaches only
  a request that comes before it in the input.
  <!-- B2/T6/b2-T6-9 -->
- **`shutdown` answers every running query.** The response of a
  `turtle.runQuery` that was running at shutdown was dropped; the run now
  stops and gets its answer before `shutdown` is answered.
  <!-- B2/T6/b2-T6-10 -->
- **The newest settings win.** A `workspace/configuration` answer that
  came late overwrote a `turtle` section the client had pushed after it,
  so a settings change was undone. A push now discards the request that is
  still pending.
  <!-- A1/S10/S10-3, A1/A5/A5-3 -->
- **A `workspace/configuration` answer of `null` clears the client's
  settings**, as when you remove the `turtle` section. The server kept the
  settings of the answer before. The initialization options stay.
  <!-- B1/S10/S10b-7 -->
- **Two quick saves of `turtle-lsp.json` in VS Code for the Web keep the
  newer settings.** The reloads now run one at a time, in order; the older
  file could be read last. On a start the file goes to the server before
  the workspace's files, so they are read once, with its settings.
  <!-- B2/T8/b2-T8-6 -->
- **A client that takes only flat document symbols gets them.** A client
  without `hierarchicalDocumentSymbolSupport` got a tree with no locations;
  it now gets each symbol with its location and its parent's name.
  <!-- B2/T6/b2-T6-3 -->
- **Hover and completion documentation come as plain text to a client that
  cannot show Markdown** (it lists formats, and `markdown` is not one).
  The emphasis, code and strike-through marks are removed, and a link
  becomes its text and URL. A client that lists Markdown, or no format,
  gets Markdown as before.
  <!-- B2/T6/b2-T6-6 -->
- **"Shorten all IRIs" works in a client that resolves code-action edits
  but does not send the action's data back.** Such a client now gets the
  edit with the action.
  <!-- B2/T6/b2-T6-5 -->
- **References and rename find a query file made after the start when the
  client refused the file watchers.** The server stopped listing the
  folders for queries as soon as it asked for the watchers; it now lists
  them until the client confirms the registration, and once more then.
  <!-- B2/T6/b2-T6-1 -->
- **Inlay hints and semantic colouring in other open files follow an
  edit.** A changed label left the label hint of another file stale, and a
  predicate used for the first or the last time left its colour there.
  Once you pause typing, the client is asked to refresh hints, colours and
  lenses, and no other document is diagnosed again for it.
  <!-- A1/A5/A5-4, B2/T4/b2-T4-K1 -->
- **Diagnostics of other documents follow an edit of a `sh:path`, a type
  or a SKOS hierarchy link** (`skos:broader` and the other links), for
  any subject, a term or not. The shape lint and the SKOS checks of the
  other open documents kept their old findings, and a pull answered
  `unchanged`.
  <!-- B2/T5/b2-T5-1 -->
- **The other documents are diagnosed again when the namespace most
  files bind a prefix to changes**, or the number of those files: the
  prefix diagnostics there follow the new majority.
  <!-- B2/T5/b2-T5-3 -->
- **An edit of a query refreshes the reference lenses** ("N references")
  and their jump targets in other open documents. Opening, editing or
  closing a query, or a query file changed on disk, now asks once for a
  lens refresh when you pause typing.
  <!-- B2/T6/b2-T6-2 -->
- **Diagnostics of other documents follow a fix in another file while the
  client sends other requests.** Each request started the pause again, so
  a client that asks often postponed the refresh for ever.
  <!-- B2/T6/b2-T6-14 -->
- **A closed file saved with other errors gets a full report**, not
  `unchanged`, also when the server missed the file's change on disk. The
  result ID of a closed file now names the text on disk.
  <!-- A1/A5/A5-11 -->
- **A `turtle/graph` layout** stops when its request is cancelled and at
  shutdown. The server stayed up after `exit` until the layout ended,
  seconds for a large graph.
- **A functional data property is offered where a data property goes** in
  OWL Functional and OWL/XML completion. `owl:FunctionalProperty` names
  both property kinds, and it made the term an object property too. A type
  that names one kind now decides.
  <!-- A1/A3/A3-4 -->
- **Two different IRIs are never shown as one name.** Query results, SPARQL
  hover, the type hierarchy and the graph wrote an IRI with a well-known
  vocabulary's prefix also where the query bound that prefix to another
  namespace, so `foaf:name` could stand for two IRIs. Such an IRI is now
  written in full.
  <!-- A1/A1/A1-07 -->
- **The imports fold and the `prefixes` outline symbol cover the prefix
  declarations only.** With declarations in two places, they covered the
  statements between them, and the fold hid them. Each run of declarations
  now folds alone, and the symbol covers the first run.
  <!-- A1/S8/S8-6, A1/A4/A4-15 -->
- **Organise prefixes is offered when a comment sits inside `@base`**
  (`@base # why` with the IRI on the next line).
  <!-- B2/T3/b2-T3-9 -->
- **The `undeclared-prefix` message suggests the keyword the file uses.**
  In a file that declares its prefixes with `PREFIX`, it suggested an
  `@prefix` line.
  <!-- A1/S8/S8-10 -->
- **OWL Functional completion offers local names that hold a colon**, such
  as `ex:Part:1` under `Prefix(ex:=<http://example.org/>)`.
  <!-- A1/A3/A3-13 -->
- **A triple with an undeclared prefix describes nothing.** With `ex:`
  undeclared, `ex:x rdfs:label "L"` gave a label to the IRI `ex:x`, its
  spelling read as an IRI, and hover showed it there. Such a triple now
  gives no label, type or super class.
  <!-- A1/A1/A1-16 -->
- **JSON-LD outline nodes are under the graph they are written in.** A
  node written after a `@graph` member was listed inside that graph.
  <!-- A1/S3/S3-02 -->
- **An N-Quads subject is listed once in the outline**, however it is
  spelled.
  <!-- A1/A4/A4-16 -->
- **A JSON-LD label hint comes after the closing quote**, not inside the
  string.
  <!-- A1/S8/S8-9 -->
- **Inlay hints come only inside the range the editor asks for.** The
  range was compared with the term, not with the place of its hint.
  <!-- A1/A4/A4-14 -->
- **Terms inside a quoted triple `<< … >>` keep their colours**: the
  predicate as a property, the datatype as a datatype and the object of
  `rdf:type` as a class. A quoted triple still asserts nothing.
  <!-- B2/T4/b2-T4-9 -->
- **The `@type` of a JSON-LD value object is coloured as a datatype.**
  <!-- B1/S1/b1-S1-2 -->
- **No `undescribed-term` on a SPARQL graph name**, a `SERVICE` endpoint or
  a `LOAD` source.
  <!-- B1/S2/S2b-6 -->
- **`missing-label` and `missing-definition` give the same answer wherever
  the label or definition is written.** In the document itself they did
  not count `sh:name` or `dcterms:description`; in other documents they
  did.
  <!-- A1/S8/S8-7 -->
- **`skos-label-overlap` checks blank-node concepts.** The message names
  such a concept "A blank node".
  <!-- A1/A4/A4-17 -->
- **"Organise prefixes" in Turtle keeps the file header.** A comment such
  as a licence directly above the first prefix moved with it or was
  deleted when the prefix was unused.
- **"Organise prefixes" in SPARQL** is no longer offered when a line
  between declarations holds text other than a comment. It could delete
  the line when the first syntax error was above the declarations.
- **The command line reads files and standard input with a UTF-8 byte
  order mark** as the editor does. `check` reported a syntax error at 1:1,
  `format` refused the file, and `check --fix` wrote its declaration before
  the mark. `format` and `check --fix` keep the mark when they rewrite a
  file.
- **SPARQL `PREFIX:` with no space** is now read as the prefixed name
  `PREFIX:`, as the grammar reads it, never as the keyword and the empty
  prefix. `DESCRIBE prefix: <urn:o>` no longer gives false `unused-prefix`
  hints, "Shorten IRI" offers `prefix:` there, and `PREFIX:<…>` after the
  `;` of an update is a syntax error, as it is at the start. `PREFIX:<…>`
  declares nothing now: besides its syntax error, `PREFIX:` and the uses of
  `:` are reported as undeclared prefixes.
- **SPARQL completion in a subquery's projection and modifiers** now
  offers what a query's does: functions in `ORDER BY ASC(…)`, aggregates
  in `(COUNT(…) AS ?n)` and `HAVING` under `OPTIONAL`, `MINUS` or `GRAPH`,
  `WHERE` after the projection and the solution modifiers after its
  `WHERE` group.
- **SPARQL hover and "Shorten IRI" / "Expand to full IRI" between two
  touching tokens** (`?s<iri>|?o`) take the token that starts at the cursor,
  as definition and rename do. They took the IRI that ends there.
- **OWL/XML completion declared a prefix a second time** when a
  `<Prefix>` element with an error in its tag already named it (a stray
  quote before `name`, a `>` in a value, a character reference in the
  name). The new `<Prefix>` came first, and the existing one became a
  "declared twice" error. Such a prefix's terms are no longer offered.
- **The "Add prefix" quick fix of an older diagnostic** is no longer offered
  once the prefix is declared, in Turtle and SPARQL. It added a second
  declaration that bound the prefix to another namespace.
- **A literal whose datatype has an undeclared prefix** (`"42"^^missing:t`)
  no longer goes into the SHACL and query graph, as a term with an
  undeclared prefix already did not. `check` showed a false
  `shacl-violation` for it.
- **An N-Quads line without its final `.`** no longer takes the next line's
  subject as its graph label. The missing `.` is reported and the next quad
  is kept, in N-Triples too, also when the next line is indented.
- **A file created in a folder deleted in the same watcher batch** (as
  `git checkout` can report) stays indexed.
- **Pulled diagnostics of a document closed and opened again** are sent in
  full. The server answered `unchanged` when the client gave the new text
  the version of the last open, and the old errors stayed.
- **The type hierarchy showed a sub-property as a class.** A term linked to
  another only by `rdfs:subPropertyOf` is now a property, at both ends of the
  link. A class lists only its `rdfs:subClassOf` links, a property only its
  `rdfs:subPropertyOf` links.
- **The JSON-LD "Add prefix" fix and prefix completion dropped a
  `"@context": null` reset.** They now write `[null, { … }]`, so the node
  still does not take the outer context (its `@language`, for one).
- **The graph view showed the parent of a sub-property as a class.** Both
  ends of an `rdfs:subPropertyOf` link are properties now; only
  `rdfs:subClassOf` links make a class.
- **The SHACL lint took a sub-property for a known class.** `sh:class` and
  `sh:targetClass` with a term linked only by `rdfs:subPropertyOf` now get
  the `shacl-unknown-class` warning.
- **The JSON-LD "Add prefix" fix and prefix completion had no effect on a
  context array that ends in `null`** (`[{ … }, null]`). The member went
  into the object before the `null`, which then dropped it. It now goes
  after the last `null`.
- **SPARQL variable completion before an operator** replaced the operator
  too: accepting `?price` at `?pr` in `?pr-1` wrote `?price` and dropped
  `-1`. Completion now replaces the token being completed, up to its end.
- **Completion inside an IRI** offered prefixed names and wrote them between
  the angle brackets (`<foaf:Person>`, an IRI with the scheme `foaf`).
  Nothing is offered inside an IRI now, closed or not, in Turtle and in
  SPARQL (`?s a <Per`); a `<` after an operand in a SPARQL expression is
  still less-than.
- **Completion before a dot inside a local name** kept the rest of the name:
  accepting `foaf:Person` at `foaf:Per` in `foaf:Per.son` wrote
  `foaf:Person.son`. The whole name is replaced now, in Turtle and SPARQL,
  and what is typed starts where the name does, past an escape such as
  `\/`.
- **A SPARQL word with a non-ASCII letter** (`café`) was read as two
  tokens, so it got two errors and completion replaced only a part of it.
  It is one token now.
- **Rename, definition, references, highlights and hover between two
  touching tokens** took the token that ends at the cursor: a rename at the
  `<` of `<urn:p>` in `<urn:s><urn:p>` renamed `<urn:s>`, and at `?y` in
  `?x?y` renamed `?x`. The token that starts at the cursor wins now; one
  that ends there is taken only when none starts there.
- **Renaming a variable of a subquery right inside `OPTIONAL`, `MINUS`,
  `GRAPH`, `SERVICE`, `EXISTS` or `WHERE`** renamed the variable of the same
  name outside it too, the projection included. Such a subquery is now a
  scope of its own, as one inside a nested `{ }` already was.
- **A long run of `!` in a property path** (`?s !!!…<p> ?o`) overflowed the
  stack and ended the server. After `!` the query is read for one IRI, as the
  grammar allows, so a run of them is one syntax error.
- **`PREFIX` inside an update operation** (`INSERT DATA { PREFIX … }`) got no
  error: a declaration is now left out of the syntax check only after the `;`
  that ends an operation, where the grammar allows one.
- **A subquery in `MINUS` or `EXISTS` whose trailing `VALUES` or
  `GROUP BY … AS` binds its projection** no longer gets an "is projected but
  never bound" warning.
- **N-Triples and N-Quads with CR-only line ends** no longer report "one
  triple per line" on every line after the first.
  <!-- A1/S1/S1-2, A1/A1/A1-02 -->
- **A header comment that ends with a lone CR** no longer makes an OWL
  Functional document in a `.owl` or `.rdf` file read as Turtle.
  <!-- B2/T4/b2-T4-8 -->
- **`query` reports a syntax error in a CR-only query on its line**, as
  `check` does. It said line 1.
  <!-- A1/A1/A1-09 -->
- **Formatting CR-only Turtle keeps a comment on its own line.** It moved
  the comment onto the statement before.
  <!-- A1/A1/A1-10 -->
- **Formatting leaves no space at the end of a line** where an own-line
  comment comes before a term inside a statement.
  <!-- A1/S1/S1-3, B1/S2/S2b-7 -->
- **A SPARQL comment fold holds only comments.** Trailing comments on two
  lines in a row made a fold that hid the code of those lines.
  <!-- A1/S2/S2-4 -->
- **Comment runs fold in CR-only Turtle**, and a folding request takes
  linear time there. It found no comment fold and took time quadratic in
  the number of comments.
  <!-- B2/T4/b2-T4-4 -->
- **A nested fold that ends after a multi-line string** hides the string's
  last line too.
  <!-- B2/T4/b2-T4-7 -->
- **The browser editor replays the text the engine has** after a restart.
  An edit whose column was past its line went on the same line in the
  engine and on the next line in the editor's copy, so the replay sent
  another text. The editor also asks the engine for UTF-16 positions,
  whatever the page offers.
  <!-- B2/T10/b2-T10-14 -->
- **A Toolbox problem in a CRLF file selects its own place.** The
  selection was one character late for each CRLF before it.
  <!-- B2/T10/b2-T10-6 -->
- **A rename, references or definition sent right after a save of
  `prefixes.ttl`** waits for the closed files to be read again with the new
  prefixes. It read them with the old ones, and a rename left out the files
  that use the term. Requests that stay in one document, such as hover and
  completion, do not wait.
  <!-- A1/S9/S9-8, A1/A5/A5-7 -->
- **A rename started in an open JSON-LD context with unsaved edits**
  reaches the closed documents that use the context. One unsaved space in
  the context made it skip them without a word.
  <!-- B2/T1/b2-T1-12 -->
- **A `prefixes.ttl` that changes on disk while it is open** (a `git pull`,
  a branch switch) reaches the closed files. They kept the old prefixes
  until the tab was saved or closed.
  <!-- A1/S9/S9-7 -->
- **A `prefixes.ttl` saved or changed on disk while the workspace is first
  indexed** reaches the closed files below it. They kept the old prefixes
  for the session.
  <!-- A1/S9/S9-9 -->
- **A JSON-LD context file that changes on disk while the workspace is
  first indexed** reaches the closed documents that use it.
  <!-- B1/S9/B1-S9-7 -->
- **A change of `prefixes.ttl` is no longer dropped as unchanged** when
  another file had read the new text before the change event came. The
  other files of the folder kept the old prefixes until a restart. Nor is
  it dropped when the file is written again with other text of the same
  length within one tick of the file system's clock: the change is told by
  what the file says, not by its modification time and length.
  <!-- B1/S9/B1-S9-6 -->
- **A new `prefixes.ttl` that is not saved yet supplies its prefixes** to
  the open files below it.
  <!-- A1/A5/A5-6 -->
- **A relative namespace in `prefixes.ttl`** is resolved against
  `prefixes.ttl` in the file itself and in the files it serves. The two
  gave different IRIs for the same name.
  <!-- A1/A5/A5-2 -->
- **A deleted folder takes all its files with it**, also when its name
  looks like a file (`data.ttl`, `vocab.json`): it kept its triples.
  <!-- B2/T6/b2-T6-12 -->
- **Files made in a folder of the same name as a deleted one** no longer
  get the prefixes of the deleted folder's `prefixes.ttl`.
  <!-- A1/S9/S9-5 -->
- **Deleting a folder that holds a JSON-LD context** analyses the
  documents that use the context again, and they report `jsonld-context`.
  <!-- A1/S9/S9-6 -->
- **Deleting a folder that holds a catalog** stops its mappings.
  <!-- B2/T7/b2-T7-11 -->
- **A file whose extension is not in lower case** (`Data.TTL`) is watched
  for changes on disk. It was indexed, but its changes were not seen.
  <!-- B1/S9/B1-S9-8 -->
- **A document pull for a closed query** gives the problems the server
  pushed for it. It said the file was clean.
  <!-- B2/T5/b2-T5-4 -->
- **Closing a query in a skipped folder** (such as `node_modules`), behind
  a link or over the size limit shows no problems for it, as the workspace
  scan shows none.
  <!-- B2/T6/b2-T6-13, B2/T5/b2-T5-5 -->
- **OWL Functional documents (`.ofn`) have the graph entries** in the
  editor title and the Explorer of VS Code.
  <!-- B2/T8/b2-T8-18 -->
- **A class typed with a subclass of `sh:NodeShape` or `sh:PropertyShape`
  gets its implicit class target.** Shape typing read only the two
  classes themselves, so such a class validated none of its instances.
  <!-- A1/A4/A4-02 -->
- **A Core component that `shacl.ttl` or DASH declares with a SPARQL
  validator reports each violation once.** The validator ran beside the
  built-in check, one query per value, so every Core violation was shown
  twice. The validators of components in the `sh:` namespace are now
  skipped.
  <!-- A1/S7/S7-2 -->
- **A custom SHACL component checks every value of its parameter.** It
  checked only the first value, by triple order.
  <!-- A1/A4/A4-01 -->
- **A recursive shape gives the same results whatever the order of the
  shapes.** An answer that rested on the shape being valid while it was
  being checked is withdrawn when that check fails, and the focus node is
  checked again until no new check fails.
  <!-- A1/S7/S7-1 -->
- **A recursive shape over cyclic data no longer uses up the step
  budget.** On a few hundred persons who know each other in a cycle, the
  validation walked the cycle again for each check, ran out of steps
  (8.9 s in a test of 600 persons) and left the shapes after it
  unvalidated. Each focus node now walks it once: the same test takes
  0.06 s and reports its violation.
  <!-- B1/S7/B1-S7-1 -->
- **A SHACL result on a literal focus node is shown on the literal in the
  data file.** It was shown on the constraint in the shapes file, so
  `check data.ttl` passed. A list cell of a shape (`sh:in ( "BAD" )`) does
  not take the result.
  <!-- A1/S7/S7-13 -->
- **Completion reads SHACL shapes as the validator does.** A shape with
  `sh:deactivated true` no longer labels a property "required". A
  sequence path completes also when its property shape has its own
  statement. The path is read once, when the document is indexed, not
  again from the shape's statement for each property at each request.
  <!-- B2/T2/T2-08, B2/T2/T2-09, B2/T2/T2-13 -->
- **No `shacl-misplaced` "this is a node shape" warning for a property
  shape whose `sh:path` is in another file.** The shape lint now reads
  each file once: it read a whole file again for each property shape
  with no local path, so thousands of them took quadratic time.
  <!-- A1/S7/S7-7, B2/T5/b2-T5-7 -->
- **`check` of some files applies the settings to the files it reads as
  context.** A context file's `shacl-skipped` was reported even when
  `lint.ignore` named it, so `check data.ttl` could exit 1 where
  `check .` exited 0.
  <!-- B2/T5/b2-T5-2 -->
- **The Toolbox SHACL tab says "Incomplete" when a shape could not be
  checked**, and lists what was not checked. It said the data conforms
  when a path could not be read, a query failed or timed out, or the run
  was skipped.
  <!-- B2/T10/b2-T10-1 -->
- **SHACL messages write a literal as Turtle reads it.**
  `"1"^^xsd:decimal` was written `1`, which Turtle reads as an integer,
  and text in Thai or with a combining accent showed Rust escapes
  (`\u{e31}`). Query results and completion write literals by the same
  rule; `+.5` as an `xsd:decimal` is now written bare in both.
  <!-- A1/S7/S7-10, B1/S7/B1-S7-4 -->
- **SHACL messages on a JSON-LD file use the file's prefixes.** They
  wrote every IRI in full. The shape lint's messages do too.
  <!-- B1/S7/B1-S7-8 -->
- **SHACL-SPARQL replaces `?PATH` as it replaces `$PATH`, and neither
  inside a string or a comment.**
  <!-- A1/S7/S7-4, A1/A4/A4-09 -->
- **The "subquery drops `$this`" warning is on the subquery that drops
  it.** The lint counted the word `SELECT` in the text, so the warning
  could be at another subquery, or missing.
  <!-- A1/S7/S7-6 -->
- **A query reads an IRI that starts with `urn:x-shacl:blank:` as an
  ordinary IRI.** The validator's private name for a blank node also
  changed the answers of `query`, ▶ Run query and `turtle/query`.
  <!-- A1/A1/A1-01 -->
- **A string `"true"` in a SHACL-SPARQL `?failure` no longer hides a
  violation.** Only the boolean `true` (and `"1"^^xsd:boolean`) makes
  the row a failure.
  <!-- A1/A4/A4-04 -->
- **A computed `?value` of a SHACL-SPARQL constraint is in the message**,
  such as a count or a built string, and two results with different
  values are two results. It was dropped, and the message began with a
  space.
  <!-- B1/S7/B1-S7-7 -->
- **Hover and highlighting in a SHACL query use the prefixes the shapes
  declare, before the file's own.** When one `sh:prefixes` source was
  declared nowhere, the file's `@prefix` lines won over the declared
  ones, and a `@prefix` after the query counted. Highlighting many
  queries that each have their own prefix node now takes time in
  proportion to their number; it was quadratic.
  <!-- A1/A1/A1-08, B2/T4/b2-T4-6 -->
- **SHACL compares dates, times and durations as XSD says.** A year past
  about 2.5e16 compared in the wrong order. Fraction digits past the ninth
  were dropped, so instants a tenth of a nanosecond apart were equal and
  `24:00:00.0000000001` was midnight. An `xsd:time` of `24:00:00` is
  `00:00:00`. A duration such as `PT1.S` or `PT.5S` is ill-formed.
  <!-- A1/S7/S7-16, A1/A4/A4-18, A1/A4/A4-19, B1/S7/B1-S7-9 -->
- **`sh:pattern` reads a character class as XSD reads it.** The XSD
  subtraction `[a-z-[aeiou]]` was read as a union, and `&&`, `~~` and
  `--` in a class were the `regex` crate's set operators. A range that
  starts at an escaped `-`, as in `[\--9]`, is a range.
  <!-- A1/S7/S7-8 -->
- **One bad term definition no longer undoes a JSON-LD context.** A
  half-typed member of one definition, or one bad term, made every term of
  the context undefined. The bad definition is now reported and left out,
  and the others stay. This holds for a context written in the document; a
  remote or scoped context with an error still fails whole. A cycle of
  term definitions is one error, and none of its terms is defined.
  <!-- A1/S3/S3-11, B1/S3/S3-K2 -->
- **Many JSON-LD terms with scoped contexts are processed in linear
  time.** 4,000 such terms took 796 ms and now take 2.2 ms; their
  allocations went from 997 MB to 7.9 MB.
  <!-- A1/S3/S3-07 -->
- **A dropped JSON-LD value gives the right reason.** A type or an `@id`
  mapped to null was reported as "looks like a keyword", and the key of a
  type map was dropped with no report. An invalid IRI is named as
  expansion made it (the term's IRI, or the compact or relative IRI in
  full), with that IRI's error, not that of the text at the span.
  <!-- A1/S3/S3-12, A1/S3/S3-13 -->
- **A JSON-LD value mapped to null gives no triple** under `"@type":
  "@vocab"` coercion. `"p": "urn:gone"` with `"urn:gone": null` gave the
  object `<urn:gone>`.
- **A JSON-LD term rename to `_` is no longer refused** because the
  document holds a blank node such as `_:b`.
- **An RDF/XML entity of 5 KB used 50 times is read.** The expansion
  budget has a floor of 1 MiB, as the IRI and literal budgets have.
  <!-- B1/S4/S4b-6 -->
- **SPARQL accepts `GROUP BY (?v AS ?alias)`**, which binds `?alias` and
  groups by it. It was a syntax error.
  <!-- A1/S2/S2-5 -->
- **SPARQL blank node labels:** a label in a query no longer turns every
  later syntax error into "expected <unreported>", and one label on both
  sides of `FILTER EXISTS { … }` in one pattern is accepted, as the grammar
  allows.
  <!-- B1/S2/S2b-1, B1/S2/S2b-2 -->
- **A SPARQL syntax error is marked where the query stops making sense.**
  A missing operand was reported one token late, as "expected
  ENCODE_FOR_URI".
  <!-- A1/S2/S2-3 -->
- **A bad `PREFIX` or `BASE` IRI after the `;` of an update is a syntax
  error**, as one at the start is ("IRI parsing failed", at the IRI).
  <!-- A1/A1/A1-03 -->
- **SPARQL completion offers each solution modifier once and in its
  order.** After `GROUP BY ?s` it offered `GROUP BY` again, and after
  `ORDER BY DESC(?n)` it offered `GROUP BY`.
- **SPARQL completion offers an expression item only where it fits the
  token after it**: before a `(` only a function name, before an operand
  only the first word of `NOT EXISTS`. It offered `AS(?n)`, `true(?n)` and
  `CONCAT?o`.
- **An OWL Functional typing mistake costs one error and one axiom.** A
  keyword typed without its `(` closed the ontology, so every axiom after
  it was lost. An axiom written before `Ontology(` hid the ontology; it is
  now an error, and the ontology is read.
  <!-- A1/S5/S5-1, B1/S5/S5b-1 -->
- **The OWL Functional ontology header:** a bad name in it is reported
  once, not three times, and a malformed version IRI (`owl:bad.`) breaks
  the header, so the broken header and its imports no longer reach the
  graph.
  <!-- A1/S5/S5-3, A1/A3/A3-9 -->
- **OWL Functional checks a name again when its prefix is bound to
  another IRI.** After a second `Prefix(owl:=<…>)`, an invalid IRI written
  with `owl:` was accepted.
  <!-- A1/A3/A3-8, A1/S5/S5-6 -->
- **The OWL mapper charges the IRI budget in the order of the text.** The
  declarations spent the budget of the first axiom, which was cut.
  <!-- A1/A3/A3-5 -->
- **OWL mapping takes linear time** for an annotated pairwise axiom
  (`SameIndividual` of many individuals), for the items after one huge
  item, and for many literals under one long `xml:lang`. Doubling the
  input took 4.5, 2.4 and 3.1 times as long; it now takes 2.0 times.
  <!-- A1/A3/A3-7 -->
- **OWL errors past the cap of 10,000 end with a notice** that says
  there are more, from the mapping too, as warnings already did.
  <!-- A1/A3/A3-6 -->
- **An OWL/XML `xml:lang` in error no longer breaks a literal that does
  not use it**, such as an `xsd:integer`. Only a literal with no datatype,
  `rdf:PlainLiteral` or `rdf:langString` uses the language.
  <!-- B1/S6/S6-N1 -->
- **`check --fix` no longer adds the same prefix to a JSON-LD `@context`
  on every run** when a context of the document did not load (a remote
  context, offline) or has an error. Each run added it 20 times. Such a
  document now gets no `jsonld-undefined-prefix` warnings: the context
  that is not applied may define the prefix. A fix whose problem is still
  there after it is applied is not applied again in that run, and the run
  counts it as left.
  <!-- B1/S10/S10b-1 -->
- **A quick fix needs the problem it was made for, in the text as it is
  now.** A `label-whitespace` fix sent after an edit trimmed a literal that
  was no longer a label. A SPARQL spelling fix sent after its `PREFIX` line
  changed rewrote a term of the new namespace. Both now do nothing.
  <!-- A1/A4/A4-13, A1/A1/A1-13 -->
- **A JSON-LD spelling fix writes a name that reads back as the suggested
  term.** It could write a key that its object already had, which hid one
  of the two values, or a word that another term of the context defines.
  Where the short name does not read back, the fix writes the full IRI;
  where the key is taken, no fix is offered.
  <!-- B2/T3/b2-T3-1, B2/T3/b2-T3-2 -->
- **A spelling fix under a prefix whose namespace holds the start of the
  local name** no longer writes that start again. With `f:` bound to
  `…/foaf/0.1/na`, the fix of `f:mee` wrote `f:name`, another IRI; it now
  writes `f:me`.
  <!-- B2/T3/b2-T3-3 -->
- **A fix never makes Turtle in a `.rdf` or `.owl` file read as RDF/XML.**
  Removing the last unused prefix (the quick fix, Organise prefixes or
  `check --fix`) could leave the file starting with `<`, which is read as
  XML. Such a fix is not offered. In `check --fix`, two fixes that do it
  together go in separate rounds, and the second is checked on the new
  text.
  <!-- B2/T3/b2-T3-6 -->
- **Extract prefix does nothing when its IRIs are gone** by the time the
  editor resolves it. It inserted a declaration that nothing used.
  <!-- B2/T3/b2-T3-7 -->
- **A SPARQL `PREFIX` line is never added after a use of its prefix.** In
  a text with no operation, a prologue keyword can follow a use (`foaf:x`
  then `VERSION "1.2"`). The fix put the line there, where it declares
  nothing. `check --fix` added such lines and removed them as unused,
  round after round, and left two of them.
- **A new name `prefix:local` whose prefix this file does not declare is
  refused** when the prefix is a well-known one or another file of the
  workspace declares it; the message names the prefix. The rename wrote
  `<foaf:name>` in every file. A name whose scheme no one binds
  (`urn:x:a`) is still an absolute IRI.
  <!-- A1/S8/S8-2 -->
- **A new name with a `.` or `..` segment is refused.** Such an IRI reads
  as another IRI where it is written.
  <!-- A1/A4/A4-07 -->
- **The name that prepareRename offers, sent back unchanged, changes
  nothing**, also for a relative JSON-LD `@id` and for a shared prefix
  that a query uses. For a relative JSON-LD name the rename doubled its
  directory in every file.
  <!-- B2/T1/b2-T1-14 -->
- **A relative IRI stays relative after a rename.** `<#a>` and
  `<other.ttl#b>` in Turtle and SPARQL, and `IRI="#A"` in an OWL/XML file
  with no `xml:base`, became the `file:` URL of the file on this machine.
  A relative use is now written relative to the base in force where it is
  written: the `@base` or `BASE` before it, an `xml:base`, else the
  document's URL. When the new IRI is not under that base, a Turtle or
  SPARQL rename is refused ("write it in full first"), and OWL/XML writes
  the IRI in full.
  <!-- B1/S8/B1, A1/S6/S6-5 -->
- **A renamed name keeps the prefix it was written with** when that prefix
  covers the new IRI, in Turtle, TriG and SPARQL. It took the shortest
  prefix of the namespace.
  <!-- B1/S8/B8 -->
- **A rename reaches the uses in a statement that error recovery
  skipped.** It left them, and the file was half renamed.
  <!-- B1/S8/B2 -->
- **A rename reaches the SPARQL queries of SHACL shapes** (`sh:select`,
  `sh:ask`, `sh:construct`, `sh:update`) in Turtle and TriG files, open or
  closed, and references list those uses. A renamed property switched the
  constraint off.
  <!-- B1/S8/B3 -->
- **A datatype that a JSON-LD term gives its literals** (`"@type"` in the
  term definition) no longer keeps its old IRI after a rename: the rename
  reaches the document or is refused, naming it.
  <!-- B2/T1/b2-T1-1 -->
- **A shared prefix of `prefixes.ttl` is not renamed to a name that a file
  it serves already uses**: the rename is refused and names the file. The
  IRIs of that file changed though the rename did not edit it.
  <!-- A1/A4/A4-06 -->
- **References and highlights of a prefix follow its binding**: for a
  prefix the file declares, its uses in this file; for one from
  `prefixes.ttl`, its uses in every file it serves, queries included. They
  collected every use of the same spelling.
  <!-- B2/T1/b2-T1-5 -->
- **A rename of an undeclared SPARQL prefix renames the uses where it is
  undeclared.** It renamed only a later operation that declares the name.
  With two `PREFIX ex:` lines in one update, a rename edits the one that
  binds the use at the cursor and its uses.
  <!-- A1/A1/A1-05 -->
- **prepareRename refuses a SPARQL prefix that comes from outside the
  query**, as rename does, and names where to rename it: `prefixes.ttl`,
  or the `turtle.prefixes` setting.
  <!-- B2/T1/b2-T1-6 -->
- **Renaming a SPARQL variable leaves a variable of the same name that is
  private to a `SELECT *` subquery** (one used only in its `MINUS`,
  `FILTER` or `EXISTS`).
  <!-- A1/A1/A1-04 -->
- **SPARQL rename and references keep apart the IRIs that a query keeps
  apart**: `<http://e/a/../b>` and `<http://e/b>` are two IRIs.
  <!-- A1/A1/A1-12 -->
- **An `<!ATTLIST` example in an XML comment no longer blocks a rename of
  an RDF/XML file.** Only an ATTLIST declaration of the DOCTYPE that gives
  a default value does.
  <!-- A1/A2/A2-13 -->
- **A broken RDF/XML file that builds a name with an entity refuses a
  rename of that name.** The file was left half renamed.
  <!-- B2/T1/b2-T1-10 -->
- **A use in a broken OWL/XML axiom refuses the rename**, also under a
  relative `<Prefix IRI="…">`. The rename skipped it.
  <!-- A1/A3/A3-2, A1/A3/A3-14 -->
- **A syntax error in an OWL Functional file blocks only renames of the
  names it may write.** A keyword, or a word of a comment or a string,
  equal to the local name refused the rename of a Turtle term.
  <!-- B1/S5/S5b-3 -->
- **Renaming an alias of `@none` renames the map keys written with it**,
  in language, index, id, type and graph maps. It left them, and a
  language map entry got a language tag.
  <!-- A1/S3/S3-06, A1/A2/A2-05, B1/S3/S3-K3 -->
- **An IRI rename reaches the property of an `@index` map** at its
  definition (`"@index": "ex:slot"`), in the document or in a context
  file, or is refused. A key of the map is no longer read as a use of
  that property by hover, references and rename.
  <!-- A1/A2/A2-06, B1/S3/S3-K1 -->
- **documentHighlight gives each range once** for a key of a `@type` map
  that holds several nodes.
  <!-- B1/S3/S3-N3 -->
- **A prefix or a term of a JSON-LD context file whose own `@context`
  names another context** is renamed everywhere. Only its key was renamed.
  <!-- A1/S3/S3-01 -->
- **A JSON-LD prefix rename leaves the terms of another context** that are
  written with a prefix of the same name. It changed that context's
  property and object type. A prefix rename started in a context file
  reaches the compact keys of the documents that use the file.
  <!-- A1/A2/A2-02, A1/S3/S3-05 -->
- **An IRI rename also renames a JSON-LD term definition that no use goes
  through.** It kept the old IRI. A definition that can serve as a prefix
  (`"ex": "http://example.org/"`) is left as it is.
  <!-- A1/S3/S3-03 -->
- **A term of a protected scoped context that a second, identical context
  defines again** is renamed in both copies. The rename edited one copy,
  and the document then failed with "protected term redefinition".
  <!-- B1/S3/S3-N1 -->
- **An IRI rename through a JSON-LD term writes a form that the
  definition's own context reads.** It checked the form in the context of
  the first use: it wrote a prefix of a nested context into the outer one,
  or refused for a wrong reason.
  <!-- A1/A2/A2-03, A1/S3/S3-04 -->
- **Renaming a namespace IRI leaves the JSON-LD terms that only share its
  text.**
  <!-- A1/A2/A2-04 -->
- **No JSON-LD prefix is renamed to `_`**, used or not. A compact IRI
  `_:x` is a blank node, so every triple of the prefix was lost.
  <!-- A1/A2/A2-01 -->
- **prepareRename refuses a JSON-LD term that no new name can rename**,
  with the reason. It opened, and then every name failed.
  <!-- B2/T1/b2-T1-4 -->
- **References on a JSON-LD term definition list its uses in SPARQL
  files**, as references on a use of the term do.
  <!-- B2/T1/b2-T1-3 -->
- **Definition and references find a context key written with a JSON
  escape.** They dropped it.
  <!-- B2/T1/b2-T1-13 -->
- **References and highlights of a JSON-LD prefix list its uses inside
  `@context`**, which rename edits.
  <!-- B1/S3/S3-N2 -->
- **References of an IRI list the JSON-LD context definitions of it**,
  which an IRI rename edits.
- **A rename in a workspace with a broken RDF/XML file takes linear
  time.** The check of a broken file scanned the whole text once for each
  quoted IRI that starts the old one. With 40,000 such quotes (5 MB) a
  rename took 22.6 s, and every other request waited for it; it now takes
  about 10 ms.
  <!-- A1/S4/S4-1 -->
- **A refused RDF/XML rename counts lines once.** It counted from the
  start of the text for each use. With 40,000 refused uses the refusal
  took 3.4 s and now takes 21 ms.
  <!-- A1/A2/A2-18 -->
- **Every `Link` field of an answer is read.** A JSON-LD context named by
  `rel="alternate"` in a second `Link` field was not found, and a comma
  inside a link's URL split the link.
  <!-- B2/T7/b2-T7-4, B2/T7/b2-T7-5 -->
- **`HTTP://example.org/o` is fetched as `http://example.org/o`**, as an
  import and as a JSON-LD context. A URL whose scheme was not in lower
  case was "not a web address". The IRI is kept as written.
  <!-- B2/T7/b2-T7-8 -->
- **An import that a catalog maps to a web URL gets the Fetch quick
  fix.** With the network off, an import such as `urn:book` mapped to an
  `https:` URL was unresolved with no fix, and its message did not name
  the mapping. The message now names the URL and the catalog, and "Fetch
  … and cache it" loads the mapped URL.
  <!-- B2/T7/b2-T7-3 -->
- **A catalog maps its entries with a namespace prefix, entities and
  `xml:base`.** A `<cat:uri>` entry in the OASIS catalog namespace was
  ignored, an entity of the DOCTYPE was not expanded, and an `xml:base`
  on `catalog`, `group` or `uri` did not apply. The catalog is now read
  by the same XML scanner as RDF/XML and OWL/XML. The URLs that relative
  entries resolve to have the same budget as a document's IRIs: past it, a
  relative entry maps nothing.
  <!-- B2/T7/b2-T7-1, B1/S9/B1-S9-4 -->
- **Two quick Fetch commands both fetch.** The second one replaced the
  first, so only one import was tried again. When the last import of the
  workspace is removed, the downloads still queued now stop.
  <!-- B2/T7/b2-T7-2, B2/T7/b2-T7-6 -->
- **An import written in two spellings (`<x>` and `<x/>`) gets a message
  for each spelling.** The second diagnostic named the first spelling.
  <!-- B1/S9/B1-S9-9 -->
- **A TriG edit after a failed directive in a graph block gets the
  diagnostics of a fresh parse.** The incremental parse read the block
  from the wrong place and kept a stale error.
  <!-- B2/T4/b2-T4-3 -->
- **Thousands of short SPARQL property paths with `FILTER` or `BIND`
  between them are checked.** More than 2,000 of them were "too large to
  check".
  <!-- B1/S2/S2b-3 -->
- **`format` and `format --check` take an empty JSON-LD file as
  formatted.** A file with nothing, only white space or only a byte order
  mark failed with exit 2.
  <!-- A1/S3/S3-10 -->
- **The VS Code Query Results panel sorts numbers exactly.** Integers past
  2^53 and long decimals were compared as floating-point numbers, so close
  values sorted in the wrong order. The CSV export keeps the panel's
  order.
  <!-- B2/T8/b2-T8-2 -->
- **An IRI with a `\u` or `\U` escape is coloured as one IRI** in VS Code,
  in Turtle, TriG, N-Triples, N-Quads and SPARQL. A `#` after the escape
  started a comment.
  <!-- B2/T8/b2-T8-17 -->
- **`turtle-lsp --help` and `help` no longer fail when the reader closes
  the pipe** (`turtle-lsp --help | head -1`). They panicked with exit 101.
- **`codes` reads its flags as the other commands do** (`--`, `-`,
  `--help=x`).
- **A code-action request for refactorings only gets no quick fix.**

## 0.26.0 — 2026-12-13

### Added

- **The VS Code extension on Open VSX**, for VSCodium, Cursor, Windsurf,
  Eclipse Theia and Gitpod: each release publishes the same `.vsix` files
  there as to the VS Code Marketplace.

### Changed

- **A shorter extension listing.** The description and README on the VS Code
  Marketplace and Open VSX say the same in fewer words, and the README lists
  the most used settings; the Settings editor describes every one.
- **The VS Code extension uses `vscode-languageclient` 12** (was 11) and
  `vscode-textmate` 9.4.0. It still needs VS Code 1.91 or later.
- regex 1.13.2, vscode-jsonrpc 10.0.2 in the tests, and newer
  `cargo-deny-action` and `action-gh-release` in CI.

## 0.25.0 — 2026-12-10

### Added

- **JetBrains plugin: the Query Results panel.** "▶ Run query" shows its
  results in the Query Results tool window, a tab per query, with the VS
  Code extension's page: sortable columns, IRIs shortened with the query's
  prefixes, Rerun with the inferred triples off, default or complete, Copy,
  and Export CSV or JSON. Without JCEF the results open as Markdown, as
  before.

### Changed

- **JetBrains plugin: an install or update asks for a restart.** The IDE
  reads the grammars' file types when it starts; without a restart `.ofn`
  and the other new file types had no colours until the next one.
- **serde 1.0.230.** 1.0.229 was yanked from crates.io.

### Security

- **serde_json 1.0.157**, past RUSTSEC-2026-0649 (deserializing a
  `RawValue` from a map skipped JSON validation) and RUSTSEC-2026-0650
  (parsing a `Value` from untrusted input could overflow the stack) in
  1.0.154.

### Fixed

- **RDF/XML completion of a long value** no longer takes seconds: what was
  typed of an IRI value (`rdf:resource`, `rdf:about`, `rdf:type`,
  `rdf:datatype`) is cut at its last `#`, `/` or `:` once, not once for each
  candidate term.

## 0.24.0 — 2026-12-05

### Added

- **A plugin for JetBrains IDEs** (IntelliJ IDEA, PyCharm, WebStorm and the
  others, 2024.3 and later, free editions included), in `editors/jetbrains`.
  It runs the server through LSP4IJ, bundles it for macOS, Linux and Windows
  (x64 and arm64), and colours the files with the VS Code extension's
  grammars. Settings | Tools | turtle-lsp takes the path of another binary.
  Each release attaches `turtle-lsp-jetbrains-<version>.zip`; see
  [JetBrains IDEs](README.md#jetbrains-ides).

## 0.23.1 — 2026-12-05

### Fixed

- **A literal with the language tag `prefix`, `base` or `version`** was
  written as `"x"@prefix`, which Turtle reads as a directive, in three
  places: the import cache of an RDF/XML, OWL Functional or OWL/XML import
  (the triple was lost), `query --format turtle` output, and `sh:in`
  completions. They now write such a tag in capitals, which reads back as the
  same literal.

## 0.23.0 — 2026-12-03

### Added

- **SKOS structure checks.** `skos-label-overlap` (on by default) warns on a
  concept that has one text, in one language, as two of `skos:prefLabel`,
  `skos:altLabel` and `skos:hiddenLabel`, which SKOS rule S13 makes disjoint.
  `skos-broader-cycle` and `skos-orphan-concept` are off until `lint.enable`
  lists them: the first for a `skos:broader` or `skos:narrower` statement on a
  loop, the second for a `skos:Concept` that no workspace document places in a
  hierarchy or a scheme.
  `skos-label-overlap` is a new warning on by default, so `check
  --max-warnings` can now fail on a vocabulary that passed before: add it to
  `lint.ignore`, or pass `--ignore skos-label-overlap`.

### Fixed

- **`shacl::validate_report` with `among` validates only those nodes
  again**, as in 0.21. In 0.22.0 the library function ignored `among` on a
  graph built with `Graph::new` and validated every focus node of every
  shape, so a caller that asked about a few nodes got results for all of
  them. The editor's dataset scope (a `.trig` or `.nq` file read over the
  shared graph, with the shared nodes its triples reach) is unchanged and
  no longer shared with the library function. As in 0.21, a nested shape's
  result can name a node outside `among`, and a node outside it that a
  shape targets is not validated: add such nodes to `among`, or validate
  with `None`.

## 0.22.0 — 2026-12-02

Fixes from a repo-wide audit of 0.21.3, one shared fix per cause
([docs/specs/audit-essentials.md](docs/specs/audit-essentials.md)).

### Fixed

- **A deep JSON-LD context no longer crashes the server or the CLI.** A long
  chain of term definitions, in a local file or a remote context, overflowed
  the stack; it now gives a `ContextOverflow` error at the term.
- **`check` fails when it should.** A SHACL warning with the same range and
  message as a violation hid the violation, and `check` exited 0; equal
  diagnostics now keep the most severe. A folder or entry that cannot be read
  is named, and `check`, `format` and `query` exit 2 (before, it was skipped
  without a word). `check --fix` writes each file's own fixes even when two
  file names print the same. A non-UTF-8 argument is a usage error (exit 2),
  not a panic.
- **Edits apply only to the text they were made for.** A quick fix from a
  diagnostic of an older text does nothing (it could delete the triple that
  replaced the line), in Turtle and in SPARQL; Replace fixes carry the text
  they replace (`data.was`). VS Code for the Web refuses a rename computed
  for an older text (ContentModified) instead of applying it at the wrong
  place. Closing an edited file without saving, or reopening an unsaved
  buffer, runs SHACL and reasoning again, so no stale results stay on other
  files. Typing during a workspace-diagnostics pass no longer leaves the
  diagnostics of deleted files and folders, and a file that can no longer be
  read stops giving its old triples.
- **The browser Editor keeps your work.** A second, read-only tab can no
  longer save, replace or revert files on disk. Save asks before it
  overwrites a file that changed on disk (Compare, Overwrite, Cancel). A
  workspace hand-over completes only after the tab's edits are stored, and a
  failed one keeps the workspace and the text in the first tab. A store
  conflict stays shown, and a move is all or nothing.
- **Prefixes resolve where they are used.** Rename, go-to-definition,
  hover, organise prefixes and completion use the prefixes in scope at the
  cursor, not those at the end of the file, in Turtle, SPARQL and JSON-LD.
  Renaming a `prefixes.ttl` prefix renames the uses in every Turtle file up to
  its own redeclaration and in the queries that use it. Organise prefixes
  keeps a prefix a broken statement uses. JSON-LD hover on a prefix shows its
  namespace. Completion of an `https://schema.org/` term imports
  `https://schema.org/`, and JSON-LD completion no longer adds a prefix under
  the name of an existing context term.
- **Inserted text is escaped for where it goes.** Completion inside a
  SPARQL query in a Turtle string escapes for the string's delimiter (a
  quote or backslash could end the string). JSON-LD key completion and
  rename escape and compare keys as JSON; a JSON-LD rename that cannot be
  written correctly is refused. An escaped JSON-LD prefix gives the right
  ranges and no longer panics in inlay hints.
- **SHACL answers.** A failed nested check (a SPARQL error or timeout, a bad
  path or pattern, `?failure`) is reported as a failure, not counted as
  "conforms", so `sh:not` and `sh:or` give no false violations. A dataset now
  reports the violations it causes on shared nodes. A `sh:pattern` the regex
  engine does not take is a failure, not a silently dropped check.
- **Limits hold.** `sh:lessThan` on large value sets, a cyclic `sh:path`,
  many results on one row, the class walk and SHACL-SPARQL stop at the
  budget and on cancel. In queries, `COUNT(DISTINCT …)` counts toward
  `query.maxBufferedRows`, `MINUS` stops at the time limit and on cancel,
  and `EXISTS` inside an aggregate counts toward the join-width limit.
- **Queries match RDF 1.2 triple terms** given as constants, in `VALUES` or
  from `TRIPLE()`.
- **Readers say when input is invalid.** N-Triples and N-Quads keep absolute
  IRIs as written (`/./` and `/../` were removed). A prefixed name whose
  escapes make an invalid IRI gets a warning. RDF/XML reports `rdf:datatype`
  with `rdf:resource`, property attributes on a node element (the common
  `<owl:Class rdf:resource="…"/>`), names that are not QNames, control
  characters and `]]>` in text, and malformed XML declarations. An imported
  ontology with such an error is now marked partial (`import-truncated`).

### Faster

Measured against 0.21.3 on the same machine
([docs/tickets/audit-performance/README.md](docs/tickets/audit-performance/README.md)).

- **Typing in the browser and in VS Code for the Web costs work for the
  change, not the file:** a keystroke on the last line of a 100,000-line
  file went from 3.1 ms to 0.07 ms of line tracking, and a Replace All of
  10,000 changes from 16 s to 5 ms. A lone CR now ends a line there too, as
  in the engine.
- **Code lenses** resolve 9 to 28 times faster beside 1,000 SPARQL files:
  they read the SPARQL file list without checking the disk each time.
- **Semantic tokens for the visible range** of a 100,000-triple file: 1.2 ms
  to 0.1 ms.
- **TriG:** an edit past the 64th statement of a graph block is spliced, not
  a full parse (12.5 ms to 4.7 ms a keystroke on a 2.4 MB file).
- **Completion** of a typed word: 1.3 to 2.3 times faster in Turtle, JSON-LD
  and SPARQL with many described terms; completion and hover outside a
  string no longer look for embedded queries.
- **Graphs with one large subject** (queries, SHACL): a 400,000-triple query
  went from 671 ms to 276 ms (a regression in 0.21.3).
- **RDF/XML and OWL/XML:** each name's IRI is built once per parse (a 20 MB
  ontology makes 92,970 interner lookups, not 566,851), and the XML scanner
  skips text with nothing to act on: a keystroke in a 2.4 MB RDF/XML file
  15.5 ms to 13.5 ms, completion in large RDF/XML and OWL/XML files about
  15% faster.

### Changed (library)

- `batch::Fix::edits` (the `check --fix` helper) changed from
  `(file, edits)` to `(input index, file, edits)`, so that two inputs with
  the same name keep their own fixes. Not listed when 0.22.0 was released.

## 0.21.3 — 2026-12-02

### Fixed

- **A triple that two files have is in a query's default graph once.** The
  default graph of `turtle-lsp query`, the Run query lens, `turtle/query`
  and the browser's Run button was a bag: a triple that two files had, or
  one file had two times, was in it once for each copy, so every pattern
  that matched it gave each solution again (2 to the power k rows for k
  such patterns) and `COUNT` and `SUM` counted it again. It is a set now,
  as RDF says. SHACL-SPARQL constraints and targets read the data the same
  way, and no longer find a violation in a repeated triple (#165).
- **A SHACL shape triple that two files have is one constraint.** A
  `sh:datatype`, `sh:property`, `sh:message` or other shape triple written
  in two files (or two times in one) was checked once for each copy: two
  errors for one violation, and a dataset (`.nt`, `.nq`, `.trig`) that
  repeated a triple of the shapes was given an error it did not cause.
- **`sh:equals`, `sh:lessThan`, `sh:lessThanOrEquals` and `sh:closed` give
  one result for a data triple two files have.** Each copy gave its own
  result; the extra ones counted against the 25,000-result limit and could
  hide real violations past it.
- **Document symbols show a type written two times once** (`ex:Person`,
  not `ex:Person, ex:Person`).

### Security

- **The VS Code extension bundles minimatch 11.0.10**, past the high
  advisory GHSA-cf2h-pxjq-68xw (quadratic compile time for long wildcard
  patterns) in minimatch 11.0.0 to 11.0.6 (pulled in by
  `vscode-languageclient`; it shipped 11.0.4).

## 0.21.2 — 2026-12-01

### Fixed

- OWL/XML completion no longer offers to declare a prefix that a `<Prefix>`
  element already names with no space before `name` (`xml:space="x"name=`):
  the added declaration made the prefix declared twice.
- OWL/XML completion no longer reads a `name=` inside another attribute's
  value of a `<Prefix>` element as the prefix it declares, which hid the
  prefix it does declare and offered to declare it again.

## 0.21.1 — 2026-11-29

### Changed

- **TurbOWL 0.2.3.** The reasoner is TurbOWL 0.2.3 (was 0.2.2). A blank
  node whose label ends in `_` and digits (`_:b_1`) now comes back from the
  reasoner under its own label, where 0.2.2 gave `_:b_1_0`. 0.2.3 also adds
  what an embedder that holds the closure needs (a run's changes); the
  editor does not use it.

## 0.21.0 — 2026-11-27

### Added

- **Rename in OWL Functional syntax and OWL/XML.** A rename of an IRI,
  from any file, edits the `.ofn` and `.owx` workspace files that use it
  too (and a `.owl` or `.rdf` that holds either syntax), and a rename can
  start inside one, on a full or prefixed IRI, an `IRI` or
  `abbreviatedIRI` value, or the text of an `IRI` or `AbbreviatedIRI`
  element. It was refused, and one such file blocked the rename of its
  terms in the whole workspace. Each use keeps its form (a full IRI; a
  prefixed name with its prefix, or another declared one for the new
  namespace; a value relative to an `xml:base`, when the new IRI starts
  with the same text), and the edited file must parse with no error and
  give the same triples with the new IRI. With no prefix for the new
  namespace, a Functional name is written as `<IRI>` and an
  `abbreviatedIRI` attribute as `IRI`; an `AbbreviatedIRI` element
  refuses. A use written with an entity or character reference, an IRI
  the OWL mapping implies with no text of its own, and a new name that
  breaks the file or changes its graph refuse the whole rename with the
  file, line and reason; a file with a syntax error refuses any rename of
  an IRI its text may spell, at its first error. A rename on a prefix
  declaration is refused. `rename.rdfXml` covers RDF/XML only. VS Code,
  Neovim and the browser editor offer rename in `.ofn` and `.owx` files.
- **Label and house-style checks in RDF/XML, OWL Functional syntax and
  OWL/XML.** `label-whitespace`, `duplicate-label` and `multiple-labels`
  (on by default, so an existing `.owl`, `.rdf`, `.ofn` or `.owx` file can
  get new warnings) and the house-style checks that `lint.enable` turns
  on run on these files, in the editors and in `turtle-lsp check`, with the same
  codes and settings as in Turtle. Each reads the literal's value (`&#32;`
  is a space), and each finding is a warning at the literal as the file
  writes it (RDF/XML's text or attribute value, a Functional literal with
  its tag or datatype, an OWL/XML `Literal` element) or at the term. None
  has a fix: no code action is offered, and `check --fix` leaves these
  files as they are. `duplicate-label` compares their labels with every
  other file's. A `missing-*` finding is reported in one file, the first
  by URI that declares the term; when that was one of these files, the
  finding was reported nowhere, and that file reports it now.
- **Label hints in RDF/XML, OWL Functional syntax and OWL/XML.** An
  opaque IRI (`obo:GO_0008150`) shows its label after it, outside the
  written text: after an attribute value's closing quote (`rdf:about`,
  `rdf:resource`, `IRI`, `abbreviatedIRI`), after the end tag of `<IRI>`
  or `<AbbreviatedIRI>` text, and after a Functional term. An RDF/XML
  element or attribute name, and a term written through an entity
  reference, get none. `inlayHints.labels` works as in Turtle, and the
  browser editor shows the hints in these files too.

## 0.20.0 — 2026-11-26

### Added

- **OWL Functional syntax (`.ofn`, and a `.owl` whose text is Functional)
  is read**, read-only but for completion. Its axioms become RDF triples by the
  W3C mapping (OWL 2 Mapping to RDF Graphs, section 2: annotated axioms
  with their `owl:Axiom` nodes, n-ary axioms, lists; SWRL rules as OWL API
  writes them), so its terms count in other files (hover with their
  labels, completion, no `unknown-term`), definition opens their
  `Declaration`, references, highlights, the outline (each term once),
  workspace symbols and folding work in it, and `query`, SHACL validation
  and reasoning read its triples; `query` with `CONSTRUCT` prints them.
  Its imports resolve like any other (workspace, catalog, `file:` IRI,
  cache or web, whatever content type the server sends;
  `text/owl-functional` is the registered one, and web requests ask for it
  last), and a fetched one is cached as N-Triples. A Functional file's own
  `Import`s are followed, in the editor as in `check`. turtle-lsp's own parser follows the grammar of the OWL 2
  specification and reports each error at its exact span with the code
  `ofn-syntax`: syntax errors that name what was expected, an undeclared
  prefix, a prefix name with a `:` before its end (`Prefix(a:b:=…)`), a
  prefix declared twice with two IRIs, an IRI that is not
  absolute, a language tag that is not BCP 47, too few operands
  (`ObjectIntersectionOf` with one, an empty `ObjectOneOf`), a cardinality
  that is not a non-negative integer, a `HasKey` with no property, an
  `rdf:PlainLiteral` whose tag after the last `@` is not BCP 47, and
  `Import` or an ontology annotation after the axioms. An
  `rdf:PlainLiteral` with no `@` is read as OWL API reads it, a plain
  string (`xsd:string`), with an `ofn-syntax` warning. The parse goes on at the next
  axiom after an error, and an axiom with an error gives no triples. The
  mapping stops, with an error, past 16 bytes of IRIs, 2 triples or 16
  bytes of literals per byte of text, so an annotated n-ary axiom, whose
  annotations repeat for each pair, stays in proportion to its text. It reads what OWL API, ROBOT and Protégé write (the standard
  prefixes declared again, `#` comments, SWRL `DLSafeRule`): the OBO edit
  files of CL, UO, RO and HP parse with no error and give ROBOT's graph,
  but for what OWL API writes otherwise (the parse and mapping of
  `hp-edit.owl`, 31 MB, take about 60 ms; `check` on it about 0.1 s). The
  78 Functional-Syntax inputs of the approved W3C OWL 2 test cases parse,
  and the 57 with an RDF/XML text map to its graph but for 6 whose texts
  differ. `check` reports the errors with the usual exit codes, and runs
  the lints RDF/XML gets. VS Code gives `.ofn` the language "OWL Functional
  Syntax" with highlighting, Neovim the file type `ofn` (with no
  modelines in `.ofn`, `.owl` and `.rdf` files, where `ex:` reads as one), and the
  browser editor its own colouring; each gets these features and offers no
  formatting, rename or code actions that edit the file there
  (an editor with static capabilities, as Neovim, gets the "Fetch and
  cache" quick fix on an unresolved web import).
- **Completion in OWL Functional syntax**: Ctrl+Space in a `.ofn` file (or a
  Functional `.owl`) offers what the
  grammar takes at the cursor, read from the tokens before it, so it works
  while the axiom is half typed: `Prefix` and `Ontology` before the
  ontology, the axiom keywords inside it, and inside a construct the
  expressions its next operand may be (`ObjectSomeValuesFrom` in a class
  expression's slot) with the entities of the slot's kind: classes,
  datatypes, object, data or annotation properties, individuals. After
  `prefix:` it offers that namespace's terms, from the bundled vocabularies
  (with their labels) and the workspace, of the slot's kind; at a bare
  position also the declared prefixes, and the well-known ones once a letter
  is typed; the keywords and prefixes keep their places when a slot has
  more than 200 terms. A term or prefix the
  file does not declare adds its `Prefix(p:=<…>)` line after the other
  declarations (before `Ontology(` when there are none). A client with
  snippets gets each keyword with its operands as placeholders. VS Code
  registers completion for the `ofn` language, and the browser editor
  offers it there too. Nothing is offered in a full IRI (`<http://…`), a
  string or a comment.
- **Completion in OWL/XML and RDF/XML** (`.owx`, `.owl`, `.rdf`), in VS
  Code, Neovim and the browser editor. What may come at the cursor is read
  from the elements open there, so it works in a file half typed. In
  OWL/XML: after `<`, the elements the schema takes (inside `Ontology` in
  its order, `Prefix` only before the imports, annotations and axioms;
  inside a construct, those its next operand may be); in `IRI` and
  `datatypeIRI` values and `IRI` elements, the terms of the element's kind
  as full IRIs; in `abbreviatedIRI` values and `AbbreviatedIRI` elements,
  `prefix:local` names. With snippets, an entity's element is written whole
  (`<Class IRI="…"/>`) and any other element with its end tag. In RDF/XML:
  after `<`, `rdf:Description` and the classes where a node element goes,
  the properties (ranked by the node's types) where a property element
  goes, as qualified names over the prefixes in scope; in `rdf:about`,
  `rdf:resource` and `rdf:datatype`, the subjects, the IRIs of the kind
  the property takes (ranked by its range) and the datatypes, as full IRIs or as `&name;local`
  after a DOCTYPE entity. In both: after `</`, the name of the innermost
  open element; after a space in a start tag, the attributes the element
  takes and does not have yet (`IRI` or `abbreviatedIRI`, never both). In
  RDF/XML also the four values of `rdf:parseType`, and the classes in an
  `rdf:type` attribute. In a value whose closing quote is not typed yet, an accepted
  item replaces only the IRI typed so far: the `>` or `/>` that ends the
  tag, and the text after it, stay. A term of a well-known vocabulary the document
  does not declare adds its `<Prefix>` element (OWL/XML) or its `xmlns:p`
  on the root element (RDF/XML). Nothing is offered in comments, the
  prolog, a literal's text or `rdf:parseType="Literal"` content. A `.owl`
  that holds Turtle or OWL Functional syntax gets that syntax's completion
  in VS Code too. In VS Code, Ctrl+Space opens the list inside an
  attribute value: VS Code's XML language does not suggest inside strings
  while typing.

- **OWL/XML (`.owx`, and a `.owl` or `.rdf` whose text is OWL/XML) is
  read**, read-only but for completion (above), as OWL Functional syntax is. turtle-lsp's own reader
  checks the text against the OWL 2 XML Serialization (its schema and
  prose) and builds the tree the Functional parser builds, so the axioms
  become the triples of the same W3C mapping and every feature that reads
  Functional syntax reads OWL/XML: hover, definition, references,
  highlights, the outline, workspace symbols, folding, the lints RDF/XML
  gets, `check`, `query`, SHACL validation and reasoning. Relative IRIs
  resolve against `xml:base` and the file's URL, as XML Base says; where
  OWL API, which joins a relative IRI to the `xml:base` as strings, reads
  another IRI (ROBOT writes `IRI="/Book"` under
  `xml:base="http://example.org/lib"`), an `owx-syntax` warning names
  both. IRIs written through
  DOCTYPE entities, as Protégé writes them, are read. Errors are at their
  exact spans: `xml-syntax` for the XML, `owx-syntax` for the rest (an
  unknown or misplaced element, a missing or unknown attribute, both or
  neither of `IRI` and `abbreviatedIRI`, an undeclared prefix, an IRI that
  is not absolute, too few or too many operands, an entity of the wrong
  kind, a bad cardinality, `nodeID` or language tag), each message in the
  words of the Functional errors. An axiom with an error gives no triples,
  and the rest is read; an error in `ontologyIRI` or `versionIRI` stops
  only the header, the imports and the ontology annotations. A `.owx` that
  holds RDF/XML or other XML gets one `owx-syntax` error at its root;
  `.xml` files are not read. Imports of OWL/XML load (workspace, catalog,
  `file:` IRI, cache or web; `application/owl+xml`, the type the
  Recommendation names, is asked for last), a local one in place and a
  fetched one cached as N-Triples, and an OWL/XML file's own `Import`s are
  followed; between RDF/XML and OWL/XML the text decides, whatever the name
  or content type says. SWRL rules, `nodeID`s and literals are read as
  OWL API writes them, as ROBOT 1.9.11's output of a neutral fixture shows
  (`tests/owx/`); an `rdf:PlainLiteral` with neither an `@` nor an
  `xml:lang` is read as OWL API reads it, a plain string (`xsd:string`),
  with an `owx-syntax` warning, as in Functional syntax. With `OWX_ROBOT=1`
  (after `tools/corpus/robot-owx.sh`), ROBOT's OWL/XML of the six OBO
  Functional files gives the graph of their source, their 46 SWRL rules
  included, but for the declarations OWL API adds and the SWRL variables
  it moves to `urn:swrl:var#`. The W3C OWL 2 test cases have no OWL/XML
  texts; their 78 Functional texts, written as OWL/XML by a test-only
  printer, read back to the same tree and graph (78 of 78; not an
  independent check, as one hand wrote both). ROBOT's OWL/XML of
  `hp-edit.owl` (52.6 MB, 438,110 triples) reads and maps in about 152 ms
  (its Functional form, 31 MB, in about 65 ms: the difference is the XML
  scanner's cost per byte); at over 50 MB it is left out as a workspace
  file. A generated 33.7 MB document takes about 110 ms
  against a budget of 1,100 ms, reading is linear in the text however
  long a base or a prefix IRI, and a keystroke in a 1.1 MB OWL/XML file
  takes about 5 ms. `format` passes over OWL/XML in a folder and says
  "not formatted: OWL/XML" for a named file; a rename of a term an OWL/XML
  file uses is refused. VS Code (desktop and web), Neovim and the browser
  editor serve `.owx` files in their XML language; the VS Code
  extension maps `*.owx` to XML by default (`files.associations`, which a
  user's own entry overrides).

- **RDF/XML files (`.owl`, `.rdf`) are workspace files**; only a rename
  and completion edit them. Their
  content decides the syntax, so Protégé's default `.owl` is read as RDF/XML
  and a `.owl` holding Turtle as Turtle. An empty one, or one of white space
  only, is RDF/XML: no Turtle completion or formatting is offered in it until
  Turtle is written there. `check`, `query`, reasoning, SHACL,
  the graph view and the Query Results panel read them, and an `owl:imports`
  of an ontology a workspace file states needs no catalog.
- **Editor features inside RDF/XML**: hover, definition, references, the
  reference lens, outline, folding and type hierarchy on the exact attribute
  value or qualified name, and diagnostics: `xml-syntax` and `rdfxml-syntax`
  with recovery, SHACL results, reasoning findings, `invalid-literal`,
  `undescribed-term`, `unknown-term` (a misspelt vocabulary term, its "did
  you mean" in the message, with no fix) and `deprecated-term`. VS Code,
  Neovim and the browser editor attach to these files and keep them in
  their XML language.
- **Rename in RDF/XML.** A rename of an IRI, from any file, edits the
  RDF/XML workspace files that use it too, and a rename can start inside
  one, on a start or an end tag. Each use keeps its form (a relative value
  as the shortest relative reference that resolves to the new IRI, in its
  own style when one does; `&ex;local`; a value with `&amp;` or `&apos;`
  written again whole; a prefixed or default-namespace name in both tags;
  an `rdf:ID`), and the edited file must give the same triples with the
  new IRI. A use that cannot be rewritten exactly (read from an entity,
  written with character references, implied by the syntax, a new
  namespace with no prefix in scope) refuses the whole rename with the
  file, line and reason; for an IRI the syntax implies, the line and
  column of the element or attribute that implies it. An RDF/XML file
  with a syntax error, or with `<!ATTLIST>` default values, refuses any
  rename of an IRI its text may spell (the IRI, or its local name), at its
  first error: the parser may not read every use there. prepareRename
  refuses where every new name would be refused, with rename's message. A
  client that supports change annotations (VS Code) shows the RDF/XML
  edits to confirm first, with each open file's version. The new setting
  `rename.rdfXml` (on by default) turns it off.
- **turtle-lsp's own RDF/XML parser**, which keeps the place of every term:
  166/166 on the W3C RDF/XML suite, and the same graph as oxrdfxml on BFO, RO
  and PATO (FOAF differs in two comments, where XML makes a line end in an
  attribute value a space). A keystroke in PATO (20 MB) takes about 90 ms.
  RDF 1.2 triple terms (`rdf:parseType="Triple"`, `rdf:annotation`,
  `rdf:annotationNodeID`) are read under any `rdf:version`: their grammar has
  no version condition, and RDF 1.2 leaves a missing or contrary announcement
  to the parser. oxrdfxml drops a `parseType="Triple"` element without a word
  unless the version is `1.2`. `its:dir` is read only under `1.2` or `1.2-basic`.
  `rdfxml-syntax` errors where oxrdfxml reads on: the withdrawn `rdf:bagID`
  (as `rdf:aboutEach`), `rdf:annotation` with `rdf:annotationNodeID` on one
  element, and either on `parseType="Collection"`. `xml-syntax` errors: an
  XML declaration that is not first, an empty prefixed namespace in XML 1.0,
  and a namespace declaration Namespaces in XML reserves (`xml` or `xmlns`).
  An import with one of these keeps every triple read around it and gets an
  `import-truncated` warning that names the first. The XML literals of one
  parse (`rdf:parseType="Literal"`) total at most 16 bytes per byte of text,
  plus 1 MiB: each element in such a literal writes its namespaces again, so
  one with many elements in a long namespace could be thousands of times
  its text. Past that, one `rdfxml-syntax` error says so, and that literal
  and the ones after it give no triple.
- **Imports name what they cannot read.** An import in Manchester syntax
  fails with a message naming the format and how to save it as RDF/XML or
  Turtle in Protégé. A workspace file in Manchester syntax gets
  `unsupported-syntax`: an error when an import is read from it, else a
  warning. An RDF/XML, Functional or OWL/XML import with an error part way
  through keeps what it could read and gets an `import-truncated` warning
  with the line and column.

### Changed

- **`check .` reads `.owl` and `.rdf` files**, so a repository that holds
  copies of other projects' ontologies can get new diagnostics and a
  different exit code from them. Exit 1 where it was 0: an XML or RDF/XML
  error (`xml-syntax`, `rdfxml-syntax`; an empty `.owl` or `.rdf` has no root
  element), a `.owl` holding broken Turtle or
  JSON-LD, a Manchester file that an import is read
  from, and with `--max-warnings 0` one that nothing imports. A `.ofn`, or a
  Functional `.owl`, with an `ofn-syntax` error. A `.owx`, or an OWL/XML
  `.owl` or `.rdf`, with an `xml-syntax` or `owx-syntax` error. Exit 2 where it
  was 0: a `.owl` or `.rdf` over 50 MB or not in UTF-8. Leave the exit 1
  codes out with `--ignore` or `lint.ignore` in `turtle-lsp.json`. Exit 2 has
  no opt-out: keep such files in a hidden folder or in `build/`, `dist/` or
  `target/`, which `check .` does not read.
- **An import that is not UTF-8 is not read** (any syntax, fetched, cached or
  local); its `unresolved-import` says where the first bad byte is. It was
  read with the bad bytes replaced.
- **Nothing but rename and completion writes RDF/XML, and nothing but
  completion writes OWL Functional syntax or OWL/XML**: formatting, quick
  fixes and `check --fix` leave them alone (completion: see above);
  `format .` passes over them, and a named
  `format onto.owl` says "not formatted: RDF/XML" (or "not formatted: OWL
  Functional syntax", "not formatted: OWL/XML"). A rename of a term that an
  OWL Functional or OWL/XML workspace file uses is refused and names the
  file. A `.owl` or `.rdf` that holds Turtle or JSON-LD is read, formatted
  and fixed as that syntax by the command line and by editors other than
  VS Code.
- **VS Code registers formatting, rename, completion and code actions
  dynamically**: formatting and code actions for every file but `.owl`,
  `.rdf`, `.owx` and `.ofn`, completion for every file, so it
  lists no turtle-lsp formatter for XML or OWL Functional syntax, and
  rename for `.owl` and `.rdf` files too (not `.owx` or `.ofn`). Other
  editors get the same static capabilities as before. The RDF Editor and
  Neovim offer rename in `.owl` and `.rdf` files too, not in `.ofn` files;
  in an `.owx` file the server refuses it.
- oxrdfxml is now only a test dependency.
- **The bundled GS1 Web Vocabulary is 1.19** (was 1.18): it adds
  `gs1:packagingInfo` and the location roles `CROSS_DOCK`,
  `RESTRICTED_AREA` and `SECURED_AREA`, and deprecates
  `gs1:productSustainabilityInfo`. The list has 24,144 terms.
- The browser editor uses Monaco 0.56.0 (was 0.52.2).
- **A new name reads the same in every file.** `<iri>` is that IRI; a bare
  name with `://`, or whose part before `:` is no declared prefix but could
  be a scheme (`urn:ex:a`), is an absolute IRI; else a prefixed or a local
  name. An empty name is refused. From Turtle, `nope:x` with no `nope:`
  prefix was refused as an undeclared prefix; it is now the IRI `nope:x`.
- **An edit costs less in a workspace whose JSON-LD files name `file:`
  contexts.** The server stores each such context URL in one spelling when
  it reads the document, so an edit compares strings instead of
  normalising every stored URL. In the benchmark with 200 such documents, a
  Turtle keystroke takes 0.1 ms instead of 0.2 ms (the figures are rounded
  to 0.1 ms).

### Fixed

- **Definition, hover and proof links into a catalog-mapped `.owl` import open
  the right line.** They pointed at the lines of a converted copy.
- **A closed file that starts with a byte order mark is read as the editor
  reads it.** A rename's edits in such a `.rdf` landed one column off on
  its first line, and such a `.ttl` was not parsed at all, so a rename left
  its uses out.
- An RDF/XML import with an error part way through lost everything after it
  without a word; a Manchester `.owl` loaded as empty Turtle; an OWL/XML one
  failed with an RDF/XML error (it is now read as OWL/XML); a single-quoted
  `<!ENTITY>` value failed.
- **A JSON-LD document follows each change of the context it names, also
  when it was opened or changed during the workspace index.** A JSON-LD
  document opened while the server indexed the workspace, a file changed on
  disk during the index, or a file opened or edited while the server parsed
  files again after a prefix change could keep the context its discarded
  parse had asked for. Then an edit, save or close of its real context file,
  or the arrival of a fetched context, did not reach it, and its triples and
  diagnostics stayed stale until the document itself changed. The server now
  records the contexts of a parse only when it keeps the parse, and forgets
  those of a closed document that the index does not hold (an `untitled:`
  one).
- **Browser editor: Escape works again after the diff view has been open.**
  Once Preview Formatting or Compare with Saved had been shown, a key
  binding of the closed view took every later Escape: the command palette
  stayed open, and Escape no longer removed extra cursors, cleared the
  selection or left a snippet.

### Security

- `url` 2.5.9 (RUSTSEC-2026-0592: a stack overflow in `Url::origin()` on
  nested `blob:` URLs).

### Internal

- **The largest files are split into parts, with no behaviour change but
  the fix above.** The knowledge index (`src/knowledge/`), the workspace
  (`src/workspace/`) and the server (`server::Embedded`) hold one part per
  file, the job runner is `src/worker.rs`, and the unit tests of the largest
  modules are in files of their own. The `boundaries` test reads Rust tokens
  instead of line shapes, and it also checks that nothing below the server
  names it, that product code never names the test oracle, and that the
  libraries name no LSP or JSON crate.

## 0.19.0 — 2026-11-17

### Added

- **The command line reads standard input.** `check -` and `format -`
  take the text from standard input; `--stdin-filename PATH` (default
  `stdin.ttl`) gives its path, so it is checked as that file, with the
  rest of the workspace as context, without saving it. `format -` prints
  the formatted text.
- **`check --min-severity error|warning|info|hint`** leaves out less severe
  problems, as `--ignore` does, and **`--max-problems N`** caps the
  problems printed over the whole run. A last line on stderr counts what
  was not printed, by severity, and says how to see it; JSON
  `summary.notShown` counts it too.
- **`turtle-lsp codes`** lists every diagnostic code with whether it is on
  by default, and **`turtle-lsp explain CODE`** says what one means and how
  to turn it on or off in `turtle-lsp.json`. Both take `--format json`.
- **`format --format json`** lists each file formatted, would-format or not
  formatted with its reason.
- **With `--format json`, a failure is JSON too**: a bad flag, a missing
  path or a query syntax error prints `{"error": {"message": ...},
  "version": 1}` on stdout besides the message on stderr. stdout is always
  one JSON value.
- **`turtle-lsp --help` ends with examples** of the common tasks; a test
  runs each.
- **One command installs the server**: `curl -fsSL
  https://raw.githubusercontent.com/abhishekkundu25/turtle-lsp/main/install.sh
  | sh` on macOS and Linux, `irm .../install.ps1 | iex` on Windows. It
  checks the archive against the release's `SHA256SUMS` (and, with
  `TURTLE_LSP_VERIFY=attestation`, its build attestation), asks nothing, and
  changes no `PATH`. `TURTLE_LSP_VERSION` pins a release.
- **A GitHub Action**: `uses: abhishekkundu25/turtle-lsp@vX.Y.Z` installs
  turtle-lsp on any runner and puts it on `PATH`.
- **The extension for Windows on ARM** (`win32-arm64` on the Marketplace),
  with a native ARM server.
- **A server build for Windows on ARM** (`turtle-lsp-win32-arm64.zip`), and
  each server archive also under a name with its version. `install.ps1`
  falls back to the x64 build on ARM for a release without one.

### Changed

- **A hover whose proof is slow waits for it**, instead of saying "The
  proof is still being worked out; hover again". It arrives usually under
  2 s, a few seconds when another term's search runs first (VS Code shows
  it as loading; Neovim opens it when it arrives), with the proofs or with
  what the search found by its time limit. Hovering another term drops it,
  and in VS Code so does moving away. In Neovim, where the hover window
  stays open, hovering again meant closing it and coming back.
- **The concise output of `check` stops at 50 problems** unless
  `--max-problems` says otherwise (`0`: all), so a large workspace does not
  fill an agent's context. The most severe problems are kept, then printed
  in the usual order, and a line on stderr says how many were left out. A
  report written with `--output-file`, and the `json`, `github` and
  `sarif` formats, are not capped unless asked.
- **`--max-diagnostics` keeps each file's most severe problems**, not its
  first ones, and says on stderr how many it left out.
- **`format` exits 2 when it cannot write to stdout**, except when the
  reader stopped early (`| head`).
- **The VS Code extension uses `vscode-languageclient` 11** (was 10.1.2).
  It needs VS Code 1.91 or later, the extension's minimum already.

### Fixed

- **SPARQL names may use characters past U+FFFF** (#109): `ex:😀a`, `?😀`
  and `_:😀` were syntax errors, although the SPARQL grammar allows them, and
  "Shorten IRI" could turn a valid IRI into such a name and break the query.
- **A keyword that starts a prefixed name is the name**: with `a:` declared,
  `GRAPHa:g { ... }` passed as a GRAPH pattern on `a:g`, and `GRAPH:g` the
  same with `:` declared; `?s a::p` was read as `a` and `::p`. SPARQL reads
  the longest token, so each is one prefixed name, and now an error there.
- **Background reasoning stops when newer work comes in, and after 10 s.**
  An edit or a newer run stops the run going on, between TurbOWL's rounds,
  instead of letting it finish and queueing the next behind it. A run that
  takes longer than 10 s stops there. Either way hover keeps showing the
  last result until a run finishes. A stop at the time limit is said once,
  as a message, until a run finishes again (and each time in the log and
  the progress), with how to turn reasoning off. The same limit holds in
  the browser.
- **Hover reads the inferred types up to `turtle.reasoning.maxTriples`.**
  An `owl:sameAs` chain of 30,000 nodes, one property each, infers nearly
  two billion triples; reading them for hover had not finished after 90 s.
  Reading now stops at the limit (as queries do), and hover says the list
  may be incomplete. That chain now takes about 0.2 s.
- **Editing, opening or closing a SPARQL file no longer reruns reasoning**:
  a query adds no triples. Opening, closing or saving a file whose triples
  did not change reasons no round.
- **The progress "TurbOWL: reasoning…" ends** when an edit drops a run's
  result and no newer run is going on, instead of staying on until the
  next run.

### Security

- **`turtle.reasoning.rules` is restricted in untrusted VS Code
  workspaces.** Only your user setting counts there, or the default
  (`default`, which stays on now that a run is capped): neither the
  workspace's settings nor its `turtle-lsp.json` can choose the rules.

## 0.18.0 — 2026-11-13

### Fixed

- **No false `unknown-term` warning on a term that only a specification
  defines** (#106): the 14 XSD constraining facets (`xsd:minInclusive`,
  `xsd:pattern` and the others, used inside `owl:withRestrictions`),
  `owl:real` and `owl:rational`, `rdf:reifies`, `rdf:dirLangString` and
  `rdf:langRange`, `rdfs:Proposition`, the three OWL-Time units its
  namespace document leaves out, `as:closed` and three XHTML vocabulary
  terms. Each is listed with its specification section in
  `data/vocab-patches.tsv`. On the W3C test suites, 160 of the 211
  `unknown-term` warnings were false; none is left.
- **`rdf:_1`, `rdf:_2` and every other container membership property are
  known**, with a hover that cites RDF Schema. `rdf:_0`, `rdf:_01` and
  `rdf:_x` are still reported.
- **EARL is checked in its real namespace**, `http://www.w3.org/ns/earl#`.
  It was bundled under the `https` spelling, so EARL reports got no
  hover, completion or typo checks.
- **Hover says "From the X vocabulary" only for a term the vocabulary
  has.** It said so for any IRI in the namespace, `rdfs:lable` included,
  beside the warning that the term is unknown.
- **The DBpedia ontology no longer offers 578 names in Urdu script** in
  completion and "did you mean". DBpedia never defined them.

### Changed

- **The bundled vocabularies come from their publishers' current
  releases**, each pinned by URL, version and SHA-256 in
  `data/vocab-sources.tsv`: schema.org 30.1, QUDT 3.5.3 (`qudt`, `unit`,
  `quantitykind`, `qkdv`, `constant`, `prefix`, `sou`), the DBpedia
  ontology snapshot of 2026-07-22, GS1 Web Vocabulary 1.18, DPV 2.3, RDA
  Unconstrained elements 5.5.2, RiC-O 1.1, GeoNames ontology 3.3,
  GeoSPARQL 1.1, DCAT 3, DOAP, Open Graph, ShEx, vCard, SPARQL Service
  Description and Activity Streams. They were the 2022 data of the npm
  package `@zazuko/rdf-vocabularies` 2023.1.19. The list grows from 20,993
  to 24,140 terms in 81 vocabularies.
- **GS1 is checked in `https://ref.gs1.org/voc/`**, its current
  namespace, and in `https://gs1.org/voc/` (the only one before) and
  `https://www.gs1.org/voc/`. **DPV is checked in
  `https://w3id.org/dpv#`**, its current namespace, instead of
  `http://www.w3.org/ns/dpv#`.
- **More deprecated terms get the `deprecated-term` hint**, whichever
  marker their publisher uses: `owl:deprecated`, `owl:DeprecatedClass` and
  `owl:DeprecatedProperty` (Activity Streams), `schema:supersededBy`
  (schema.org), `qudt:deprecated` (QUDT 3) and RDA's deprecated status. 688
  terms carry the hint, up from 74, among them 95 of schema.org, 204 of
  GS1, 192 of QUDT and 129 of RDA. Completion ranks them below current
  terms.
- **Terms their publishers removed are reported as unknown**: the
  deprecated units and quantity kinds QUDT 3 purged, the RiC-O properties
  renamed in 1.0, the personal-data categories DPV moved to an extension
  and the terms DBpedia withdrew.
- **A vocabulary term's comment in hover and completion is its first
  paragraph, at most 240 characters**, ending at the end of a sentence, or
  at a word followed by "…" when no sentence ends in time. It was cut at
  600 characters, wherever that fell, without a mark.
- GeoSPARQL's `geof` and `geor`, which had no terms and were not checked,
  are no longer listed.

### Internal

- **`@zazuko/rdf-vocabularies` is gone**: the root `package-lock.json`
  holds 25 packages, down from 43, with the two parsers that replace it. `data/vocab.tsv` is built by
  `tools/check-vocab.sh` from the rows of `data/vocab-sources.tsv`: 22
  vocabularies downloaded from their publishers, 59 read from extracts
  under `data/vocab-frozen/`, and the corrections of
  `data/vocab-patches.tsv`, each with its reason. The script checks every
  hash and fails when the committed list differs; CI runs it, and the
  nightly run downloads every source again. `npm run vocab` writes the
  list.

## 0.17.1 — 2026-11-11

### Documentation

- **The VS Code Marketplace page no longer says reasoning is off by
  default.** It has been on since 0.17.0, with TurbOWL's default rules. The
  page now describes the Query Results panel and its Inferred choice
  instead of the Markdown table, and lists `turtle.query.reasoning`.
- **Reasoning near the top of both READMEs**: inferred types on hover with
  their proofs, contradictions as diagnostics, and SPARQL over inferred
  triples, with demos of the browser editor (`assets/hover-proof`,
  `sparql-reasoning` and `graph-view`, each as GIF and MP4).
  `node web/demo/record.mjs` records them again.
- The extension's description and keywords mention reasoning.

## 0.17.0 — 2026-11-11

### Changed

- **Reasoning is on by default**, with TurbOWL's default rules
  (`turtle.reasoning.rules` = `default`): hover shows a resource's inferred
  types with their proofs without setting anything. Its findings stay off
  (`turtle.reasoning.diagnostics`), and so does reasoning in queries
  (`turtle.query.reasoning`). On most workspaces a run takes milliseconds
  and a few MB, in the background after a pause in typing. To turn it
  off: `turtle.reasoning.rules` = `off`, in the editor's settings or in
  `turtle-lsp.json` (`"reasoning": { "rules": "off" }`).

## 0.16.1 — 2026-11-10

### Fixed

- **A file with `[`, `]`, `^` or `|` in its name or folder no longer breaks
  reference lenses.** The server wrote such a file's URI with those
  characters as they are, which is not a valid URI. Each request that
  returned a location in the file failed with `valid uri: ParseError`: the
  reference lens of every term the file uses, in every file, and Find
  References, Go to Definition, rename and workspace symbols. `check --fix`
  applied no fix to such a file. The URI now escapes them, as VS Code's
  does.

- **Go to Definition into an import whose IRI has a letter outside ASCII no
  longer fails.** An import fetched while the import cache cannot be written
  is named by the IRI its importer wrote, and an IRI may hold what a URI
  may not. Its location is now that IRI as a URI, the URL it was fetched
  from. A name that is no URI even so no longer panics a request: its
  location is left out, and an edit that needs it is refused.

## 0.16.0 — 2026-11-10

### Added

- **Query Results panel in VS Code, on desktop and web.** ▶ Run query
  opens a sortable table beside the query, with rows, time, files read and
  an inferred-triples note. Each query file has one panel; rerun updates
  it. Choose inferred rules per run, copy as TSV or export CSV / JSON.
  Other editors keep the Markdown document.

- **Reasoning, with proofs.** With `turtle.reasoning.rules` set to
  `default` or `complete`, the server runs TurbOWL, an OWL 2 RL reasoner,
  over the workspace and its loaded imports. A run starts when a document
  opens or closes, on save, and after a pause in typing. It runs in the
  background, and a long run shows progress. Hover on a resource adds an
  "Inferred" section: each type the rules infer and no document states,
  with its proof folded under it. Each step names its W3C rule, and each
  triple the proof rests on is a link to its file and line. TurbOWL's
  findings, such as a member of two disjoint classes, are diagnostics with
  `turtle.reasoning.diagnostics` (off by default: SHACL shapes often check
  the same rules), on the term at fault (code `turbowl/<rule>`): one sentence in
  the file's short names, and each triple of the proof as related
  information at its line (or, in an editor without it, as lines of the
  message). An RDF list, such as an `owl:AllDisjointClasses` list, is one
  item, in hover too. Types that rest on no triple of a document, such as
  `xsd:integer`'s `rdfs:Datatype`, share one line in hover, without proofs. `default` runs TurbOWL's default rules; `complete`
  runs every W3C OWL 2 RL rule and is slower. `turtle.reasoning.maxTriples`
  (default 2,000,000) is the most triples a run reads; past it the run is
  skipped with a note (`reasoning-skipped`), and `turtle-lsp.json` cannot
  raise it. Reasoning is off by default, and while it is off nothing runs.
  The browser editor reasons too, on its one thread, and has both settings.
  Proof searches have time limits, natively and in the browser: a hover's
  proofs stop after 2 s in all, and a run's explanations of its findings
  after 1 s in all, shared out so that one costly proof stops only itself.
  A type whose proof was stopped says "proof search stopped at its time
  limit", and a finding keeps its message without a proof. Hovering the
  same term again answers at once.

- **Queries over inferred triples.** `query.reasoning` (`off`, `default`
  or `complete`; off by default) makes a query reason over its own snapshot
  with TurbOWL and run over the written triples plus the inferred ones, so
  `?x a ex:Organisation` finds what a range or a subclass implies. It
  applies to ▶ Run query, `turtle/query` (its `reasoning` parameter, and an
  `inferred` member in the answer), `turtle-lsp query --reasoning` and the
  browser editor's query pane (an Inferred choice beside Run, on with the
  default rules there). With reasoning on, the queried files and the
  workspace's external imports form one graph, with all their triples and
  everything TurbOWL infers, without a filter. `turtle/query` with `files`
  reads only those files plus external imports. Results report the inferred
  count and findings, or that the input or inferred triples exceeded
  `turtle.reasoning.maxTriples`. The latter note says "TurbOWL inferred more
  than N triples, over the reasoning limit". The CLI and Run query share
  the note's sentence. Time limits and cancel stop reasoning and reading
  triples. The browser pane has Cancel, a watchdog past the time limit,
  a crash hint and one query at a time to the worker. Its sample's
  `reasoning/` folder has queries 04–12 to try. Changing `query.*` settings
  re-runs nothing. Updates never see inferred triples. Off is unchanged.

### Fixed

- **Accepting a JSON-LD completion no longer breaks a string elsewhere in the
  file.** Completion found the cursor's place with its own reading of the
  text, which did not know comments. A quote inside a `/* */` comment could
  make the edit that adds a prefix to `@context` land inside a string.
  Completion now reads the text as the parser does: comments are skipped,
  single-quoted strings are strings, and a cursor inside a comment offers
  nothing. The word a completion replaces no longer takes in a comment or a
  string next to it.

### Internal

- **Editor extensions live in one place, apart from the core.** The
  requests and commands beyond the LSP standard (`turtle/graph`,
  `turtle/query`, Run query) are in `src/extensions/`; the server routes
  them through one entry and lists them from one function. The parser, the SPARQL lexer, the graph and
  the SHACL engine no longer reach into server code: SHACL takes its JSON
  check and clock from the caller. A test fails when core code depends on
  an extension or a library module reaches outside the libraries. No
  behaviour changes; the code is about 16 lines shorter.

## 0.15.1 — 2026-11-05

### Fixed

- **In the browser, a repository's `turtle-lsp.json` can no longer change
  shared JavaScript state.** A `__proto__` key in the file reached
  `Object.prototype` in the web extension host. The settings code now skips
  `__proto__`, `constructor` and `prototype` wherever it reads a key.
- **In the browser, the 50 MB limit is checked before a file is read.** Each
  file's size comes first; only files that fit what is left are read, eight
  at a time. A file too large for what is left is skipped and counted, and
  smaller files after it are still read.
- **`turtle/query` results in the browser keep their literals as stored.** A
  literal that held the server's internal `file:///workspace/<n>/` address
  came back rewritten. Addresses are now rewritten only in messages,
  tooltips and hover text, and in IRIs.
- **VS Code on the desktop says when a folder is not on disk.** Since 0.15.0
  the extension was enabled in a GitHub Repositories window but did nothing.
  It now starts no server there and offers to clone the repository or open
  it in vscode.dev.

## 0.15.0 — 2026-11-05

### Added

- **The VS Code extension runs in VS Code for the Web** (vscode.dev,
  github.dev) (#52). The server runs as the WebAssembly engine in a web
  worker, and the extension sends it the workspace's RDF and SPARQL files,
  at most 2,000 files and 50 MB, so cross-file features, problems in files
  that are not open, `prefixes.ttl`, `turtle-lsp.json`, SHACL and the
  workspace graph work as on the desktop. ▶ Run query is not shown and
  `owl:imports` are not fetched. The release publishes a web `.vsix`
  (3.4 MB) beside the platform ones.

## 0.14.0 — 2026-11-04

### Added

- **`turtle/query`**, a custom request for other extensions and tools,
  listed under the server's `experimental` capabilities: a SPARQL query as
  text in, SPARQL 1.1 Query Results JSON out (`{"kind": "select" | "ask" |
  "construct", …, "omitted", "elapsedMs"}`), over the workspace as the
  editor has it or over the `files` given, with the prefixes a query file
  in the workspace root gets (`prefixes.ttl`, the `prefixes` setting).
  Nothing is shown and no file is written. The dataset is
  the one of ▶ Run query. `timeoutSeconds` and `maxRows` can only lower
  `query.timeoutSeconds` and `query.maxRows`; `$/cancelRequest` stops a
  run, and so do `shutdown`, `exit` and a closed connection; at most four
  run at a time.

## 0.13.1 — 2026-11-03

### Fixed

- **Reference lenses count the uses in SPARQL files.** "N references"
  above a subject now lists what Find References lists without its
  declarations, so a term's uses in `.rq`, `.sparql` and `.ru` files count,
  open or not (#46).

### Security

- **The VS Code extension bundles minimatch 11.0.4**, past the moderate
  denial-of-service advisory GHSA-g3hv-75wg-m249 in minimatch before 11.0.1
  (pulled in by `vscode-languageclient`).

## 0.13.0 — 2026-10-30

### Added

- **Graph view: All and None in the Files filter.** None clears the graph
  and says "No files selected"; tick one file to see only it. Long file
  names are cut in the middle, so the file name stays visible, with the
  full path on hover. In VS Code and the browser editor.

### Changed

- **The browser editor's graph is an editor tab.** The Graph button opens
  it in the editor area, with one side bar. Split moves it beside a file,
  Go to definition opens the file in the other group, and the tab comes
  back after a reload. Editor tabs can also be closed (Delete) and switched
  (arrow keys) from the keyboard.

## 0.12.0 — 2026-10-30

### Added

- **Workspace graph, in VS Code and the browser editor.** Every file of the
  workspace drawn as one graph: classes, properties, individuals, shapes
  and concepts as nodes, triples as edges, coloured by file, kind or
  namespace. Filters for files, kinds, namespaces, predicates, literals
  and `rdf:type` edges; search; a focus view of a node's neighbours on
  rings; and a class tree. Click a node to see its triples, and go to its
  definition. A workspace of more than 2,000 nodes opens on its
  best-connected class. In VS Code: "Turtle: Show Workspace Graph" in the
  Command Palette, the graph button in the title bar of an RDF or SPARQL
  file, or the Explorer's context menu. In the browser editor: the Graph
  button in the activity bar.
- **`turtle/graph`**, a custom request listed under the server's
  `experimental` capabilities, answers the graph with a Barnes-Hut layout.
  The server computes it only when asked, on a thread of its own; clients
  that never send it see no change.

### Changed

- **The browser editor shows the files sooner.** The editor appears as
  soon as its own code has loaded, with basic colours, and the language
  server's features attach when it is ready. On a 50 Mbit/s connection the
  text now shows after about 0.4 s instead of 1.2 s. A file opened for the
  first time gets the server's colours about 0.03 s after it appears
  instead of 0.45 s.

## 0.11.0 — 2026-10-29

### Added

- **Label checks, on by default.** `duplicate-label` warns on each of two
  terms of one kind (two classes, two properties or two SKOS concepts) in
  the workspace that share an
  `rdfs:label` or `skos:prefLabel` in one language, ignoring case, and
  names the other term. `label-whitespace` warns on a label with whitespace
  at either end, with a quick fix that trims it (`check --fix` applies it
  only with `--unsafe-fixes`). `multiple-labels` warns on a term with two
  `rdfs:label` or two `skos:prefLabel` values in one language. All are
  warnings, which fail `check` only with `--max-warnings`.
- **House-style checks, off until listed in `lint.enable`:**
  `missing-label`, `missing-definition`, `multiple-definitions`,
  `duplicate-definition`, `lowercase-definition`, and for the
  `owl:Ontology` header `missing-ontology-title`,
  `missing-ontology-description` and `missing-ontology-license`.
- **`lint.ignore` and `lint.enable`** in `turtle-lsp.json` and the editor
  settings (`turtle.lint.ignore`, `turtle.lint.enable`). `lint.ignore`
  hides any diagnostic code, like `--ignore`. Unlike other settings, the
  lists add up across the file, the editor and `--ignore`; a code in both
  stays off. `lint.undescribedTerms: false` still works.

### Changed

- **Typing in a large Turtle, TriG, N-Triples or N-Quads file is faster.**
  After an edit, the server parses again only the statements around it,
  keeps the rest of the parse, and checks again only what the edit can
  change: the edited statements, and the uses and labels of the terms whose
  description changed. The results are the same as after reopening the
  file. The setting `turtle.parse.incremental` (`parse.incremental` in
  `turtle-lsp.json`, on by default) turns this off; if a file you edit
  shows other problems than after reopening it, turn it off and report the
  file. SPARQL and JSON-LD files, `check` and the browser editor parse the
  whole file as before.
- **`turtle-lsp check` and `format` do only the work they report.**
  `check` no longer runs the formatter, and `format` no longer computes
  diagnostics or loads imports; positions are converted with the line
  table the analysis already has. `check` takes about a third less time on
  a 2.5 MB file and 44% less on a workspace of 202 files; `format --check`
  13 to 32% less. The output is unchanged.
- **`deprecated-term` covers your own terms, as a warning.** A use of a
  term that a workspace file marks `owl:deprecated true`, in Turtle, SPARQL
  or JSON-LD, is a warning, struck through, and hover says the term is
  deprecated; the term's own description is not flagged. Deprecated terms
  of bundled vocabularies and imports stay hints.
- **A SPARQL query that joins more than 70 patterns or path steps at once
  is refused (was 200).** Star-shaped joins, where every pattern shares a
  variable, and SPARQL 1.2 reifiers of one triple took 4 to 7 seconds to
  plan just under the old limit, with no way to stop them. At 70 the
  slowest shape plans in about 0.1 s (#33).

### Fixed

- **A SPARQL prefixed name whose local name starts with `:` is one name.**
  With `PREFIX : <http://www.example.org>`, the checker read `::p` as the
  two terms `:` and `:p` when `http://www.example.org:p` is not an IRI, so
  `{ ::p ?o . }` passed. It is now a syntax error, as it is after renaming
  the prefix (#34).
- **Positions on long lines of accented or non-Latin text convert in
  constant time.** Each conversion between a byte offset and an editor
  position walked every multi-byte character on its line, so a long line of
  `é`, CJK or emoji (minified JSON-LD, say) slowed every diagnostic, hover
  and edit on it. A conversion now scans at most about 64 bytes (#32).

## 0.10.0 — 2026-10-25

### Added

- **A read-only tab in the browser editor can take over editing.** A second
  tab on the same workspace now opens with a dialog, like the first-visit
  one, that says another tab is editing and offers Read only or Edit here.
  Edit here makes the other tab write what it has not saved yet, become
  read-only and say so in the same dialog, from which it can take editing
  back. The dialog also shows when a read-only tab refuses a change, and
  from the status bar.

### Fixed

- **The browser editor drew no squiggles in a read-only tab.** A second
  tab on the same workspace listed its errors in Problems but showed
  nothing in the text. Typing in such a tab now says why it is refused, in
  the dialog the tab shows when it opens, instead of Monaco's "Cannot edit
  in read-only editor".
- **A JSON-LD context in the cache could be trusted for a moment without
  being the fetched one.** Saving a fetched context wrote the `.url` file
  that vouches for it before the document, so a check in between read the
  old document as the new one. The document is now written first. Found by
  a test on CI.
- **A SPARQL syntax error after a dot in a prefixed name could crash the
  server** when a multi-byte character followed the dot (`ex:a.😀`): the
  error's position was mapped one byte too far. Found by the nightly chaos
  run.
- **"Shorten all IRIs in file" joined two IRIs written back to back**
  (`<ns#><…#p>` became the one name `ex:sh:p`), which changed the graph.
  Found by the nightly chaos run.
- **A new `@prefix` could land mid-statement or inside a string.** Quick
  fixes, Extract prefix and completion's auto-import put it after the first
  `\n` following the last declaration, found by text search. It now goes in
  at a statement boundary found from the tokens, and files with `\r` line
  endings get it at a real line break. When data shares the last
  declaration's line, the new line now goes right after the declaration,
  not below the data. SPARQL "Add prefix" goes below a leading comment block.
- **Edits no longer fuse or split tokens.** Shorten, Expand, Extract,
  rename, "Change to" and "Remove unused prefix" could turn `ex:a.b.<iri>`,
  `1.<iri>`, `?p?<iri>` or `@prefix:<…>` into different tokens and change
  the data; `check --fix`'s prefix removal could join two statements. Every
  such edit is now checked against the tokens it should leave, and in
  broken SPARQL where no spacing can keep them, the fix is not offered.
  Edits now replace only the characters that change, so their ranges in
  `--format json` and SARIF are smaller.
- **JSON-LD renames write only inside strings**, so an IRI with `//` no
  longer becomes a comment, and adding a prefix to `@context` no longer
  lands inside an unclosed string or after a `//` comment. A bare word
  such as `false` before a key is no longer read as a term.
- **Format Document reaches its final form in one pass.** A `;` that
  nothing follows, with a comment on it (`<o> ; # c` then `.`), is now
  dropped at once. `format --check` fails on files written the old way
  until they are formatted once.
- **Deeply nested SPARQL no longer hangs the server or `check`.**
  `REGEX`, `SUBSTR`, `REPLACE`, the aggregates and `!` nested about twenty
  deep took seconds, two hundred deep never returned, including inside a
  shape's `sh:select`. The vendored SPARQL parser now parses them in linear
  time, and a work bound turns any future blow-up into a "too complex"
  error. `COUNT(DISTINCT:a)` with only `:` declared now reads `DISTINCT:a`
  as a prefixed name.
- **The "did you mean" hint was quadratic in name length.** Two long local
  names sharing a long run took a second per check; it is now linear.
- **`check --fix` re-lexed the whole file for every fix**: 8,000 unused
  prefixes took 30 s, now 1 s.
- **A SHACL shape with a very wide SPARQL query hung `check` and the
  server.** A query joining hundreds of patterns (a run of `~` reifiers)
  spent minutes in query planning; SHACL now refuses it as too complex, as
  `turtle-lsp query` already did.
- **"Remove unused prefix" deleted a prefix used in a statement with a
  syntax error**, which `check --fix` applied without asking. Uses inside
  such statements now count.
- **Renaming a prefix rewrote uses written above its declaration**, which
  that declaration does not cover, so they changed meaning.
- **Extract prefix is no longer offered for an IRI that is not valid as
  written** (a space in it); the new `@prefix` line commented out the rest
  of its line.
- **Positions in files with `\r` line endings were wrong.** A lone `\r` now
  ends a line, as LSP says, so quick fixes and errors land on the right line.

### Internal

- **The chaos tests check every edit, not only that nothing crashes.**
  Quick fixes, renames, SPARQL actions, completion imports and `check --fix`
  are checked against the tokens and the graph they should leave. A
  watchdog names and saves any slow input, `CHAOS_ONLY` replays one, the
  JSON-LD run covers non-ASCII files, and no test is ignored. spargebra
  0.4.7 is vendored with two patches (`vendor/spargebra/PATCH.md`) and
  pinned exactly; a golden record checks the parsed form of every W3C query.

## 0.9.0 — 2026-10-23

### Fixed

- **Browser editor: the Vim status bar follows the focused editor of a
  split.** Giving the focus back to the first editor after `Ctrl+\` could
  leave the status showing the other editor's mode.

### Internal

- **CI runs in about a third of the time and tests more.** The test jobs
  build without fat LTO (the shipped profile stays for the nightly run, the
  Performance job and releases); the wall-clock unit tests run one at a time;
  the chaos loops run as four shards; one "CI passed" check gates the merge.
  New in CI: every `web/test` file (14 never ran), the extension's
  `find-server` and `configuration` tests, the memory budget on every pull
  request, the SHACL corpus files `src/knowledge.rs` reads, Neovim 0.11 and
  the Windows plugin install, the minimum Rust version, formatting of
  `web/engine`, a nightly chaos run with a fresh seed, and the release build
  on pull requests that change how it is packaged. The VS Code checks wait for
  the server's code action instead of asking once. Pages deploys only the tip
  of `main`; the Alpine build is smoke-tested on Alpine.

## 0.8.0 — 2026-10-23

### Security

- **`turtle-lsp.json` cannot turn on the network or lift a limit.** Any
  repository can ship this file, so it can no longer set `imports.network`,
  or raise `query.timeoutSeconds`, `query.maxRows`, `query.maxBufferedRows`
  or `shacl.maxTriples` past their defaults (`0`, no limit, counts as past).
  The server and the command line print one warning that names the keys
  they ignored. Editor settings and `--network` still can. The file is read
  only up to 1 MB.
- **Fetches stay on the public web, within limits.** Imports, JSON-LD
  contexts and the "Fetch … and cache it" quick fix follow at most 10
  redirects, each one checked. A redirect from `https` to `http` is refused. Loopback, private, link-local, cloud
  metadata and other internal addresses are refused, also when a host name
  resolves to one; set `TURTLE_LSP_ALLOW_PRIVATE_HOSTS=1` to allow them. One
  pass over the imports makes at most 100 requests and reads at most 100 MB.
  What it cannot fetch is reported as unresolved, with the reason.
- **Cache files are named by the SHA-256 of their URL** and record the URL
  (in their first line, or in a `.url` file beside a cached JSON-LD
  document), which is checked when the file is read, so a planted file is not
  taken for another URL. Files cached by older versions are not read; they are
  fetched again when needed.
- **`file:` imports, catalog entries and JSON-LD contexts** are read only
  inside the workspace folders. The check happens before any file is
  touched, and a missing file and a file outside get the same error. A
  `file:` URL that names a host other than `localhost` is refused, and so is
  a Windows network share unless the workspace is on one.
- **VS Code**: in an untrusted workspace `turtle.query.*`,
  `turtle.shacl.maxTriples` and `turtle.diagnostics.workspace` take your user
  settings only, as `turtle.server.path` and `turtle.imports.network`
  already did. `turtle.server.path` must be an absolute path to a file that
  exists, and relative `PATH` entries are never searched for the server.
- **Neovim**: `build.lua` downloads over `https` only (redirects included)
  and, when the `gh` command is installed, checks the archive with
  `gh attestation verify`; a failed check stops the install. The old server
  stays in place until the new one is complete.
- **Browser editor and toolbox**: both pages set a Content Security Policy.
- **Releases** are published only after CI passed on the tagged commit and
  the server in each `.vsix` ran on its own platform.

### Changed behaviour

- **A running query shows that it runs, and can be stopped.** ▶ Run query
  shows the cancellable progress "Running <file>" with the seconds so far,
  in editors that show progress. Where code lenses can be refreshed, the
  lens reads "■ Cancel query" until the run ends; it runs the new
  `turtle.cancelQuery` command. Both use only the protocol
  (`window/workDoneProgress`, `workspace/codeLens/refresh`).
- **`check` exits 2 when it did not cover everything**: a file that cannot be
  read or is not UTF-8 (reported as an `io` or `encoding` error, and the run
  goes on), a folder scan that stopped at 20,000 files
  (`TURTLE_LSP_MAX_FILES=N` changes the cap), a file over 50 MB that was
  skipped, a context file that could not be read, or a `--fix` that could
  not be written. Before, a scan stopped silently, and one unreadable file
  ended the run with no report.
- **`format` and `check --fix` replace a file through a temporary file** in
  its folder, with the file's permissions. A symbolic link stays and its
  target is replaced. A file that changed after it was read is left alone,
  and so is a read-only file.
- **The command line rejects what it used to accept quietly**: an unknown
  code in `--select` or `--ignore`, an unknown command (it started the
  language server and waited on stdin), `-` as a path, and `--statistics`
  with `--format` all exit 2. `turtle-lsp --version` prints to stdout, and
  `turtle-lsp help check` (or `format`, `query`) prints that command's
  options.
- SARIF reports percent-encode file paths; a file outside the root gets an
  absolute `file:` URI.
- **Queries**: a query stopped by its time limit or by a newer run is an
  error, never an answer (an ASK could answer `true` when the answer was
  `false`). A query that joins more than 200 patterns or path steps at once
  is refused before it runs. Table and Markdown cells show at most 1,000
  characters.
- **SPARQL**: an expression of more than 2,000 operators, a property path of
  more than 2,000 steps, or more than 3,000 unary operators in a row is one
  "too large to check" syntax error, in `.rq` files and in the queries of
  SHACL shapes, instead of a crash. `TRUE` and `False` are booleans.
- **Turtle, TriG, N-Triples and N-Quads are read against the document's URI
  as the base**, as JSON-LD already was: `<#me>` in two files names two
  resources, a relative `@base` is allowed, and query results show absolute
  IRIs. A prefixed name whose prefix is not declared is reported and no
  longer becomes a triple in queries or SHACL.
- `"text"@en--rtl` is a directional literal in queries: `LANG()` is `en` and
  `LANGDIR()` is `rtl`, and `=` compares the text, the language and the
  direction (the vendored query engine no longer panics on it).
- **SHACL reports what it could not check**, instead of passing it: a query
  that failed and a check cut short (too deep, or over the step budget) are
  warnings (`shacl-failure`); a shape whose `sh:path` cannot be read is an
  error (`shacl-invalid-path`), so `check` exits 1. Past the result budget,
  validation stops with one note. SPARQL targets may use `MINUS`, `VALUES`
  and `SERVICE`, and a shape with only a `sh:target` is validated.
- **`shacl.maxTriples` bounds the whole run**: the shared triples plus every
  TriG, N-Triples, N-Quads and named-graph JSON-LD dataset validated with
  them. Before, it applied to each dataset on its own.
- Annotation blocks `{| |}` count toward the 256-level nesting limit.
- **JSON-LD**: a lone surrogate escape (`"\ud800"`) is a warning
  (`json-lone-surrogate`), not an error; a key written twice is a warning
  (`json-duplicate-key`); formatting keeps a leading byte order mark. The
  undeclared-prefix lint and its fix leave `@json` literals alone, and a term
  rename follows the scoping of its `@context`.
- **Settings**: a time limit that is negative or too large to hold is
  ignored with a warning instead of a crash. In `turtle-lsp.json` it is an
  error for `check`, which exits 2.
- **VS Code sends only the settings you set**, so `turtle-lsp.json` applies
  in VS Code too, and a key you remove from the editor's settings falls back
  to the file. Once the editor sends its `turtle` settings section, that
  section replaces the start-up settings.
- **Neovim**: the project root is the nearest `turtle-lsp.json`, else the
  repository (`.git`), else the nearest `prefixes.ttl`, so a `prefixes.ttl`
  in a subfolder no longer splits a project into two servers. `.turtle`
  files are Turtle.
- **Vocabularies**: GeoSPARQL functions (`geof:sfWithin`) are no longer
  unknown terms; `https://schema.org/` is schema.org; names with a colon in
  the local part (`og:audio:album`) are found.
- **Rename and fixes write valid Turtle**: a new name that is not a valid
  IRI or prefix is refused; an IRI is shortened only to a valid prefixed
  name; an added `@prefix` goes above the first use it serves; inserted
  lines use the file's line ending; "Add all missing prefixes" does nothing
  in N-Triples and N-Quads.
- **Browser editor**: the workspace is kept per file in IndexedDB (database
  version 2; an older build of the editor cannot open it). Only one tab
  edits it; a second tab shows it read-only. Fix All and Format All leave a
  file that changed while they ran as it is. The Run button and Fix All use
  your settings. Opening a folder reads at most 1,000 files of up to 10 MB
  each.
- `npm run corpus` fails when a download fails; with `CORPUS_STRICT=1` a
  changed checksum fails it too.
- **The editor shows at most 1,000 syntax errors per document.** In a
  Turtle, TriG, N-Triples or N-Quads document with more, it shows the first
  1,000 in the text and one more error at the end of the last one: "More
  than 1000 syntax errors; the rest are not shown". Workspace diagnostics
  and the browser toolbox's check show the same. `turtle-lsp check` still
  reports every error, and `format` still counts them all. Before, the
  editor showed every error. JSON-LD keeps its cap of 100 JSON errors.
- **File kinds come from one table**, which changes three corner cases. A
  file named only `.owl`, `.rdf` or `.json` is now an import source or a
  watched file, as a file named only `.ttl` or `.rq` already was. On Linux
  and macOS, a file whose name contains `\` is judged by the part after the
  last `\`, so `x\catalog-v001.xml` is a catalog. A path that ends in a
  separator (`/w/a.owl/`) is no longer an import source.

### Fixed

- **"Organise prefixes" no longer empties a file whose lines end in a bare
  carriage return.** It read such a file as one line, so with every prefix
  unused it removed everything after the declarations too. A bare `\r` now
  ends a line there, as in the Turtle and SPARQL grammars.
- **A JSON-LD string cut off at the end of the file no longer crashes inlay
  hints.** Its span lost its last character, one byte shorter than the name
  it holds; a key written without quotes lost its first and last.
- A backslash before a line break in a short string, and a comment ended by
  a lone carriage return, no longer swallow the next statement.
- A JSON-LD document could get triples from a context it never used, when
  another document of the workspace applied the same remote context after an
  inline one.
- A panic while analysing an edited or indexed file, or in a background
  thread, is reported instead of ending the server. The server runs on a
  64 MiB stack.
- Deleting or renaming a folder removes its files from the index; changes
  made before the first index finished are kept; `.rq`, `.sparql`, `.ru` and
  `.json` context files are watched; a client that sends `shutdown` and
  never `exit` no longer keeps the server running (it ends after 30 s).
- VS Code: "Turtle: Restart Language Server" works after a failed start.
- "Fetch again" on an import that a catalog maps to a URL fetches it again.
- A SHACL validation thread or a workspace-diagnostics thread that cannot
  start is reported with a warning instead of ending the server. SHACL tries
  again on the next validation; workspace diagnostics stay off until the
  settings change.
- **SHACL validation of a deep `sh:node` chain read twice no longer
  hangs.** A chain of 3,000 shapes whose triples the validation reads twice
  (for example, a TriG dataset that repeats the shared shapes) ran past 60
  seconds, and a newer validation could not cancel it. Each shape check now
  counts as one step of the validation's step budget (40 million), so the
  run stops with a `shacl-failure` warning, and cancelling it stops it.

### Performance

- The "did you mean" search for undescribed terms is bounded: with 1,000
  near-miss IRIs against a 7,000-term namespace a keystroke takes about 2 ms
  (it took over 800 ms). At most 100 terms per document get a suggestion.
- SHACL builds the shared graph once and reads each dataset on top of it;
  path closures are computed once per run.
- Nested remote JSON-LD contexts have a work budget, and `@json` literals
  are canonicalized in linear time.
- `check` computes quick fixes only for the output formats that show them.
- Changed files from the file watcher are indexed in parallel; the queries of
  SHACL shapes are parsed once per version; typed completion over a large
  workspace stops at its result cap.
- The release binary is built with whole-program optimisation and stripped
  of symbols (12.2 MB instead of 18 MB), so a panic's backtrace shows no
  function names.
- **Less memory, and faster large answers.** The server writes each answer as JSON text, without a
  `serde_json::Value` tree in between: after 20 `documentSymbol` requests
  on a 100,000-triple file it holds 113 MB instead of 366 MB, and each
  request takes 38.7 ms instead of 49.5 ms. On a 30,000-line file,
  `documentSymbol` takes 6.1 ms instead of 8.3 ms, and full semantic tokens
  3.6 ms instead of 5.3 ms. Tokens are smaller, and `check` and `format` no
  longer keep a file's tokens after parsing it: `format --check` on a
  2.5 MB file peaks at 88 MB instead of about 154 MB (35 bytes per input
  byte instead of 61). At the end of the benchmark's editing run the server
  holds 157 MB instead of 210 MB.

### Internal

- The code is reorganised with no change to the protocol: one interface for
  editor requests (`ide::Session`), workspace changes returned as `Effects`,
  one layout engine for the Turtle and SPARQL formatters, one SHACL shape
  model, one file-kind table, and a public Rust interface cut to what the
  browser engine, the examples and the tests use.
- CI runs on Linux, macOS and Windows with the JSON-LD corpus, VS Code 1.91.0
  next to the stable one, the browser engine and the benchmark. The bench's
  memory budget checks mimalloc's peak commit (at most 64 bytes per input
  byte), the same figure on every system; 0.7.1 commits 88.

## 0.7.1 — 2026-10-22

### Features

- **SPARQL in SHACL shapes.** The query in a `sh:select`, `sh:ask`,
  `sh:construct` or `sh:update` string of a Turtle or TriG file gets the
  SPARQL highlighting, completion (keywords, the query's variables, the
  prefixes its `sh:prefixes` declare, terms) and hover of a `.rq` file, at
  their place in the string, escapes included. VS Code and the browser
  editor show suggestions as you type in Turtle and TriG strings
  (`editor.quickSuggestions` `"strings": "on"` for `[turtle]` and
  `[trig]`).

## 0.7.0 — 2026-10-22

### Features

- **Run SPARQL queries over the workspace.** A "▶ Run query" code lens above
  each query runs it over the workspace's files as the editor has them
  (unsaved edits included) and opens the results as Markdown, beside the
  query in VS Code, in any LSP editor through `window/showDocument`. It runs
  on its own thread with `query.timeoutSeconds` (default 30),
  `query.maxRows` (default 1000) and `query.maxBufferedRows` (default
  10 000 000, about 1 GB: a query that keeps more rows in memory to sort,
  group, deduplicate or join them is stopped). Query files of the same name
  get results files of their own (`people.md`, `people-2.md`).
  `turtle-lsp query` (`--max-buffered-rows`) does the same from the
  command line, with table, JSON, CSV, TSV or Turtle output. The browser editor has a ▶ Run button (Ctrl/Cmd+Enter) with a results pane. The default
  graph is the union of every file's triples; named graphs, updates and
  endpoints are out of scope.
- **Reference lenses**: "N references" above each subject a file describes
  (Turtle, TriG, N-Triples, N-Quads, JSON-LD); clicking lists them (VS Code's
  references view, Neovim's quickfix list, the browser editor's references
  view). Counted only when shown. Setting
  `codeLens.references` (default on).
- **Workspace diagnostics** (`diagnostics.workspace`, default off): problems
  in files that are not open, computed in the background with the same
  checks as `turtle-lsp check`, and kept up to date as files change. An edit
  pauses the work, so typing is not slowed.
- **`imports.unresolved`**: `"ignore"` keeps SHACL results at full severity
  while imports are unresolved, instead of softening them to warnings with a
  note (`"soften"`, the default). For projects that validate without their
  imports, as pySHACL does.

### Fixes

- VS Code passed `shacl.onType` to the server only after a settings change,
  not at start.
- A SHACL-SPARQL query stops after 10 s, with a warning on its `sh:select` or
  `sh:ask` (`shacl-sparql-timeout`) that its constraint's results are
  missing. Before, one slow constraint (two patterns with nothing in common)
  could keep validation busy for minutes, and edits could not stop it.

### Internals

- The graph and the SPARQL dataset adapter moved from SHACL to a shared
  `rdf` module; server commands are parsed in their own module.
- spareval is patched (`vendor/spareval`) so the query time limit and
  cancellation also stop joins that combine rows in memory. Unpatched, a
  cross product or two unconnected property paths ran on past the limit.

## 0.6.2 — 2026-10-21

### Features

- **Ill-typed literals** get a warning (`invalid-literal`) on the literal,
  naming its datatype: `"twelve"^^xsd:integer` gives "'twelve' is not a
  valid xsd:integer". Checked are the lexical forms of the numeric types
  (with the ranges of `xsd:byte`, `xsd:unsignedInt` and the other bounded
  integers), `xsd:boolean`, the date and time types (days per month and
  leap years included), the durations, `xsd:hexBinary`, `xsd:base64Binary`,
  `xsd:language` and `rdf:JSON`, in Turtle, TriG, N-Triples, N-Quads and
  JSON-LD, in the editor and in `turtle-lsp check`. SPARQL queries are not
  checked. SHACL `sh:datatype` checks the same lexical forms, so it now also
  rejects ill-formed `g*` dates, durations, binaries, `xsd:language` and
  `rdf:JSON` values.

### Fixes

- Fetching `owl:imports` and JSON-LD contexts over HTTPS uses `rustls-webpki`
  0.103.16 and `webpki-roots` 1.0.10, which no longer trust the distrusted
  emSign intermediates (RUSTSEC-2026-0381, RUSTSEC-2026-0382).

## 0.6.1 — 2026-10-21

### Fixes

- The VS Code Marketplace page described JSON-LD as it was before 0.6.0
  ("completion, rename and formatting ... not there yet"); it now lists what
  0.6.0 does, and the extension's name and description include JSON-LD.
- The browser toolbox names pasted JSON-LD `pasted.jsonld` instead of
  `pasted.trig`, and its page descriptions include JSON-LD.

### Tests and CI

- CI is green on Windows again. Two SHACL tests removed a folder their
  server was still running in, which Windows refuses; the failure skipped
  stopping the server, and the server held the test run open. A server a
  test forgets to stop now fails its file instead of hanging the run.
- The JSON-LD timing tests compare against Turtle on the same machine
  instead of fixed times, so slower CI runners pass.
- CI runs the build, the Rust tests and the Node tests as separate steps
  with their own time limits (the Node tests 5 minutes).

## 0.6.0 — 2026-10-20

### Features

- **`turtle-lsp check`**: reports from the command line what the editor
  shows (syntax errors, prefixes, vocabulary lints, SHACL validation) at
  file:line:col, for coding agents, CI and pre-commit. Exit codes 0 (clean),
  1 (problems) and 2 (the tool failed). Output formats `concise`, `json`,
  `github` (workflow annotations) and `sarif` (code scanning). `--fix` applies
  the safe quick fixes.
- **`turtle-lsp format`**: formats files in place; `--check` and `--diff`
  change nothing and exit 1 if a file would change.
- **`turtle-lsp.json`**: optional settings file at the workspace root, with
  the keys of the editor settings. The command line and the server both read
  it; the editor's settings override it.
- `.pre-commit-hooks.yaml` with the hooks `turtle-lsp-check` and
  `turtle-lsp-format`.
- **JSON-LD** (`.jsonld`, language id `jsonld`; JSON-LD 1.1), with an
  engine that keeps the source position of every triple:
  - diagnostics: JSON syntax errors with recovery (`json-syntax`), context
    errors (`jsonld-context`), keys the context does not define
    (`jsonld-undefined-term`), invalid IRIs and language tags
    (`invalid-iri`, `invalid-language-tag`), and the vocabulary lints on
    IRIs reached through the context;
  - JSON-LD files join the workspace: their terms count in Turtle and SPARQL
    files and the other way round, SHACL shapes in either format validate
    their data with each result on the key, value or `@id`, and named graphs
    follow the TriG rules;
  - hover on keys and `@type` values, go to definition on `@vocab` keys, and
    an outline of node objects;
  - `turtle-lsp check` and the browser editor cover them;
  - remote contexts come from workspace files, the import cache or the
    bundled schema.org, ActivityStreams, Verifiable Credentials and DID
    contexts; the network is used only with `imports.network` or
    `--network`.
  - W3C JSON-LD 1.1 suites: toRdf 443 pass, expand 365, remote-doc 6; 2
    known failures in the runner's oracle; the rest (JSON-LD 1.0, options
    the engine does not have, document loading) out of scope. On 364 public
    documents, 339 graphs match oxjsonld's; the other 25 are known oxjsonld
    differences from the spec.
  - Not yet: compaction, flattening, framing and `.json` files.
- **Editing inside JSON-LD files**:
  - completion in keys and `@type` values from the context in force at the
    cursor, workspace properties under `@vocab` and `prefix:local` names;
    completing a known prefix the context lacks adds it to the `@context`
    (idea credited to [SWLS](https://github.com/SemanticWebLanguageServer/swls));
  - go to definition on a term reaches its `@context` entry, also in a
    context file of the workspace; references and highlights on terms;
  - rename of terms and keyword aliases (the `@context` entry and every use),
    and of IRIs from any file, each JSON-LD use rewritten in its own form;
    unsafe renames are refused with the reason;
  - formatting in the editor, `turtle-lsp format` and the browser, keeping
    the same JSON value;
  - semantic tokens for keywords, properties and classes;
  - the outline nests a named graph's nodes under the graph.
- **`jsonld-undefined-prefix`**: a warning when `rdfs:label` and the like
  name a prefix the `@context` doesn't define, which JSON-LD reads as an IRI
  with the scheme `rdfs:`; the quick fix (also `check --fix`) adds the prefix
  to the `@context`.

### Performance

- **SHACL-SPARQL constraints** run once for all focus nodes of a shape
  instead of once per node. Validating 30 MB of generated TriG with 71
  SPARQL constraints per file went from 26 s to 0.6 s in the editor and the
  command line, with identical results.
- **JSON-LD** on a 30,000-line file: open to first diagnostics 7.5 ms
  (Turtle of the same length 5.9 ms), a keystroke 7.3 ms (Turtle 5.0 ms),
  hover 0.1 ms, completion 0.4 ms, formatting the whole file 2.1 ms.
  `tests/jsonld_budget.rs` holds release builds to opening within 3x Turtle
  and a keystroke under 10 ms.

### Fixes

- "Did you mean" now counts swapping two neighbouring letters as one edit, so
  `foaf:nmae` and `rdfs:lable` get a suggestion.

## 0.5.2 — 2026-10-20

### Features

- **Neovim with lazy.nvim in one step**: this repository is a Neovim plugin.
  `{ "abhishekkundu25/turtle-lsp", version = "*", config = function()
  vim.lsp.enable("turtle_lsp") end }` installs the server (downloaded for
  your machine from the release and checked against its checksums, or built
  with cargo where there is no download), its config for Turtle, TriG,
  N-Triples, N-Quads and SPARQL, the `.ttl` and `.nq` file types, and the
  modeline fix. No Rust needed.
- Each release has the server on its own for other editors:
  `turtle-lsp-<platform>.tar.gz` (`.zip` on Windows) for macOS, Linux and
  Windows, with checksums and build attestations.

## 0.5.1 — 2026-10-20

### Features

- Hover's "Described in core.ttl:18" is a link that opens the file at that
  line.
- **Try it in the browser**: the [RDF Editor](https://abhishekkundu25.github.io/turtle-lsp/) runs this server,
  compiled to WebAssembly, in a browser tab: a VS Code-like editor with the
  explorer, Problems, SHACL as you type, rename across files, quick fixes,
  Vim mode and a dark or light theme. Nothing is uploaded. A toolbox page
  formats, validates and checks files without the editor. The server's
  behaviour is unchanged.

## 0.5.0 — 2026-10-19

### Features

- **N-Quads** (`.nq`, language id `nquads`): syntax errors with recovery per
  line, highlighting, hover, label hints, navigation, an outline grouped by
  graph, and formatting (one quad per line). Its facts join the workspace like
  a TriG file's. W3C N-Quads suites (RDF 1.1 and 1.2): 155/155.
- **SPARQL** (`.rq`, `.sparql`, `.ru`, language id `sparql`; queries and
  updates, SPARQL 1.1 and 1.2), built on the same knowledge of the workspace
  and the vocabularies as Turtle:
  - diagnostics as you type: syntax errors at the token where the query stops
    making sense, undeclared, unused, duplicate and redefined prefixes,
    unknown or deprecated vocabulary terms, own terms nothing describes, and
    projected variables the `WHERE` clause never binds;
  - completion of keywords by context, variables, prefixes (adding the
    `PREFIX` line), terms ranked by position and by the ontology, and
    built-in functions;
  - hover, label hints, go to definition (terms, prefixes, variables),
    references and highlights (variables scoped by subquery), semantic
    highlighting, folding and an outline;
  - rename of variables, prefixes, and terms across Turtle, N-Quads and SPARQL
    files in both directions;
  - formatting that never changes what the query means (the output must parse
    to the same algebra), and refuses queries with errors;
  - quick fixes and refactorings: add a missing `PREFIX`, add all, remove an
    unused one, fix a misspelled term, organise prefixes, shorten or expand
    IRIs.
  W3C SPARQL 1.1 and 1.2 syntax suites: 425/426. Prefixes from `prefixes.ttl`
  and `turtle.prefixes` count as declared; a query never makes a term look
  described. The server never runs a query.
- The VS Code extension registers N-Quads and SPARQL with their own grammars,
  and is listed as **Turtle RDF & SPARQL Language Server (TTL, OWL, SHACL)**;
  the README shows the Neovim setup for `nquads` and `sparql` buffers.

### Fixes

- SHACL-SPARQL queries with a local name of two dots or more
  (`ec:1.1.1.353`) are no longer reported as syntax errors.
- A SHACL-SPARQL query nested deep enough to overflow the parser's recursion
  is reported instead of crashing validation.
- Two crashes in locating a SHACL-SPARQL syntax error next to a multi-byte
  character are fixed.

### Testing

- `npm run corpus` also checks N-Quads against oxttl (a Web Data Commons
  dump) and 1,317 real SPARQL queries (SIB sparql-examples) against
  spargebra and the formatter.

## 0.4.2 — 2026-10-19

### Fixes

- Renaming a shared prefix back to a name that some other file declares for
  itself is no longer refused when that file does not use the prefix being
  renamed (for example renaming `ex:` to `eg:` and then back to `ex:`).

### Extension

- The Marketplace page now lists SHACL validation, `owl:imports`,
  formatting, refactorings and TriG/N-Triples support.

## 0.4.1 — 2026-10-19

### Fixes

- **Renaming a shared prefix**: renaming a prefix that a `prefixes.ttl`
  declares, from that file or from a file that uses it, now renames it in
  every file that takes it from there (open or not), and not in files that
  declare it themselves. Before, only the current file changed, which left
  the other files with an undeclared prefix. A rename to a name the affected
  files already declare or use is refused, and a prefix from the
  `turtle.prefixes` setting is refused with a pointer to the setting.

## 0.4.0 — 2026-10-19

### Features

- **Fetch one import on request**: an unresolved web `owl:imports` has a
  quick fix, "Fetch <IRI> and cache it", that fetches that one import and
  caches it, with `turtle.imports.network` off (which stays the default).
  Asking again after a failed fetch retries at once.
- **Cached imports open as files**: go to definition on an imported term
  opens the cached copy, and hover names the URL it came from. The cached copy
  is read-only: it gets no diagnostics, and its terms are not counted twice.

## 0.3.0 — 2026-10-18

### Features

- **SHACL-SPARQL**: `sh:sparql` constraints (`sh:SPARQLConstraint` with
  `sh:select`) on node and property shapes, with pre-bound `$this`, `$PATH`,
  `$currentShape` and `$shapesGraph`, `sh:prefixes` / `sh:declare`, message
  templates (`{?value}`, `{$this}`) and `sh:deactivated`; SPARQL-based targets
  and SPARQL-based constraint components. W3C SHACL-SPARQL suite: 23/23.
- **SPARQL queries in shapes are checked as you type**: syntax errors and
  undeclared prefixes (errors, on the exact spot in the query), and the
  constructs SHACL-SPARQL forbids (MINUS, VALUES, SERVICE, LATERAL, rebinding
  a pre-bound variable) as warnings.
- **SHACL validation while typing**: the workspace is validated about a
  second after typing stops, on the unsaved text; saving still validates at
  once. Setting `turtle.shacl.onType` (default on) turns it off.
- **Progress** for indexing, `owl:imports` resolution and SHACL runs that
  last more than 200 ms, for clients that support work done progress. A SHACL
  run ends with a summary such as "2 errors, 1 warning in 2 files".
- The undeclared-prefix quick fix can also **add the `owl:imports`** of the
  workspace ontology that defines the namespace.

### Fixes

- Unknown-term warnings no longer appear on terms the workspace or a resolved
  import describes, and files with thousands of them stay fast (a 2.3 MB file
  went from 2.3 s per edit to about 60 ms).
- SHACL errors that unresolved `owl:imports` could change are shown as
  warnings that name the missing imports.
- The formatter's safety check keeps the document's base IRI, so documents
  with relative IRIs are not refused.

### Testing

- `npm run corpus` checks the parser against oxttl and the formatter's
  properties on public RDF files (68 cases, 2.17 million triples), and
  measures the server on each.

## 0.2.0 — 2026-10-18

### Features

- **Formatting** for Turtle, TriG and N-Triples: idempotent, keeps comments
  and statement order, never changes the graph, refuses files with syntax
  errors.
- **Semantic tokens** (classes, properties, individuals, datatypes, prefixes;
  declaration, deprecated, library and undescribed modifiers) and **label
  inlay hints** for opaque identifiers.
- **Refactorings**: organise prefixes, shorten or expand an IRI, extract a
  prefix for a namespace.
- **Ontology-aware completion**: properties required by SHACL shapes or
  fitting `rdfs:domain` first; instances fitting the range or `sh:class`
  first; `sh:in` values offered.
- **Type hierarchy** for classes and properties.
- **Lints**: undescribed terms in your own namespaces (with "did you mean"),
  and SHACL shape mistakes as you type.
- **SHACL validation on save** with an in-house SHACL Core engine (W3C SHACL
  Core suite: 98/98).
- **`owl:imports`** from the workspace, a `catalog-v001.xml`, a cache, or the
  network when `turtle.imports.network` is on (Turtle, N-Triples, RDF/XML).
- **TriG and N-Triples** documents.
- **Pull diagnostics** for clients that support refresh, request
  cancellation, and live settings (`workspace/didChangeConfiguration`).
- The add-prefix quick fix offers the project's own binding first.

### Fixes

- The server now exits when the editor goes away, after `shutdown`/`exit`,
  and with code 1 on a bare `exit`. Before, every session left a process
  behind, and once the index was built an idle server could use a full CPU
  core.
- W3C Turtle, TriG and N-Triples suites (982/982): stricter string and IRI
  escapes, long-string endings, triple-term contents, language tags (invalid
  tags are now errors).
- Diagnostics are published under the URI the editor opened the file with.
  Before, a path the editor spelled differently from the server (`%7E` for
  `~`, as in Windows short names like `RUNNER~1`) got no diagnostics.

### Security

- `rustls` 0.23.46 (RUSTSEC-2026-0346 to 0349), used only when network
  imports are on. RDF/XML imports cap entity expansion, so a small file can
  no longer exhaust memory.

### Performance

- Memory on the benchmark workspace went from 230 MB to about 140 MB
  (interned IRIs), and editing a 10 MB TriG file went from 1.2 GB to under
  600 MB (mimalloc; no second copy of open files). Keystroke → diagnostics
  median: 8.5 → 4.3 ms.

## 0.1.1 — 2026-10-13

### Security

- **`turtle.server.path` can no longer be set by a workspace.** The setting is
  now machine-scoped and disabled in untrusted workspaces, so a cloned repository
  can no longer make VS Code launch an arbitrary program through its
  `.vscode/settings.json`. Upgrading is recommended.

### Fixes

- Requests that arrive while the workspace is still being indexed now wait for
  the index. Before, go-to-definition, references and rename right after opening
  a project could miss other files.
- Fixed a crash when a client sends a position past the end of a line or file.
  It was found by the new fuzz (chaos) test.
- A failure inside one request or diagnostics run is reported as an error and no
  longer takes the server down.
- On Windows, the different spellings of the same file URI (`c%3A` vs `C:`) are
  treated as the same file.
- Large files (over 50 MB) are skipped during workspace indexing, and indexing is
  capped at 20,000 files.

### Extension

- The extension is now listed as **Turtle RDF Language Server (TTL, OWL, SHACL)**,
  with a fuller description and keywords, so it is easier to find in search.

### Release

- Each GitHub Release now includes `SHA256SUMS` and signed build provenance for
  every `.vsix`.

## 0.1.0 — 2026-10-13

First release of the Rust server, a from-scratch rewrite of the earlier
Node/TypeScript server.

- Turtle 1.2 parser that recovers from errors, checked against `oxttl`, with RDF
  1.2 triple terms, reifiers and annotations.
- Diagnostics: syntax errors, undeclared, duplicate and unused prefixes, unknown
  and deprecated terms in 84 well-known vocabularies (matched by namespace IRI),
  with quick fixes.
- Project prefixes from `prefixes.ttl`, so files without their own prefix block
  work.
- Completion (in context, auto-imports prefixes), hover, go-to-definition, type
  definition, implementation, references, highlights, rename, document and
  workspace symbols, folding.
- About 9 ms from keystroke to diagnostics on a 30,000-line file, compared with
  4.9 s for the old server.
- VS Code extension for macOS, Linux, Alpine and Windows; Neovim setup in the
  README.
