// Runs inside VS Code's extension host. Mirrors test/nvim/spec.lua: drives the
// real editor APIs against the real server. Prints "ok"/"not ok" per check.
const assert = require("node:assert/strict")
const fs = require("node:fs")
const path = require("node:path")
const vscode = require("vscode")

const fixtures = process.env.TURTLE_FIXTURES
const ws = path.join(fixtures, "workspace")
const project = path.join(fixtures, "project")
const datasets = path.join(fixtures, "datasets")
const query = path.join(fixtures, "query")
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

async function open(file) {
  const doc = await vscode.workspace.openTextDocument(vscode.Uri.file(file))
  await vscode.window.showTextDocument(doc)
  return doc
}

function posOf(doc, needle, offsetInNeedle = needle.length) {
  const i = doc.getText().indexOf(needle)
  assert.ok(i >= 0, `needle not found: ${needle}`)
  return doc.positionAt(i + offsetInNeedle)
}

// The server publishes diagnostics before it answers any request, so a
// round trip guarantees diagnostics for the current text have been sent.
async function settledDiagnostics(doc) {
  await vscode.commands.executeCommand("vscode.executeDocumentHighlights", doc.uri, new vscode.Position(0, 0))
  await sleep(100)
  return vscode.languages.getDiagnostics(doc.uri)
}

const problems = (diags) => diags.filter((d) => d.severity <= vscode.DiagnosticSeverity.Warning)
const fmt = (diags) => diags.map((d) => `${d.range.start.line}:${d.range.start.character} ${d.message}`).join("; ")

// VS Code cancels a code-action request when its set of providers changes
// mid-request (its built-in AI registers providers as it starts). The command
// then fails with "Canceled", or returns only the other providers' actions.
// Ask again every 100 ms for up to 5 s until `pick(actions)` finds the
// server's action. Returns that action and the last list of actions; throws
// the cancellation when the last request was cancelled too.
async function serverAction(doc, range, kind, resolve, pick) {
  let actions = []
  for (const end = Date.now() + 5000; ; ) {
    try {
      actions = (await vscode.commands.executeCommand("vscode.executeCodeActionProvider", doc.uri, range, kind, resolve)) ?? []
      const found = pick(actions)
      if (found) return { action: found, actions }
    } catch (err) {
      if (err?.name !== "Canceled" && err?.message !== "Canceled") throw err
      if (Date.now() >= end) throw err
    }
    if (Date.now() >= end) return { action: undefined, actions }
    await sleep(100)
  }
}

const checks = []
const check = (name, fn) => checks.push({ name, fn })

check("extension activates and the server starts", async () => {
  const doc = await open(path.join(ws, "people.ttl"))
  assert.equal(doc.languageId, "turtle")
  const ext = vscode.extensions.getExtension("abhishekkundu25.turtle-language-server")
  assert.ok(ext, "extension not found")
  const api = await ext.activate()
  for (let i = 0; i < 100 && !api.client()?.isRunning(); i++) await sleep(50)
  assert.ok(api.client()?.isRunning(), "language client is not running")
})

check("valid file shows no warnings", async () => {
  const doc = await open(path.join(ws, "people.ttl"))
  const d = problems(await settledDiagnostics(doc))
  assert.deepEqual(d, [], fmt(d))
})

check("syntax error is reported", async () => {
  const doc = await vscode.workspace.openTextDocument({ language: "turtle", content: '@prefix ex: <http://e/> .\nex:a ex:p "open .\n' })
  await vscode.window.showTextDocument(doc)
  let d = []
  for (let i = 0; i < 40 && d.length === 0; i++) {
    await sleep(50)
    d = vscode.languages.getDiagnostics(doc.uri).filter((x) => x.severity === vscode.DiagnosticSeverity.Error)
  }
  assert.ok(d.some((x) => /Unterminated string/.test(x.message)), fmt(d))
  await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor")
})

check("hover on foaf:Person shows documentation", async () => {
  const doc = await open(path.join(ws, "people.ttl"))
  const hovers = await vscode.commands.executeCommand("vscode.executeHoverProvider", doc.uri, posOf(doc, "a foaf:Pers"))
  const text = hovers.flatMap((h) => h.contents.map((c) => c.value ?? String(c))).join("\n")
  assert.match(text, /person/i)
})

check("completion after 'foaf:' offers foaf:Person", async () => {
  const doc = await vscode.workspace.openTextDocument({ language: "turtle", content: "@prefix foaf: <http://xmlns.com/foaf/0.1/> .\n@prefix ex: <http://e/> .\nex:a a foaf:\n" })
  await vscode.window.showTextDocument(doc)
  const list = await vscode.commands.executeCommand("vscode.executeCompletionItemProvider", doc.uri, new vscode.Position(2, 12))
  const labels = list.items.map((i) => (typeof i.label === "string" ? i.label : i.label.label))
  assert.ok(labels.includes("foaf:Person"), labels.slice(0, 15).join(", "))
  await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor")
})

check("go to definition crosses files", async () => {
  const doc = await open(path.join(ws, "org.ttl"))
  const locs = await vscode.commands.executeCommand("vscode.executeDefinitionProvider", doc.uri, posOf(doc, "ex:alic"))
  assert.equal(locs.length, 1, JSON.stringify(locs))
  const loc = locs[0]
  const uri = loc.uri ?? loc.targetUri
  const range = loc.range ?? loc.targetSelectionRange
  assert.equal(path.basename(uri.fsPath), "people.ttl")
  assert.equal(range.start.line, 4)
})

check("rename ex:bob applies cleanly", async () => {
  const doc = await open(path.join(ws, "people.ttl"))
  const edit = await vscode.commands.executeCommand("vscode.executeDocumentRenameProvider", doc.uri, posOf(doc, "ex:bo"), "ex:robert")
  assert.ok(await vscode.workspace.applyEdit(edit), "applyEdit failed")
  const text = doc.getText()
  assert.equal((text.match(/ex:robert/g) ?? []).length, 2, text)
  assert.ok(!text.includes("ex:bob"))
  await vscode.commands.executeCommand("workbench.action.files.revert")
})

check("headerless fragment gets prefixes from prefixes.ttl", async () => {
  const doc = await open(path.join(project, "data", "instances.ttl"))
  const d = problems(await settledDiagnostics(doc))
  assert.deepEqual(d, [], fmt(d))
})

check("quick fix adds a missing well-known prefix", async () => {
  const doc = await vscode.workspace.openTextDocument({ language: "turtle", content: "@prefix ex: <http://e/> .\nex:a a skos:Concept .\n" })
  await vscode.window.showTextDocument(doc)
  let diag
  for (let i = 0; i < 40 && !diag; i++) {
    await sleep(50)
    diag = vscode.languages.getDiagnostics(doc.uri).find((d) => /skos/.test(d.message))
  }
  assert.ok(diag, "no undeclared-prefix diagnostic")
  const { action: fix, actions } = await serverAction(doc, diag.range, undefined, undefined, (as) => as.find((a) => /Add @prefix skos:/.test(a.title)))
  assert.ok(fix, actions.map((a) => a.title).join(", "))
  assert.ok(await vscode.workspace.applyEdit(fix.edit))
  assert.match(doc.getText(), /@prefix skos: <http:\/\/www\.w3\.org\/2004\/02\/skos\/core#> \./)
  await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor")
})

check("a .jsonld file keeps the JSON language and gets the server's diagnostics", async () => {
  const dir = fs.mkdtempSync(path.join(require("node:os").tmpdir(), "turtle-jsonld-"))
  try {
    const file = path.join(dir, "broken.jsonld")
    fs.writeFileSync(file, '{\n  "@id": "http://e/a"\n  "http://e/p": 1\n}\n')
    const doc = await open(file)
    assert.equal(doc.languageId, "json")
    const syntax = (x) => (x.code?.value ?? x.code) === "json-syntax" && x.source === "turtle"
    let d = []
    for (let i = 0; i < 60 && !d.some(syntax); i++) {
      await sleep(50)
      d = vscode.languages.getDiagnostics(doc.uri)
    }
    assert.ok(d.some(syntax), fmt(d))
    await vscode.commands.executeCommand("workbench.action.closeActiveEditor")
  } finally {
    // Windows refuses while the closed file's handles are still released.
    fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10 })
  }
})

check("organise prefixes is offered as a source action", async () => {
  const content = "@prefix z: <http://z/> .\n@prefix a: <http://a/> .\n@prefix u: <http://u/> .\na:x z:p a:y .\n"
  const doc = await vscode.workspace.openTextDocument({ language: "turtle", content })
  await vscode.window.showTextDocument(doc)
  await settledDiagnostics(doc)
  const range = new vscode.Range(0, 0, 0, 0)
  const kind = vscode.CodeActionKind.SourceOrganizeImports.value
  const { action: organise, actions } = await serverAction(doc, range, kind, undefined, (as) => as.find((a) => a.title === "Organise prefixes"))
  assert.ok(organise, actions.map((a) => a.title).join(", "))
  assert.ok(vscode.CodeActionKind.SourceOrganizeImports.contains(organise.kind))
  assert.ok(await vscode.workspace.applyEdit(organise.edit))
  assert.equal(doc.getText(), "@prefix a: <http://a/> .\n@prefix z: <http://z/> .\na:x z:p a:y .\n")
  await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor")
})

check("shorten all IRIs is resolved and applied", async () => {
  const content = "@prefix a: <http://a/> .\n<http://a/x> a:p <http://a/y> .\n"
  const doc = await vscode.workspace.openTextDocument({ language: "turtle", content })
  await vscode.window.showTextDocument(doc)
  await settledDiagnostics(doc)
  const range = new vscode.Range(1, 0, 1, 0)
  const kind = vscode.CodeActionKind.RefactorRewrite.value
  const { action: all, actions } = await serverAction(doc, range, kind, 10, (as) => as.find((a) => a.title === "Shorten all IRIs in file" && a.edit))
  assert.ok(all?.edit, actions.map((a) => a.title).join(", "))
  assert.ok(await vscode.workspace.applyEdit(all.edit))
  assert.equal(doc.getText(), "@prefix a: <http://a/> .\na:x a:p a:y .\n")
  await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor")
})

check("Format Document lays out the file", async () => {
  const doc = await vscode.workspace.openTextDocument({ language: "turtle", content: "@prefix ex: <http://e/> .\nex:a a ex:Thing;ex:knows ex:b .\n" })
  await vscode.window.showTextDocument(doc)
  await settledDiagnostics(doc)
  const edits = await vscode.commands.executeCommand("vscode.executeFormatDocumentProvider", doc.uri, { tabSize: 4, insertSpaces: true })
  assert.ok(edits?.length > 0, "no formatting edits")
  const edit = new vscode.WorkspaceEdit()
  edit.set(doc.uri, edits)
  assert.ok(await vscode.workspace.applyEdit(edit))
  assert.equal(doc.getText(), "@prefix ex: <http://e/> .\n\nex:a a ex:Thing ;\n    ex:knows ex:b .\n")
  await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor")
})

check("outline lists subjects", async () => {
  const doc = await open(path.join(ws, "people.ttl"))
  const syms = await vscode.commands.executeCommand("vscode.executeDocumentSymbolProvider", doc.uri)
  const names = syms.map((s) => s.name)
  assert.ok(names.includes("ex:alice") && names.includes("ex:bob"), names.join(", "))
})

check("a .trig file is TriG: no warnings, prefixes from prefixes.ttl", async () => {
  const doc = await open(path.join(datasets, "graphs.trig"))
  assert.equal(doc.languageId, "trig")
  const d = problems(await settledDiagnostics(doc))
  assert.deepEqual(d, [], fmt(d))
})

check("hover in a .trig graph block shows the vocabulary comment", async () => {
  const doc = await open(path.join(datasets, "graphs.trig"))
  const hovers = await vscode.commands.executeCommand("vscode.executeHoverProvider", doc.uri, posOf(doc, "a dx:Pers"))
  const text = hovers.flatMap((h) => h.contents.map((c) => c.value ?? String(c))).join("\n")
  assert.match(text, /Someone the dataset describes/)
})

check("a TriG syntax error is reported", async () => {
  const doc = await vscode.workspace.openTextDocument({ language: "trig", content: "@prefix ex: <http://e/> .\nex:g {\n  ex:a ex:p ex:o .\n" })
  await vscode.window.showTextDocument(doc)
  let d = []
  for (let i = 0; i < 40 && d.length === 0; i++) {
    await sleep(50)
    d = vscode.languages.getDiagnostics(doc.uri).filter((x) => x.severity === vscode.DiagnosticSeverity.Error)
  }
  assert.ok(d.some((x) => /Unclosed '\{'/.test(x.message)), fmt(d))
  await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor")
})

check("an N-Quads file is N-Quads: no problems, graph labels allowed", async () => {
  const doc = await open(path.join(query, "data.nq"))
  assert.equal(doc.languageId, "nquads")
  const d = problems(await settledDiagnostics(doc))
  assert.deepEqual(d, [], fmt(d))
})

check("a SPARQL file is SPARQL: no problems, hover on a workspace term", async () => {
  const doc = await open(path.join(query, "people.rq"))
  assert.equal(doc.languageId, "sparql")
  const d = problems(await settledDiagnostics(doc))
  assert.deepEqual(d, [], fmt(d))
  const hovers = await vscode.commands.executeCommand("vscode.executeHoverProvider", doc.uri, posOf(doc, "a ex:Pers"))
  const text = hovers.flatMap((h) => h.contents.map((c) => c.value ?? String(c))).join("\n")
  assert.match(text, /A human being the dataset describes/)
})

check("a SPARQL syntax error is reported", async () => {
  const doc = await vscode.workspace.openTextDocument({ language: "sparql", content: "SELECT ?x WHERE { ?x ?p }\n" })
  await vscode.window.showTextDocument(doc)
  let d = []
  for (let i = 0; i < 40 && d.length === 0; i++) {
    await sleep(50)
    d = vscode.languages.getDiagnostics(doc.uri).filter((x) => x.severity === vscode.DiagnosticSeverity.Error)
  }
  assert.ok(d.length > 0, "no SPARQL syntax error")
  await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor")
})

check("an N-Triples file is N-Triples: @prefix is an error", async () => {
  const nt = await open(path.join(datasets, "people.nt"))
  assert.equal(nt.languageId, "ntriples")
  assert.deepEqual(problems(await settledDiagnostics(nt)), [])
  const doc = await vscode.workspace.openTextDocument({ language: "ntriples", content: "@prefix ex: <http://e/> .\n<http://e/a> <http://e/p> <http://e/o> .\n" })
  await vscode.window.showTextDocument(doc)
  let d = []
  for (let i = 0; i < 40 && d.length === 0; i++) {
    await sleep(50)
    d = vscode.languages.getDiagnostics(doc.uri).filter((x) => x.severity === vscode.DiagnosticSeverity.Error)
  }
  assert.ok(d.some((x) => /N-Triples does not allow directives/.test(x.message)), fmt(d))
  await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor")
})

check("semantic tokens provider returns tokens (foaf:Person is a class)", async () => {
  const doc = await open(path.join(ws, "people.ttl"))
  await settledDiagnostics(doc)
  const legend = await vscode.commands.executeCommand("vscode.provideDocumentSemanticTokensLegend", doc.uri)
  const tokens = await vscode.commands.executeCommand("vscode.provideDocumentSemanticTokens", doc.uri)
  assert.ok(legend && tokens?.data?.length > 0, "no semantic tokens")
  const at = posOf(doc, "a foaf:", 0)
  let line = 0
  let char = 0
  const found = []
  for (let i = 0; i < tokens.data.length; i += 5) {
    if (tokens.data[i] > 0) char = 0
    line += tokens.data[i]
    char += tokens.data[i + 1]
    if (line === at.line) found.push(legend.tokenTypes[tokens.data[i + 3]])
  }
  assert.ok(found.includes("class") && found.includes("keyword"), found.join(", "))
})

check("inlay hints show the label after an opaque name", async () => {
  const content = '@prefix ex: <http://e/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\nex:P0042 rdfs:label "pump pressure" .\nex:x ex:p ex:P0042 .\n'
  const doc = await vscode.workspace.openTextDocument({ language: "turtle", content })
  await vscode.window.showTextDocument(doc)
  await settledDiagnostics(doc)
  const range = new vscode.Range(0, 0, doc.lineCount, 0)
  const hints = await vscode.commands.executeCommand("vscode.executeInlayHintProvider", doc.uri, range)
  const labels = hints.map((h) => (typeof h.label === "string" ? h.label : h.label.map((p) => p.value).join("")))
  assert.deepEqual(labels, ["pump pressure", "pump pressure"])
  assert.equal(hints[1].position.line, 3)
  await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor")
})

check("a reference lens opens the references view", async () => {
  const doc = await open(path.join(ws, "people.ttl"))
  await settledDiagnostics(doc)
  const lenses = await vscode.commands.executeCommand("vscode.executeCodeLensProvider", doc.uri, 100)
  const bob = lenses.find((l) => l.range.start.line === posOf(doc, "ex:bob a").line)
  assert.ok(bob?.command, `lenses: ${JSON.stringify(lenses)}`)
  assert.match(bob.command.title, /^[1-9]\d* references?$/)
  assert.equal(bob.command.command, "turtle.showReferences")
  // editor.action.showReferences rejects arguments that are not a URI, a position and locations.
  await vscode.commands.executeCommand(bob.command.command, ...bob.command.arguments)
  await vscode.commands.executeCommand("closeReferenceSearch")
})

// The Query Results panel (src/query-results.ts), over the real server: the
// client declares experimental["turtle/queryResults"] and the server answers
// the result object (docs/specs/query-results-panel.md, "Server seam"); a
// summary string instead fails the check.
const queryTabs = () =>
  vscode.window.tabGroups.all.flatMap((g) => g.tabs).filter((t) => t.input instanceof vscode.TabInputWebview && t.label.startsWith("Query Results: "))
const header = /^\d[\d,]* rows? · /

/** Runs `doc`'s "▶ Run query" lens; its answer must be a SELECT result object. */
async function runLens(doc) {
  await settledDiagnostics(doc)
  const lenses = await vscode.commands.executeCommand("vscode.executeCodeLensProvider", doc.uri, 100)
  const lens = lenses.find((l) => l.command?.command === "turtle.runQuery")
  assert.ok(lens, `lenses: ${JSON.stringify(lenses)}`)
  assert.equal(lens.command.title, "▶ Run query")
  assert.equal(lens.range.start.line, posOf(doc, "SELECT", 0).line)
  const answer = await vscode.commands.executeCommand(lens.command.command, ...lens.command.arguments)
  assert.equal(answer?.answer?.kind, "select", `the answer: ${JSON.stringify(answer)}`)
  // By path: on Windows the server may spell the drive file:///C:/ where
  // VS Code spells it file:///c%3A/. The panel is the server's URI's.
  assert.equal(vscode.Uri.parse(answer.uri).fsPath, doc.uri.fsPath)
  return answer.uri
}

check("the Run query lens opens one Query Results panel per query beside it, and a rerun reuses that panel", async () => {
  const probe = (await graphApi()).queryResults()
  // Created for this check and removed afterwards (the fixtures stay as they are).
  const second = path.join(query, "__vscode-second.rq")
  fs.writeFileSync(second, "PREFIX ex: <https://query.example.org/def/>\n\nSELECT ?person\nWHERE { ?person a ex:Person }\n")
  try {
    const doc = await open(path.join(query, "people.rq"))
    const uri = await runLens(doc)
    await until(`a Query Results tab in ${vscode.window.tabGroups.all.flatMap((g) => g.tabs.map((t) => t.label))}`, () => queryTabs().length === 1, 2000)
    await until("the panel's header after a draw", () => header.test(probe.panel(uri)?.status ?? ""))
    // Beside the query, which keeps the focus.
    const queryEditor = vscode.window.visibleTextEditors.find((e) => e.document.uri.fsPath === doc.uri.fsPath)
    assert.ok(queryEditor && queryTabs()[0].group.viewColumn !== queryEditor.viewColumn, "the panel is not beside the query")
    // By path: on Windows the same file can come back as file:///C:/ or file:///c%3A/.
    assert.equal(vscode.window.activeTextEditor?.document.uri.fsPath, doc.uri.fsPath)

    const doc2 = await vscode.workspace.openTextDocument(vscode.Uri.file(second))
    await vscode.window.showTextDocument(doc2, queryEditor.viewColumn)
    const uri2 = await runLens(doc2)
    await until("a second Query Results tab", () => queryTabs().length === 2, 2000)
    await until("the second panel's header after a draw", () => header.test(probe.panel(uri2)?.status ?? ""))
    assert.equal(probe.count(), 2, "not one panel per query")

    for (const [u, reasoning] of [[uri, "default"], [uri2, "off"]]) {
      const panel = probe.panel(u)
      await panel.receive({ type: "rerun", reasoning })
      assert.equal(panel.answers, 2, `the rerun's answer did not reach the panel of ${u}`)
      assert.equal(probe.count(), 2, `a new panel on the rerun of ${u}`)
      assert.equal(queryTabs().length, 2, `a new Query Results tab on the rerun of ${u}`)
      await until("the header after the rerun", () => header.test(probe.panel(u)?.status ?? ""))
    }
    assert.equal(probe.panel(uri2).answers, 2, "the second query's rerun reached the first panel")

    await probe.panel(uri).receive({ type: "copy", view: probe.panel(uri).view })
    assert.match(await vscode.env.clipboard.readText(), /^\?person\t\?name\t\?org\n/)
  } finally {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors")
    fs.rmSync(second, { force: true })
  }
  await until("the panels to be disposed", () => probe.count() === 0, 2000)
})

check("Copy acts on the view on screen: a Copy that names an earlier view copies nothing", async () => {
  const probe = (await graphApi()).queryResults()
  try {
    const doc = await open(path.join(query, "people.rq"))
    const uri = await runLens(doc)
    await until("the panel's header after a draw", () => header.test(probe.panel(uri)?.status ?? ""))
    const panel = probe.panel(uri)
    const first = panel.view
    await panel.receive({ type: "rerun", reasoning: "off" })
    await until("the header after the rerun", () => header.test(probe.panel(uri)?.status ?? ""))
    assert.notEqual(panel.view, first)
    // A click queued on the first view, handled after the rerun landed.
    await vscode.env.clipboard.writeText("unchanged")
    await panel.receive({ type: "copy", view: first })
    assert.equal(await vscode.env.clipboard.readText(), "unchanged", "copied a view that is not on screen")
    await panel.receive({ type: "copy", view: panel.view })
    assert.match(await vscode.env.clipboard.readText(), /^\?person\t\?name\t\?org\n/)
  } finally {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors")
  }
  await until("the panel to be disposed", () => probe.count() === 0, 2000)
})

check("Run query with the query's URI spelled another way still fills that query's one panel", async () => {
  const probe = (await graphApi()).queryResults()
  try {
    const doc = await open(path.join(query, "people.rq"))
    const uri = await runLens(doc)
    await until("the panel's header after a draw", () => header.test(probe.panel(uri)?.status ?? ""))
    // The same file, one letter percent-encoded, as another caller may spell it
    // (on Windows, file:///C:/ against file:///c%3A/).
    const other = uri.replace(/people\.rq$/, "%70eople.rq")
    assert.notEqual(other, uri)
    const before = probe.panel(uri).answers
    const answer = await vscode.commands.executeCommand("turtle.runQuery", other)
    assert.equal(answer?.answer?.kind, "select", `the answer: ${JSON.stringify(answer)}`)
    assert.equal(probe.count(), 1, "a second panel for the same query")
    assert.equal(probe.panel(other)?.answers, before + 1, "the answer did not reach the query's panel")
  } finally {
    await vscode.commands.executeCommand("workbench.action.closeAllEditors")
  }
  await until("the panel to be disposed", () => probe.count() === 0, 2000)
})

check("saving a file that violates the project shapes shows a SHACL violation", async () => {
  // Created for this check and removed afterwards (the fixtures stay as they are).
  const file = path.join(project, "data", "__vscode-shacl.ttl")
  fs.writeFileSync(file, 'obj:pump-09 a sd:Asset ;\n    sd:designation "=P09" .\n')
  try {
    const doc = await open(file)
    const edit = new vscode.WorkspaceEdit()
    edit.replace(doc.uri, new vscode.Range(posOf(doc, '"=P09"', 1), posOf(doc, '"=P09"', 5)), "P09")
    assert.ok(await vscode.workspace.applyEdit(edit))
    assert.ok(await doc.save())
    const code = (d) => (typeof d.code === "object" ? d.code.value : d.code)
    let d = []
    for (let i = 0; i < 100 && d.length === 0; i++) {
      await sleep(50)
      d = vscode.languages.getDiagnostics(doc.uri).filter((x) => code(x) === "shacl-violation")
    }
    assert.equal(d.length, 1, fmt(vscode.languages.getDiagnostics(doc.uri)))
    assert.match(d[0].message, /designation/)
    assert.equal(d[0].range.start.line, 1)
    await vscode.commands.executeCommand("workbench.action.closeActiveEditor")
  } finally {
    fs.rmSync(file, { force: true })
  }
})

// The workspace graph panel (src/graph.ts): registered, not contributed.
const graphApi = () => vscode.extensions.getExtension("abhishekkundu25.turtle-language-server").activate()
const graphTabs = () =>
  vscode.window.tabGroups.all.flatMap((g) => g.tabs).filter((t) => t.label === "Workspace Graph" && t.input instanceof vscode.TabInputWebview)
async function until(what, ok, ms = 15000) {
  for (const end = Date.now() + ms; !(await ok()); await sleep(50)) if (Date.now() > end) assert.fail(`timed out waiting for ${what}`)
}

check("the graph command is in the palette, the editor title and the Explorer menu, shown while the server offers it", async () => {
  const pkg = vscode.extensions.getExtension("abhishekkundu25.turtle-language-server").packageJSON
  assert.ok(pkg.contributes.commands.some((c) => c.command === "turtle.showGraph" && c.icon), "no contributed command with an icon")
  for (const menu of ["commandPalette", "editor/title", "explorer/context"]) {
    const item = (pkg.contributes.menus[menu] ?? []).find((m) => m.command === "turtle.showGraph")
    assert.ok(item && /turtle\.graphAvailable/.test(item.when), `${menu}: missing, or not gated on turtle.graphAvailable`)
  }
  assert.ok((await vscode.commands.getCommands(true)).includes("turtle.showGraph"), "turtle.showGraph is not registered")
})

check("the graph panel opens, its request reaches the server and the view draws the answer", async () => {
  const api = await graphApi()
  await vscode.commands.executeCommand("turtle.showGraph")
  const tabs = () => JSON.stringify(vscode.window.tabGroups.all.flatMap((g) => g.tabs).map((t) => [t.label, t.input?.constructor?.name, t.input?.viewType]))
  await until(`a Workspace Graph tab in ${tabs()}`, () => graphTabs().length === 1, 2000)
  await until("an answer", () => api.graph()?.answers > 0)
  assert.ok(api.graph().nodes > 0, "the answer has no nodes")
  await until("the view's status after a draw", () => /^Showing [1-9][\d,]* of [1-9]/.test(api.graph()?.status ?? ""))
  // Asking again shows the same panel.
  await vscode.commands.executeCommand("turtle.showGraph")
  assert.equal(graphTabs().length, 1, "a second Workspace Graph tab")
})

check("a reveal from the graph opens the file at the range, and an edit refreshes the graph", async () => {
  const api = await graphApi()
  const probe = api.graph()
  assert.ok(probe, "the graph panel is not open")
  const uri = vscode.Uri.file(path.join(ws, "people.ttl"))
  const range = { start: { line: 4, character: 0 }, end: { line: 4, character: 8 } }
  await probe.receive({ type: "reveal", uri: uri.toString(), range })
  const editor = vscode.window.activeTextEditor
  assert.equal(editor?.document.uri.toString(), uri.toString())
  assert.deepEqual([editor.selection.start.line, editor.selection.start.character, editor.selection.end.character], [4, 0, 8])
  assert.equal(graphTabs().length, 1, "the reveal replaced the graph panel")
  const answers = probe.answers
  const edit = new vscode.WorkspaceEdit()
  edit.insert(uri, new vscode.Position(editor.document.lineCount, 0), "ex:graphRefresh ex:p ex:o .\n")
  assert.ok(await vscode.workspace.applyEdit(edit))
  try {
    await until("a refresh after the edit", () => probe.answers > answers, 5000)
  } finally {
    await vscode.commands.executeCommand("workbench.action.files.revert")
  }
})

check("a node's error mark goes when its file is fixed: the graph's answer lists the file with no diagnostics", async () => {
  const api = await graphApi()
  const probe = api.graph()
  assert.ok(probe, "the graph panel is not open")
  const uri = vscode.Uri.file(path.join(ws, "org.ttl"))
  const key = uri.toString()
  let id = 1_000_000
  // Asks the way the page does, and reads the diagnostics sent with the answer.
  // The answer keys files by the server's spelling of the URI (`file:///C:/…` on
  // Windows, where VS Code writes `file:///c%3A/…`): find the entry by its file.
  const forFile = (all) => Object.entries(all ?? {}).find(([u]) => vscode.Uri.parse(u).toString() === key)?.[1]
  const ask = async () => (await probe.receive({ type: "request", id: id++, method: "turtle/graph", params: { layout: { iterations: 0 } } }), forFile(probe.diagnostics))
  const doc = await vscode.workspace.openTextDocument(uri)
  const clean = doc.getText()
  const whole = () => new vscode.Range(new vscode.Position(0, 0), doc.positionAt(doc.getText().length))
  const broken = new vscode.WorkspaceEdit()
  broken.replace(uri, whole(), `${clean}ex:broken ex:p .\n`)
  assert.ok(await vscode.workspace.applyEdit(broken))
  try {
    await until("an error mark on org.ttl", async () => (await ask())?.some((d) => d.severity === 1))
    const fixed = new vscode.WorkspaceEdit()
    fixed.replace(uri, whole(), clean)
    assert.ok(await vscode.workspace.applyEdit(fixed))
    let last
    await until("org.ttl with no diagnostics in the answer", async () => (last = await ask())?.length === 0, 5000).catch((err) => {
      throw new Error(`${err.message}; last answer for org.ttl: ${JSON.stringify(last)}`)
    })
  } finally {
    await doc.save()
  }
})

check("closing the graph panel disposes it", async () => {
  const api = await graphApi()
  assert.ok(await vscode.window.tabGroups.close(graphTabs()), "the tab did not close")
  await until("the panel to be disposed", () => api.graph() === undefined, 2000)
  assert.equal(graphTabs().length, 0)
  await vscode.commands.executeCommand("workbench.action.closeAllEditors")
})

// These two restart the server, so they run last.
async function running(api) {
  await api.idle()
  for (let i = 0; i < 200 && !api.client()?.isRunning(); i++) await sleep(50)
  return api.client()?.isRunning() === true
}

check("a bad turtle.server.path, then a good one, ends with the server running", async () => {
  const api = await vscode.extensions.getExtension("abhishekkundu25.turtle-language-server").activate()
  const config = vscode.workspace.getConfiguration("turtle")
  const was = config.inspect("server.path")?.globalValue
  const Global = vscode.ConfigurationTarget.Global
  try {
    await config.update("server.path", path.join(fixtures, "no-such-dir", "turtle-lsp"), Global)
    await vscode.commands.executeCommand("turtle.restartServer")
    await api.idle()
    assert.ok(!api.client()?.isRunning(), "a server started from a path that does not exist")
    await config.update("server.path", was, Global)
    await vscode.commands.executeCommand("turtle.restartServer")
    assert.ok(await running(api), "the server is not running after the path was fixed")
  } finally {
    await config.update("server.path", was, Global)
    await vscode.commands.executeCommand("turtle.restartServer")
    await running(api)
  }
})

check("turtle-lsp.json decides a setting the user did not set (format.lineWidth)", async () => {
  const api = await vscode.extensions.getExtension("abhishekkundu25.turtle-language-server").activate()
  const file = path.join(fixtures, "turtle-lsp.json")
  const content =
    '@prefix ex: <http://e/> .\nex:a ex:p "aaaaaaaaaa", "bbbbbbbbbb", "cccccccccc", "dddddddddd", "eeeeeeeeee" .\n'
  const format = async () => {
    const doc = await vscode.workspace.openTextDocument({ language: "turtle", content })
    await vscode.window.showTextDocument(doc)
    const edits = await vscode.commands.executeCommand("vscode.executeFormatDocumentProvider", doc.uri, { tabSize: 2, insertSpaces: true })
    const edit = new vscode.WorkspaceEdit()
    edit.set(doc.uri, edits ?? [])
    await vscode.workspace.applyEdit(edit)
    const text = doc.getText()
    await vscode.commands.executeCommand("workbench.action.revertAndCloseActiveEditor")
    return text
  }
  try {
    assert.ok(!/,\n/.test(await format()), "the default width wraps the list")
    fs.writeFileSync(file, JSON.stringify({ format: { lineWidth: 30 } }))
    await vscode.commands.executeCommand("turtle.restartServer")
    assert.ok(await running(api))
    assert.match(await format(), /,\n/, "turtle-lsp.json's width 30 did not reach the formatter")
  } finally {
    fs.rmSync(file, { force: true })
    await vscode.commands.executeCommand("turtle.restartServer")
    await running(api)
  }
})

exports.run = async function run() {
  let failed = 0
  for (const { name, fn } of checks) {
    try {
      await fn()
      console.log(`ok - ${name}`)
    } catch (err) {
      failed++
      console.log(`not ok - ${name}: ${String(err?.message ?? err).split("\n").join(" | ")}`)
    }
  }
  console.log(`${checks.length - failed}/${checks.length} VS Code checks passed`)
  if (failed) throw new Error(`${failed} VS Code check(s) failed`)
}
