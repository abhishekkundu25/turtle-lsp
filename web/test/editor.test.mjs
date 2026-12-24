// The editor page (editor mode) in the installed Google Chrome, driven by
// Playwright: Monaco with turtle-lsp running in a worker, the explorer, the
// Problems panel, import and export. Run `npm run web:build` first.
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { chromium, webkit, firefox } from "playwright-core"
import { listen } from "./static-server.mjs"

// BROWSER=webkit or BROWSER=firefox runs these in Playwright's builds of
// those browsers; the default is the installed Google Chrome.
const BROWSER = process.env.BROWSER ?? "chrome"
const launch = () => (BROWSER === "chrome" ? chromium.launch({ channel: "chrome", headless: true }) : { webkit, firefox }[BROWSER].launch({ headless: true }))

let server, origin, browser
before(async () => {
  server = await listen()
  origin = server.origin
  browser = await launch()
})
after(async () => {
  await browser?.close()
  await server?.close()
})

// A fresh browser profile on the editor, ready: Monaco loaded, the server
// started and the first diagnostics shown.
async function open({ context, intro = false } = {}) {
  const ctx = context ?? (await browser.newContext({ viewport: { width: 1440, height: 900 }, acceptDownloads: true }))
  const page = await ctx.newPage()
  // The first-visit note is tested on its own (`intro: true`).
  if (!intro) await page.addInitScript(() => localStorage.setItem("rdf-editor-intro-seen", "1"))
  const errors = []
  const foreign = []
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()))
  page.on("pageerror", (e) => errors.push(String(e)))
  page.on("request", (r) => {
    const u = r.url()
    if (!u.startsWith(origin) && !u.startsWith("data:") && !u.startsWith("blob:")) foreign.push(u)
  })
  await page.goto(origin + "/index.html")
  await page.locator("body[data-ready='true']").waitFor({ timeout: 20_000 })
  return { page, ctx, errors, foreign, close: () => ctx.close() }
}

// Wait until the workspace is written to the browser's storage (the page says so in body[data-saved]).
const saved = (page) => page.locator("body[data-saved='true']").waitFor({ timeout: 10_000 })
// Wait until the language server has nothing pending.
const settled = (page) => page.locator("body[data-busy='false']").waitFor({ timeout: 10_000 })
const item = (page, p) => page.locator(`[role=treeitem][data-path="${p}"]`)
const openFile = async (page, p) => {
  await item(page, p).click()
  await page.getByRole("tab", { name: p.split("/").pop() }).waitFor()
}
const text = (page, p) => page.evaluate((p) => window.monaco.editor.getModel(window.monaco.Uri.parse(`file:///work/${p}`))?.getValue(), p)
// Put the cursor on `needle` (+ offset) in the active editor and run a command.
async function at(page, needle, offset, command) {
  await page.evaluate(
    ([needle, offset, command]) => {
      const ed = window.monaco.editor.getEditors()[0]
      const m = ed.getModel()
      const pos = m.getPositionAt(m.getValue().indexOf(needle) + offset)
      ed.setPosition(pos)
      ed.focus()
      if (command) ed.trigger("test", command, {})
    },
    [needle, offset, command]
  )
}

test("the editor opens on the sample workspace, with its folders, analysed, loading nothing from elsewhere", async () => {
  const { page, errors, foreign, close } = await open()
  try {
    for (const p of ["ontology", "shapes", "data", "queries", "ontology/core.ttl", "shapes/person.ttl", "data/people.ttl", "queries/people.rq"]) {
      await item(page, p).waitFor()
    }
    assert.equal(await item(page, "data").getAttribute("aria-expanded"), "true")
    await page.getByRole("tab", { name: "start-here.ttl" }).waitFor()
    assert.ok(Number(await page.locator("#status-errors").textContent()) > 0)
    await page.locator("#status-version", { hasText: /turtle-lsp \d+\.\d+\.\d+/ }).waitFor()
    assert.deepEqual(errors, [])
    assert.deepEqual(foreign, [])
  } finally {
    await close()
  }
})

test("problems are listed by file and clicking one opens its file at its place", async () => {
  const { page, close } = await open()
  try {
    await page.getByRole("tab", { name: /^Problems/ }).click()
    const row = page.locator(".problem", { hasText: "'labl' is not defined" })
    await row.click()
    await page.getByRole("tab", { name: "core.ttl" }).waitFor()
    const line = await page.evaluate(() => window.monaco.editor.getEditors()[0].getPosition().lineNumber)
    const want = (await text(page, "ontology/core.ttl")).split("\n").findIndex((l) => l.includes("rdfs:labl")) + 1
    assert.equal(line, want)
    assert.ok((await page.locator(".problem", { hasText: "shacl-violation" }).count()) >= 2)
  } finally {
    await close()
  }
})

test("hover and completion come from the language server", async () => {
  const { page, close } = await open()
  try {
    await openFile(page, "data/people.ttl")
    await at(page, "ex:worksFor", 4, "editor.action.showHover")
    await page.locator(".monaco-hover", { hasText: "works for" }).waitFor()
    await at(page, "ex:name", 3, "editor.action.triggerSuggest")
    await page.locator(".suggest-widget", { hasText: "ex:worksFor" }).waitFor()
  } finally {
    await close()
  }
})

test("a SHACL query in a Turtle string gets SPARQL suggestions as you type; other languages keep Monaco's default", async () => {
  const { page, close } = await open()
  try {
    const strings = () => page.evaluate(() => window.monaco.editor.getEditors()[0].getOption(window.monaco.editor.EditorOption.quickSuggestions).strings)
    await openFile(page, "queries/people.rq")
    assert.equal(await strings(), "off")
    await openFile(page, "data/people.ttl")
    assert.equal(await strings(), "on")
    await page.evaluate(() => {
      const m = window.monaco.editor.getEditors()[0].getModel()
      m.setValue(m.getValue() + '\nex:S <http://www.w3.org/ns/shacl#select> """SELECT $this WHERE {  }""" .\n')
    })
    await settled(page)
    await at(page, "WHERE { ", 8)
    await page.keyboard.type("OPT")
    await page.locator(".suggest-widget", { hasText: "OPTIONAL" }).waitFor()
  } finally {
    await close()
  }
})

test("an .owl or .rdf file opens with Monaco's XML colouring, named RDF/XML, with the server's hover and no formatter", async () => {
  const { page, errors, close } = await open()
  try {
    const owl = '<?xml version="1.0"?>\n<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"\n         xmlns:owl="http://www.w3.org/2002/07/owl#">\n  <owl:Class rdf:about="http://example.org/Thing"/>\n</rdf:RDF>\n'
    await page.locator("#files-input").setInputFiles([
      { name: "onto.owl", mimeType: "application/rdf+xml", buffer: Buffer.from(owl) },
      { name: "data.rdf", mimeType: "application/rdf+xml", buffer: Buffer.from(owl) },
    ])
    for (const p of ["onto.owl", "data.rdf"]) {
      await item(page, p).waitFor()
      assert.equal(await item(page, p).locator(".fi").textContent(), "XML", p)
    }
    await openFile(page, "onto.owl")
    const language = await page.evaluate(() => window.monaco.editor.getModel(window.monaco.Uri.parse("file:///work/onto.owl")).getLanguageId())
    assert.equal(language, "xml")
    assert.equal(await page.locator("#status-lang").textContent(), "RDF/XML")
    // Monaco's XML tokenizer loads (under the page's CSP) and colours the tags.
    await page.waitForFunction(() => window.monaco.editor.tokenize("<a b='c'/>", "xml")[0].some((t) => t.type.endsWith(".xml")), null, { timeout: 10_000 })
    // The server's hover on the class's IRI; no formatting action for XML.
    await at(page, 'rdf:about="http://example.org/Thi', 19, "editor.action.showHover")
    await page.locator(".monaco-hover", { hasText: "example.org/Thing" }).waitFor()
    const formats = await page.evaluate(() => window.monaco.editor.getEditors()[0].getAction("editor.action.formatDocument").isSupported())
    assert.equal(formats, false)
    await settled(page)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("an .ofn file opens as OWL Functional syntax, coloured, with the server's errors as markers, its hover, completion and no formatter", async () => {
  const { page, errors, close } = await open()
  try {
    const ofn = "Prefix(:=<http://example.org/o#>)\nOntology(<http://example.org/o>\nDeclaration(Class(:A))\nSubClassOf(:A nope:B)\nAnnotationAssertion(rdfs:label :A \"Apple\")\n)\n"
    await page.locator("#files-input").setInputFiles([{ name: "onto.ofn", mimeType: "text/plain", buffer: Buffer.from(ofn) }])
    await item(page, "onto.ofn").waitFor()
    assert.equal(await item(page, "onto.ofn").locator(".fi").textContent(), "OFN")
    await openFile(page, "onto.ofn")
    const uri = "file:///work/onto.ofn"
    const language = await page.evaluate((u) => window.monaco.editor.getModel(window.monaco.Uri.parse(u)).getLanguageId(), uri)
    assert.equal(language, "ofn")
    assert.equal(await page.locator("#status-lang").textContent(), "OWL Functional")
    const tokens = await page.evaluate(() => window.monaco.editor.tokenize("SubClassOf(:A <http://e/B>) # c", "ofn")[0].map((t) => t.type))
    assert.ok(tokens.some((t) => t.startsWith("keyword")) && tokens.some((t) => t.startsWith("comment")), tokens.join(", "))
    // The server's error, at its span: line 4, after "SubClassOf(:A ".
    await page.waitForFunction(
      (u) => window.monaco.editor.getModelMarkers({ resource: window.monaco.Uri.parse(u) }).some((m) => m.code === "ofn-syntax"),
      uri,
      { timeout: 10_000 }
    )
    const markers = await page.evaluate((u) => window.monaco.editor.getModelMarkers({ resource: window.monaco.Uri.parse(u) }).map((m) => [m.code, m.startLineNumber, m.startColumn, m.message]), uri)
    assert.deepEqual(markers, [["ofn-syntax", 4, 15, "Undeclared prefix 'nope:'"]])
    // The server's hover on the class: its label, read from the axioms.
    await at(page, "Class(:A", 7, "editor.action.showHover")
    await page.locator(".monaco-hover", { hasText: "Apple" }).waitFor()
    // Completion: the axiom keywords at the start of an axiom.
    await page.keyboard.press("Escape")
    await at(page, "SubClassOf(:A nope", 0, "editor.action.triggerSuggest")
    await page.locator(".suggest-widget", { hasText: "EquivalentClasses" }).waitFor()
    await page.keyboard.press("Escape")
    const formats = await page.evaluate(() => window.monaco.editor.getEditors()[0].getAction("editor.action.formatDocument").isSupported())
    assert.equal(formats, false)
    await settled(page)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("an .owx file opens as OWL/XML, coloured as XML, with the server's errors as markers, its hover and no formatter", async () => {
  const { page, errors, close } = await open()
  try {
    const owx = `<?xml version="1.0"?>
<Ontology xmlns="http://www.w3.org/2002/07/owl#" ontologyIRI="http://example.org/o">
    <Prefix name="" IRI="http://example.org/o#"/>
    <Prefix name="rdfs" IRI="http://www.w3.org/2000/01/rdf-schema#"/>
    <Declaration><Class abbreviatedIRI=":A"/></Declaration>
    <SubClassOf><Class abbreviatedIRI=":A"/><Class abbreviatedIRI="nope:B"/></SubClassOf>
    <AnnotationAssertion><AnnotationProperty abbreviatedIRI="rdfs:label"/><AbbreviatedIRI>:A</AbbreviatedIRI><Literal>Apple</Literal></AnnotationAssertion>
</Ontology>
`
    await page.locator("#files-input").setInputFiles([{ name: "onto.owx", mimeType: "application/owl+xml", buffer: Buffer.from(owx) }])
    await item(page, "onto.owx").waitFor()
    assert.equal(await item(page, "onto.owx").locator(".fi").textContent(), "XML")
    await openFile(page, "onto.owx")
    const uri = "file:///work/onto.owx"
    const language = await page.evaluate((u) => window.monaco.editor.getModel(window.monaco.Uri.parse(u)).getLanguageId(), uri)
    assert.equal(language, "xml")
    assert.equal(await page.locator("#status-lang").textContent(), "OWL/XML")
    await page.waitForFunction(() => window.monaco.editor.tokenize("<a b='c'/>", "xml")[0].some((t) => t.type.endsWith(".xml")), null, { timeout: 10_000 })
    // The server's error, at its span: line 6, the value "nope:B".
    await page.waitForFunction(
      (u) => window.monaco.editor.getModelMarkers({ resource: window.monaco.Uri.parse(u) }).some((m) => m.code === "owx-syntax"),
      uri,
      { timeout: 10_000 }
    )
    const markers = await page.evaluate((u) => window.monaco.editor.getModelMarkers({ resource: window.monaco.Uri.parse(u) }).map((m) => [m.code, m.startLineNumber, m.startColumn, m.endColumn]), uri)
    assert.deepEqual(markers, [["owx-syntax", 6, 68, 74]])
    // The server's hover on the declared class: its label, read from the axioms.
    await at(page, 'abbreviatedIRI=":A"', 17, "editor.action.showHover")
    await page.locator(".monaco-hover", { hasText: "Apple" }).waitFor()
    const formats = await page.evaluate(() => window.monaco.editor.getEditors()[0].getAction("editor.action.formatDocument").isSupported())
    assert.equal(formats, false)
    await settled(page)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("a query file is a query whatever the case of its extension", async () => {
  const { page, errors, close } = await open()
  try {
    // The same text under a Turtle name is a syntax error.
    const file = (name) => ({ name, mimeType: "text/plain", buffer: Buffer.from("ASK {}") })
    await page.locator("#files-input").setInputFiles([file("q.RQ"), file("t.TTL")])
    await item(page, "q.RQ").waitFor()
    await openFile(page, "t.TTL")
    await openFile(page, "q.RQ")
    const markers = (name) => window.monaco.editor.getModelMarkers({ resource: window.monaco.Uri.parse(`file:///work/${name}`) }).map((m) => m.code)
    await page.waitForFunction((name) => window.monaco.editor.getModelMarkers({ resource: window.monaco.Uri.parse(`file:///work/${name}`) }).length > 0, "t.TTL", { timeout: 10_000 })
    await settled(page)
    assert.equal(await page.evaluate(() => window.monaco.editor.getModel(window.monaco.Uri.parse("file:///work/q.RQ")).getLanguageId()), "sparql")
    assert.deepEqual(await page.evaluate(markers, "q.RQ"), [])
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("a .jsonld file opens with JSON colouring, and the language server checks and explains it", async () => {
  const { page, errors, close } = await open()
  try {
    await openFile(page, "data/carol.jsonld")
    const uri = "file:///work/data/carol.jsonld"
    const language = await page.evaluate((u) => window.monaco.editor.getModel(window.monaco.Uri.parse(u)).getLanguageId(), uri)
    assert.equal(language, "json")
    assert.equal(await page.locator("#status-lang").textContent(), "JSON-LD")
    // Monaco's JSON tokens, not the RDF syntaxes' colouring.
    const tokens = await page.evaluate(() => window.monaco.editor.tokenize('{"name": "Carol"}', "json")[0].map((t) => t.type))
    assert.ok(tokens.some((t) => t.includes("key") && t.endsWith(".json")), tokens.join(", "))
    // Hover on the "name" key (not its context entry): the IRI it stands for.
    await page.evaluate(() => {
      const ed = window.monaco.editor.getEditors()[0]
      const m = ed.getModel()
      ed.setPosition(m.getPositionAt(m.getValue().lastIndexOf('"name"') + 2))
      ed.focus()
      ed.trigger("test", "editor.action.showHover", {})
    })
    await page.locator(".monaco-hover", { hasText: "toolbox.example.org/def/name" }).waitFor()
    // A JSON syntax error is the server's, reported once: Monaco's own JSON
    // checks are off.
    await page.evaluate((u) => {
      const m = window.monaco.editor.getModel(window.monaco.Uri.parse(u))
      m.setValue(m.getValue().replace('"id:carol",', '"id:carol"'))
    }, uri)
    await page.waitForFunction(
      (u) => window.monaco.editor.getModelMarkers({ resource: window.monaco.Uri.parse(u) }).some((m) => m.code === "json-syntax"),
      uri,
      { timeout: 10_000 }
    )
    await settled(page)
    const owners = await page.evaluate((u) => window.monaco.editor.getModelMarkers({ resource: window.monaco.Uri.parse(u) }).map((m) => m.owner), uri)
    assert.deepEqual([...new Set(owners)], ["turtle-lsp"])
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("the file named in a hover opens at its line when clicked", async () => {
  const { page, close } = await open()
  try {
    await openFile(page, "data/people.ttl")
    await at(page, "ex:worksFor", 4, "editor.action.showHover")
    await page.locator(".monaco-hover a", { hasText: /^core\.ttl:\d+$/ }).click()
    await page.getByRole("tab", { name: "core.ttl" }).waitFor()
    const line = await page.evaluate(() => window.monaco.editor.getEditors()[0].getPosition().lineNumber)
    const want = (await text(page, "ontology/core.ttl")).split("\n").findIndex((l) => l.startsWith("ex:worksFor")) + 1
    assert.equal(line, want)
  } finally {
    await close()
  }
})

test("a quick fix applies its edit", async () => {
  const { page, close } = await open()
  try {
    await openFile(page, "ontology/core.ttl")
    await at(page, "rdfs:labl", 2, "editor.action.quickFix")
    await page.locator(".action-widget", { hasText: "Change to 'rdfs:label'" }).waitFor()
    await page.keyboard.press("Enter")
    await page.waitForFunction(() => !window.monaco.editor.getModel(window.monaco.Uri.parse("file:///work/ontology/core.ttl")).getValue().includes("rdfs:labl"))
    await settled(page)
  } finally {
    await close()
  }
})

test("a subject shows its reference count above it, and a click lists the references", async () => {
  const { page, errors, close } = await open()
  try {
    await openFile(page, "data/people.ttl")
    const lens = page.locator(".codelens-decoration a", { hasText: /^\d+ references?$/ }).first()
    await lens.waitFor({ timeout: 10_000 })
    const n = Number((await lens.textContent()).split(" ")[0])
    assert.ok(n > 0, await lens.textContent())
    await lens.click()
    const rows = page.locator(".reference-zone-widget .monaco-list-row")
    await rows.first().waitFor()
    assert.ok((await rows.count()) >= 1)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("rename changes a term in every file, and format lays a file out", async () => {
  const { page, close } = await open()
  try {
    await openFile(page, "ontology/core.ttl")
    await at(page, "ex:worksFor a", 4, "editor.action.rename")
    const input = page.locator(".rename-input")
    await input.waitFor()
    await input.fill("ex:employedBy")
    await input.press("Enter")
    await page.waitForFunction(() => window.monaco.editor.getModel(window.monaco.Uri.parse("file:///work/data/people.ttl")).getValue().includes("ex:employedBy"))
    await openFile(page, "data/people.ttl")
    await at(page, "id:", 0, "editor.action.formatDocument")
    // The indent is the file's own, as Monaco (like VS Code) detects it.
    await page.waitForFunction(() => /^id:acme a ex:Organisation ;\n +rdfs:label "ACME" \.$/m.test(window.monaco.editor.getModel(window.monaco.Uri.parse("file:///work/data/people.ttl")).getValue()))
  } finally {
    await close()
  }
})

test("the explorer creates, renames and deletes files", async () => {
  const { page, close } = await open()
  try {
    await item(page, "data").click()
    await page.getByRole("button", { name: "New File" }).click()
    const name = page.locator(".tree-input")
    await name.fill("extra.ttl")
    await name.press("Enter")
    await item(page, "data/extra.ttl").waitFor()
    await page.getByRole("tab", { name: "extra.ttl" }).waitFor()
    await page.keyboard.type("@prefix ex: <https://e.org/> .\nex:a ex:b ex:c .\n")
    await item(page, "data/extra.ttl").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Rename" }).click()
    await name.fill("renamed.ttl")
    await name.press("Enter")
    await item(page, "data/renamed.ttl").waitFor()
    assert.equal(await item(page, "data/extra.ttl").count(), 0)
    assert.match(await text(page, "data/renamed.ttl"), /ex:a ex:b ex:c/)
    await item(page, "data/renamed.ttl").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Delete" }).click()
    await page.waitForFunction(() => !document.querySelector('[data-path="data/renamed.ttl"]'))
    assert.equal(await text(page, "data/renamed.ttl"), undefined)
  } finally {
    await close()
  }
})

test("an imported folder keeps its structure, and its files are analysed", async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "turtle-web-import-"))
  const { page, errors, close } = await open()
  try {
    fs.mkdirSync(path.join(dir, "model", "shapes"), { recursive: true })
    fs.writeFileSync(path.join(dir, "model", "a.ttl"), "@prefix ex: <https://e.org/> .\nex:a ex:b ex:c .\n")
    fs.writeFileSync(path.join(dir, "model", "shapes", "b.ttl"), "@prefix ex: <https://e.org/> .\nex:s ex:p ex:o ex:q .\n")
    fs.writeFileSync(path.join(dir, "model", "readme.md"), "# not RDF\n")
    await page.locator("#folder-input").setInputFiles(path.join(dir, "model"))
    await item(page, "model/shapes/b.ttl").waitFor()
    await item(page, "model/a.ttl").waitFor()
    assert.equal(await item(page, "model/readme.md").count(), 0)
    await settled(page)
    await page.getByRole("tab", { name: /^Problems/ }).click()
    await page.locator(".problem-file", { hasText: "model/shapes/b.ttl" }).waitFor()
    assert.deepEqual(errors, [])
  } finally {
    await close()
    fs.rmSync(dir, { recursive: true, force: true })
  }
})

test("an imported file that is not UTF-8 is not read: the toast names it, and a file of that name already there is kept", async () => {
  const { page, errors, close } = await open()
  try {
    const ttl = (body) => ({ name: "latin1.ttl", mimeType: "text/plain", buffer: body })
    await page.locator("#files-input").setInputFiles([ttl(Buffer.from("@prefix ex: <https://e.org/> .\nex:a ex:b \"ok\" .\n"))])
    await item(page, "latin1.ttl").waitFor()
    await settled(page)
    const before = await text(page, "latin1.ttl")
    await page.locator("#files-input").setInputFiles([
      ttl(Buffer.concat([Buffer.from('@prefix ex: <https://e.org/> .\nex:a ex:b "caf'), Buffer.from([0xe9]), Buffer.from('" .\n')])),
      { name: "fine.ttl", mimeType: "text/plain", buffer: Buffer.from("@prefix ex: <https://e.org/> .\nex:c ex:d ex:e .\n") },
    ])
    await page.locator("#toast", { hasText: "latin1.ttl not read: not valid UTF-8 (first bad byte at offset 45)" }).waitFor()
    await item(page, "fine.ttl").waitFor()
    assert.match(await page.locator("#toast").textContent(), /^1 file imported/)
    assert.equal(await text(page, "latin1.ttl"), before, "the file already there is not replaced")
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

// The entry names of a zip (its central directory).
function zipNames(buf) {
  const names = []
  let at = buf.lastIndexOf(Buffer.from([0x50, 0x4b, 0x05, 0x06]))
  let p = buf.readUInt32LE(at + 16)
  const n = buf.readUInt16LE(at + 10)
  for (let i = 0; i < n; i++) {
    const len = buf.readUInt16LE(p + 28), extra = buf.readUInt16LE(p + 30), comment = buf.readUInt16LE(p + 32)
    names.push(buf.subarray(p + 46, p + 46 + len).toString("utf8"))
    p += 46 + len + extra + comment
  }
  return names
}

test("a file downloads, and the workspace exports as a zip with its folders", async () => {
  const { page, close } = await open()
  try {
    await openFile(page, "data/people.ttl")
    const [file] = await Promise.all([page.waitForEvent("download"), page.getByRole("button", { name: "Download File" }).click()])
    assert.equal(file.suggestedFilename(), "people.ttl")
    assert.equal(fs.readFileSync(await file.path(), "utf8"), await text(page, "data/people.ttl"))
    const [zip] = await Promise.all([page.waitForEvent("download"), page.getByRole("button", { name: "Export Workspace as Zip" }).click()])
    assert.match(zip.suggestedFilename(), /\.zip$/)
    const names = zipNames(fs.readFileSync(await zip.path()))
    for (const p of ["ontology/core.ttl", "shapes/person.ttl", "data/people.ttl", "queries/people.rq"]) assert.ok(names.includes(p), names.join(", "))
  } finally {
    await close()
  }
})

test("the workspace is kept in the browser across a reload", async () => {
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
  try {
    const first = await open({ context })
    await openFile(first.page, "data/people.ttl")
    await at(first.page, "id:bob", 0)
    await first.page.keyboard.type("# kept\n")
    await settled(first.page)
    await saved(first.page)
    await first.page.close()
    const second = await open({ context })
    assert.match(await text(second.page, "data/people.ttl"), /# kept\nid:bob/)
  } finally {
    await context.close()
  }
})

test("the labels toggle shows label hints in the editor", async () => {
  const { page, close } = await open()
  try {
    await openFile(page, "data/people.ttl")
    const hints = () => page.evaluate(() => document.querySelectorAll(".monaco-editor [class*='dyn-rule'], .monaco-editor .inlay-hint, .monaco-editor [class*='inlay']").length)
    const off = await hints()
    await page.getByRole("button", { name: /Labels/ }).click()
    await page.waitForFunction((off) => document.querySelectorAll(".monaco-editor [class*='dyn-rule'], .monaco-editor .inlay-hint, .monaco-editor [class*='inlay']").length > off, off)
  } finally {
    await close()
  }
})

// --- batch 1: parity -----------------------------------------------------------

test("Go to File finds symbols across the workspace with '#' and in the file with '@'", async () => {
  const { page, close } = await open()
  try {
    await page.keyboard.press("ControlOrMeta+p")
    await page.locator("#quick-input").fill("#worksFor")
    await page.locator(".quick-item", { hasText: "ex:worksFor" }).first().waitFor()
    await page.keyboard.press("Enter")
    await page.getByRole("tab", { name: "core.ttl" }).waitFor()
    const line = await page.evaluate(() => window.monaco.editor.getEditors()[0].getPosition().lineNumber)
    assert.equal(line, (await text(page, "ontology/core.ttl")).split("\n").findIndex((l) => l.startsWith("ex:worksFor")) + 1)
    await page.keyboard.press("ControlOrMeta+p")
    await page.locator("#quick-input").fill("@Organisation")
    await page.locator(".quick-item", { hasText: "ex:Organisation" }).first().waitFor()
    await page.keyboard.press("Enter")
    // Picking runs after the symbols arrive: wait for the cursor to land.
    const want = (await text(page, "ontology/core.ttl")).split("\n").findIndex((l) => l.startsWith("ex:Organisation")) + 1
    await page.waitForFunction((want) => window.monaco.editor.getEditors()[0].getPosition().lineNumber === want, want, { timeout: 5000 })
  } finally {
    await close()
  }
})

test("the Outline follows an edit of its document", async () => {
  const { page, close } = await open()
  try {
    await page.evaluate(() => {
      const post = Worker.prototype.postMessage
      // Monaco's sticky scroll asks for the same symbols independently.
      window.monaco.editor.getEditors()[0].updateOptions({ stickyScroll: { enabled: false } })
      window.symbolRequests = 0
      Worker.prototype.postMessage = function (m, ...rest) {
        if (m?.method === "textDocument/documentSymbol") window.symbolRequests++
        return post.call(this, m, ...rest)
      }
      window.monaco.editor.getEditors()[0].getModel().setValue("<urn:old> <urn:p> <urn:o> .")
    })
    await page.locator("#act-outline").click()
    const rows = page.locator("#outline [data-line]")
    await rows.filter({ hasText: "<urn:old>" }).waitFor()
    const calls = () => page.evaluate(() => window.symbolRequests)
    const start = await calls()
    await page.evaluate(() => {
      const ed = window.monaco.editor.getEditors()[0]
      ed.getModel().setValue("\n<urn:new> <urn:p> <urn:o> .")
      ed.focus()
    })
    const comment = "#1234567890123456789"
    await page.keyboard.type(comment)
    assert.equal(await calls(), start)
    await settled(page)
    await page.waitForTimeout(800)
    assert.deepEqual(await rows.allTextContents(), ["<urn:new>"])
    assert.equal(await calls(), start + 1)
    await rows.first().click()
    assert.equal(await page.evaluate(() => window.monaco.editor.getEditors()[0].getPosition().lineNumber), 2)
    await page.locator("#act-explorer").click()
    const hidden = await calls()
    await at(page, comment, 0)
    await page.keyboard.type(comment)
    await page.waitForTimeout(800)
    assert.equal(await calls(), hidden)
  } finally {
    await close()
  }
})

test("edits travel as ranges and the server keeps the same text", async () => {
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
  // Record what the page sends the language server worker.
  await context.addInitScript(() => {
    window.__sent = []
    const post = Worker.prototype.postMessage
    Worker.prototype.postMessage = function (m, ...rest) {
      if (m?.method === "textDocument/didChange") window.__sent.push(m.params)
      return post.call(this, m, ...rest)
    }
  })
  const { page, close } = await open({ context })
  try {
    await openFile(page, "data/people.ttl")
    await at(page, "id:bob", 0)
    await page.keyboard.type("id:x ex:name . ")
    await settled(page)
    const sent = await page.evaluate(() => window.__sent)
    assert.ok(sent.length > 0 && sent.every((p) => p.contentChanges.every((c) => c.range)), JSON.stringify(sent[0]))
    // The server's text is the editor's: the new error sits where it was typed.
    const uri = "file:///work/data/people.ttl"
    const line = (await text(page, "data/people.ttl")).split("\n").findIndex((l) => l.startsWith("id:x")) + 1
    const errors = await page.evaluate((uri) => window.monaco.editor.getModelMarkers({ resource: window.monaco.Uri.parse(uri) }).filter((m) => m.severity === 8).map((m) => m.startLineNumber), uri)
    assert.ok(errors.includes(line), `errors on ${errors}, typed on ${line}`)
  } finally {
    await close()
  }
})

test("a language server worker that dies is started again with every file of the workspace as it is now", async () => {
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
  // The language server's worker, and the documents it was opened with.
  await context.addInitScript(() => {
    const post = Worker.prototype.postMessage
    Worker.prototype.postMessage = function (m, ...rest) {
      if (m?.kind === "initialize") window.__lsp = { worker: this, opened: [] }
      if (m?.method === "textDocument/didOpen") window.__lsp.opened.push(m.params.textDocument)
      return post.call(this, m, ...rest)
    }
  })
  const { page, close } = await open({ context })
  try {
    // A file typed in, with an undo; one made, renamed and given \r\n lines; one deleted.
    await openFile(page, "data/people.ttl")
    await at(page, "id:bob", 0)
    await page.keyboard.type("id:x ex:name . ")
    await at(page, "id:x", 0, "undo")
    await at(page, "id:bob", 0)
    await page.keyboard.type("id:y ex:name . ")
    await page.getByRole("button", { name: "New File" }).click()
    const name = page.locator(".tree-input")
    await name.fill("extra.ttl")
    await name.press("Enter")
    await item(page, "data/extra.ttl").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Rename" }).click()
    await name.fill("renamed.ttl")
    await name.press("Enter")
    await item(page, "data/renamed.ttl").waitFor()
    const uri = "file:///work/data/renamed.ttl"
    await page.evaluate((uri) => window.monaco.editor.getModel(window.monaco.Uri.parse(uri)).setValue("@prefix ex: <http://example.org/> .\r\nex:a ex:b ex:c .\r\n"), uri)
    await item(page, "data/hr.nq").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Delete" }).click()
    await page.waitForFunction(() => !document.querySelector('[data-path="data/hr.nq"]'))
    await settled(page)

    await page.evaluate(() => {
      const { worker } = window.__lsp
      worker.onerror({ message: "boom", preventDefault() {} })
      if (window.__lsp.worker === worker) throw new Error("no new worker")
    })
    await page.getByText("restarted with your files").waitFor()
    await settled(page)
    const [opened, files] = await page.evaluate(() => [
      window.__lsp.opened,
      window.monaco.editor.getModels().filter((m) => m.uri.scheme === "file").map((m) => ({ uri: m.uri.toString(), languageId: m.getLanguageId(), version: m.getVersionId(), text: m.getValue() })),
    ])
    const byUri = (a, b) => (a.uri < b.uri ? -1 : 1)
    assert.deepEqual(opened.sort(byUri), files.sort(byUri))
    const uris = opened.map((d) => d.uri)
    assert.ok(uris.includes(uri) && !uris.includes("file:///work/data/extra.ttl") && !uris.includes("file:///work/data/hr.nq"), uris.join(" "))
    assert.match(opened.find((d) => d.uri === uri).text, /\r\n/)
    assert.match(opened.find((d) => d.uri === "file:///work/data/people.ttl").text, /id:y ex:name \. /)
    // The new worker takes the next edit: its error is where it was made.
    await page.evaluate((uri) => {
      const m = window.monaco.editor.getModel(window.monaco.Uri.parse(uri))
      m.pushEditOperations([], [{ range: new window.monaco.Range(3, 1, 3, 1), text: "ex:x ex:y ." }], () => null)
    }, uri)
    await page.waitForFunction((uri) => window.monaco.editor.getModelMarkers({ resource: window.monaco.Uri.parse(uri) }).some((m) => m.severity === 8 && m.startLineNumber === 3), uri)
  } finally {
    await close()
  }
})

test("dragging a file onto a folder moves it, with its tab and text", async () => {
  const { page, close } = await open()
  try {
    await openFile(page, "data/hr.nq")
    const before = await text(page, "data/hr.nq")
    await item(page, "data/hr.nq").dragTo(item(page, "queries"))
    await item(page, "queries/hr.nq").waitFor()
    assert.equal(await item(page, "data/hr.nq").count(), 0)
    assert.equal(await text(page, "queries/hr.nq"), before)
    await page.getByRole("tab", { name: "hr.nq" }).waitFor()
    // A folder moves with everything in it.
    await item(page, "shapes").dragTo(item(page, "ontology"))
    await item(page, "ontology/shapes/person.ttl").waitFor()
    await settled(page)
    assert.ok(Number(await page.locator("#status-shacl").textContent()) >= 2)
  } finally {
    await close()
  }
})

test("Copy Path and Copy Relative Path", async () => {
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
  // What the page copies, recorded the same way in every browser.
  await context.addInitScript(() => {
    window.__copied = []
    Object.defineProperty(navigator, "clipboard", { value: { writeText: async (t) => void window.__copied.push(t) } })
  })
  try {
    const { page } = await open({ context })
    await item(page, "data/people.ttl").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Copy Relative Path" }).click()
    await item(page, "data/people.ttl").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Copy Path", exact: true }).click()
    await page.waitForFunction(() => window.__copied.length === 2)
    assert.deepEqual(await page.evaluate(() => window.__copied), ["data/people.ttl", "file:///work/data/people.ttl"])
  } finally {
    await context.close()
  }
})

test("a file's problems fold in the Problems panel", async () => {
  const { page, close } = await open()
  try {
    const header = page.locator(".problem-file", { hasText: "data/people.ttl" })
    const rows = page.locator('.problem[data-file="data/people.ttl"]')
    assert.ok((await rows.count()) > 0)
    await header.click()
    assert.equal(await rows.count(), 0)
    assert.equal(await header.getAttribute("aria-expanded"), "false")
    await header.click()
    assert.ok((await rows.count()) > 0)
  } finally {
    await close()
  }
})

// --- batch 2: saving files opened in place, split editor ---------------------------

// Opening a folder in place needs showDirectoryPicker, which only Chromium
// browsers have; the page hides the button elsewhere.
const inPlace = { skip: BROWSER !== "chrome" && "no showDirectoryPicker in this browser" }

// A context whose folder picker answers with a folder of the browser's
// private file system (OPFS), which behaves like a disk folder, seeded with
// `files` ({ "a.ttl": text, "sub/b.ttl": text }), named `name`.
async function inPlaceContext(files, name = "proj") {
  const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
  await context.addInitScript((name) => {
    window.showDirectoryPicker = async () => (await navigator.storage.getDirectory()).getDirectoryHandle(name, { create: true })
  }, name)
  const seed = await context.newPage()
  await seed.goto(origin + "/index.html")
  await seed.evaluate(async ([files, name]) => {
    const root = await (await navigator.storage.getDirectory()).getDirectoryHandle(name, { create: true })
    for (const [p, text] of Object.entries(files)) {
      const parts = p.split("/")
      let dir = root
      for (const d of parts.slice(0, -1)) dir = await dir.getDirectoryHandle(d, { create: true })
      const w = await (await dir.getFileHandle(parts.at(-1), { create: true })).createWritable()
      await w.write(text)
      await w.close()
    }
  }, [files, name])
  await seed.close()
  return context
}
// The text of `p` in the disk folder `name`; null when it is not there.
const disk = (page, p, name = "proj") =>
  page.evaluate(
    async ([p, name]) => {
      try {
        let dir = await (await navigator.storage.getDirectory()).getDirectoryHandle(name)
        const parts = p.split("/")
        for (const d of parts.slice(0, -1)) dir = await dir.getDirectoryHandle(d)
        return (await (await dir.getFileHandle(parts.at(-1))).getFile()).text()
      } catch (e) {
        if (e.name === "NotFoundError") return null
        throw e
      }
    },
    [p, name]
  )
// Run an editor command (an action id) in the first editor.
const run = (page, id) =>
  page.evaluate((id) => {
    const ed = window.monaco.editor.getEditors()[0]
    ed.focus()
    ed.trigger("test", id, {})
  }, id)
const A = "@prefix ex: <https://e.org/> .\n\nex:a ex:b ex:c .\n"
const B = "@prefix ex: <https://e.org/> .\n\nex:d ex:e ex:f .\n"

test("a folder opened in place: unsaved marks, Ctrl+S saves to disk, Revert reads it back", inPlace, async () => {
  const context = await inPlaceContext({ "a.ttl": A, "sub/b.ttl": B })
  try {
    const { page } = await open({ context })
    await page.getByRole("button", { name: "Open Folder in Place" }).click()
    await item(page, "proj/sub/b.ttl").waitFor()
    await openFile(page, "proj/a.ttl")
    const tab = page.locator('.tab[data-path="proj/a.ttl"]')
    assert.equal(await tab.getAttribute("class"), "tab")
    await at(page, "ex:a", 0)
    await page.keyboard.type("# edited\n")
    await page.waitForFunction(() => document.querySelector('.tab[data-path="proj/a.ttl"]')?.classList.contains("dirty"))
    await page.keyboard.press("ControlOrMeta+s")
    await page.waitForFunction(() => !document.querySelector('.tab[data-path="proj/a.ttl"]').classList.contains("dirty"))
    assert.equal(await disk(page, "a.ttl"), "@prefix ex: <https://e.org/> .\n\n# edited\nex:a ex:b ex:c .\n")
    await page.keyboard.type("more ")
    await page.waitForFunction(() => document.querySelector('.tab[data-path="proj/a.ttl"]')?.classList.contains("dirty"))
    await run(page, "file.revert")
    await page.waitForFunction(() => !window.monaco.editor.getModel(window.monaco.Uri.parse("file:///work/proj/a.ttl")).getValue().includes("more"))
    assert.equal(await text(page, "proj/a.ttl"), await disk(page, "a.ttl"))
    await page.waitForFunction(() => !document.querySelector('.tab[data-path="proj/a.ttl"]').classList.contains("dirty"))
  } finally {
    await context.close()
  }
})

test("opening the same folder again keeps unsaved edits, also after a reload", inPlace, async () => {
  const context = await inPlaceContext({ "a.ttl": A, "b.ttl": A, "c.ttl": A })
  try {
    const { page } = await open({ context })
    const picker = page.getByRole("button", { name: "Open Folder in Place" })
    await picker.click()
    for (const file of ["a.ttl", "c.ttl"]) {
      await openFile(page, "proj/" + file)
      await at(page, "@prefix", 0)
      await page.keyboard.type("# unsaved\n")
    }
    await saved(page)
    await page.evaluate(async (text) => {
      const dir = await window.showDirectoryPicker()
      for (const file of ["b.ttl", "c.ttl", "new.ttl"]) {
        const writer = await (await dir.getFileHandle(file, { create: true })).createWritable()
        await writer.write(text)
        await writer.close()
      }
    }, B)
    await picker.click()
    await item(page, "proj/new.ttl").waitFor()
    assert.equal(await text(page, "proj/a.ttl"), "# unsaved\n" + A)
    assert.equal(await page.locator('.tab[data-path="proj/a.ttl"]').getAttribute("class"), "tab dirty")
    assert.equal(await text(page, "proj/b.ttl"), B)
    assert.equal(await text(page, "proj/c.ttl"), "# unsaved\n" + A)
    assert.match(await page.locator("#toast").innerText(), /2 kept with unsaved changes.*1 changed on disk/)
    await openFile(page, "proj/c.ttl")
    await at(page, "ex:a", 0)
    await page.keyboard.press("ControlOrMeta+s")
    const dialog = page.getByRole("dialog")
    await dialog.getByText("c.ttl changed on disk since it was opened").waitFor()
    await dialog.getByRole("button", { name: "Cancel" }).click()
    assert.equal(await disk(page, "c.ttl"), B)
    await saved(page)
    await page.reload()
    await page.locator("body[data-ready=true]").waitFor()
    assert.equal(await text(page, "proj/a.ttl"), "# unsaved\n" + A)
  } finally {
    await context.close()
  }
})

test("a file changed on disk outside the editor is not overwritten by Ctrl+S until Overwrite; nor is a new file another program made", inPlace, async () => {
  const context = await inPlaceContext({ "a.ttl": A })
  try {
    const { page } = await open({ context })
    await page.getByRole("button", { name: "Open Folder in Place" }).click()
    await openFile(page, "proj/a.ttl")
    await at(page, "ex:a", 0)
    await page.keyboard.type("# mine\n")
    // Another program writes the file.
    const theirs = "# theirs\n" + A
    await page.evaluate(async (t) => {
      const root = await (await navigator.storage.getDirectory()).getDirectoryHandle("proj")
      const w = await (await root.getFileHandle("a.ttl")).createWritable()
      await w.write(t)
      await w.close()
    }, theirs)
    const dialog = page.getByRole("dialog")
    await page.keyboard.press("ControlOrMeta+s")
    await dialog.getByText("a.ttl changed on disk since it was opened").waitFor()
    await dialog.getByRole("button", { name: "Cancel" }).click()
    assert.equal(await disk(page, "a.ttl"), theirs)
    assert.equal(await page.locator('.tab[data-path="proj/a.ttl"]').getAttribute("class"), "tab dirty")
    // Compare shows the text on disk now against the editor's.
    await page.keyboard.press("ControlOrMeta+s")
    await dialog.getByRole("button", { name: "Compare" }).click()
    await page.getByRole("region", { name: "Diff" }).waitFor()
    assert.equal(await page.evaluate(() => window.monaco.editor.getDiffEditors()[0].getModel().original.getValue()), theirs)
    await page.getByRole("button", { name: "Close Diff" }).click()
    assert.equal(await disk(page, "a.ttl"), theirs)
    // Overwrite writes the editor's text.
    await page.keyboard.press("ControlOrMeta+s")
    await dialog.getByRole("button", { name: "Overwrite" }).click()
    await page.locator("#toast", { hasText: "Saved proj/a.ttl to disk" }).waitFor()
    assert.equal(await disk(page, "a.ttl"), "@prefix ex: <https://e.org/> .\n\n# mine\nex:a ex:b ex:c .\n")

    // A new file whose path another program took meanwhile.
    await item(page, "proj").click()
    await page.getByRole("button", { name: "New File" }).click()
    await page.locator(".tree-input").fill("n.ttl")
    await page.locator(".tree-input").press("Enter")
    await page.getByRole("tab", { name: "n.ttl" }).waitFor()
    await page.keyboard.type("# new\n")
    await page.evaluate(async () => {
      const root = await (await navigator.storage.getDirectory()).getDirectoryHandle("proj")
      const w = await (await root.getFileHandle("n.ttl", { create: true })).createWritable()
      await w.write("# made elsewhere\n")
      await w.close()
    })
    await page.keyboard.press("ControlOrMeta+s")
    await dialog.getByText("n.ttl already exists on disk").waitFor()
    await dialog.getByRole("button", { name: "Cancel" }).click()
    assert.equal(await disk(page, "n.ttl"), "# made elsewhere\n")
  } finally {
    await context.close()
  }
})

test("Save All writes every unsaved file, and a new file in the folder is created on disk", inPlace, async () => {
  const context = await inPlaceContext({ "a.ttl": A, "sub/b.ttl": B })
  try {
    const { page } = await open({ context })
    await page.getByRole("button", { name: "Open Folder in Place" }).click()
    await item(page, "proj/sub/b.ttl").waitFor()
    for (const [p, anchor] of [["proj/a.ttl", "ex:a"], ["proj/sub/b.ttl", "ex:d"]]) {
      await openFile(page, p)
      await at(page, anchor, 0)
      await page.keyboard.type("# x\n")
    }
    await item(page, "proj/sub").click()
    await page.getByRole("button", { name: "New File" }).click()
    await page.locator(".tree-input").fill("c.ttl")
    await page.locator(".tree-input").press("Enter")
    await page.getByRole("tab", { name: "c.ttl" }).waitFor()
    await page.keyboard.type("@prefix ex: <https://e.org/> .\n")
    await run(page, "file.saveAll")
    await page.waitForFunction(() => !document.querySelector(".tab.dirty"))
    assert.match(await disk(page, "a.ttl"), /^# x\n/m)
    assert.match(await disk(page, "sub/b.ttl"), /^# x\n/m)
    assert.equal(await disk(page, "sub/c.ttl"), "@prefix ex: <https://e.org/> .\n")
  } finally {
    await context.close()
  }
})

test("a linked folder moved into another keeps saving to its own disk folder", inPlace, async () => {
  const context = await inPlaceContext({ "a.ttl": A }, "outer")
  try {
    const { page } = await open({ context })
    const picker = page.getByRole("button", { name: "Open Folder in Place" })
    await picker.click()
    await item(page, "outer/a.ttl").waitFor()
    await page.evaluate(async (text) => {
      const inner = await (await navigator.storage.getDirectory()).getDirectoryHandle("inner", { create: true })
      const writer = await (await inner.getFileHandle("a.ttl", { create: true })).createWritable()
      await writer.write(text)
      await writer.close()
      window.showDirectoryPicker = async () => inner
    }, B)
    await picker.click()
    await item(page, "inner").dragTo(item(page, "outer"))
    for (const marker of ["# moved", "# reloaded"]) {
      for (const [dir, root] of [["outer/inner", "inner"], ["outer", "outer"]]) {
        const path = dir + "/a.ttl"
        const before = await disk(page, "a.ttl", root)
        await item(page, path).click()
        await at(page, before, 0)
        await page.keyboard.type(marker + "\n")
        await page.keyboard.press("ControlOrMeta+s")
        const toast = page.locator("#toast", { hasText: `Saved ${path} to disk` })
        const dialog = page.getByRole("dialog")
        await toast.or(dialog).waitFor()
        assert.deepEqual(await dialog.allInnerTexts(), [])
        assert.equal(await disk(page, "a.ttl", root), marker + "\n" + before)
      }
      assert.equal(await disk(page, "inner/a.ttl", "outer"), null)
      if (marker === "# moved") {
        await saved(page)
        await page.reload()
        await page.locator("body[data-ready=true]").waitFor()
      }
    }
  } finally {
    await context.close()
  }
})

test("a folder opened in place keeps saving to its disk folder after a rename; deleting it unlinks it", inPlace, async () => {
  const context = await inPlaceContext({ "a.ttl": A })
  try {
    const { page } = await open({ context })
    await page.getByRole("button", { name: "Open Folder in Place" }).click()
    await item(page, "proj/a.ttl").waitFor()
    // From the menu: a click on the folder would fold it, and a rename keeps
    // it folded, so renamed/a.ttl would show only if a re-render opened it.
    await item(page, "proj").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Rename" }).click()
    const name = page.locator(".tree-input")
    await name.fill("renamed")
    await name.press("Enter")
    await openFile(page, "renamed/a.ttl")
    await at(page, "ex:a", 0)
    await page.keyboard.type("# moved\n")
    await page.keyboard.press("ControlOrMeta+s")
    await page.locator("#toast", { hasText: "Saved renamed/a.ttl to disk" }).waitFor()
    assert.match(await disk(page, "a.ttl"), /# moved\nex:a/)
    // Deleted, the folder is unlinked: opening it again takes its own name back.
    await item(page, "renamed").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Delete" }).click()
    await item(page, "renamed").waitFor({ state: "detached" })
    await page.getByRole("button", { name: "Open Folder in Place" }).click()
    await item(page, "proj/a.ttl").waitFor()
  } finally {
    await context.close()
  }
})

test("closing an unsaved tab asks: Cancel keeps it, Don't Save drops the edit, Save writes it", inPlace, async () => {
  const context = await inPlaceContext({ "a.ttl": A })
  try {
    const { page } = await open({ context })
    await page.getByRole("button", { name: "Open Folder in Place" }).click()
    await openFile(page, "proj/a.ttl")
    const edit = async () => {
      await at(page, "ex:a", 0)
      await page.keyboard.type("# e\n")
      await page.waitForFunction(() => document.querySelector('.tab[data-path="proj/a.ttl"]')?.classList.contains("dirty"))
    }
    const close = () => page.locator('.tab[data-path="proj/a.ttl"] [data-close]').click()
    const dialog = page.getByRole("dialog")
    await edit()
    await close()
    await dialog.getByText(/Do you want to save the changes you made to a\.ttl\?/).waitFor()
    // Escape cancels, and the focus goes back to the editor.
    await page.keyboard.press("Escape")
    await dialog.waitFor({ state: "hidden" })
    assert.equal(await page.locator('.tab[data-path="proj/a.ttl"]').count(), 1)
    assert.equal(await focusIs(page), "editor 0")
    await close()
    await dialog.getByRole("button", { name: "Cancel" }).click()
    assert.equal(await page.locator('.tab[data-path="proj/a.ttl"]').count(), 1)
    await close()
    await dialog.getByRole("button", { name: "Don't Save" }).click()
    await page.waitForFunction(() => !document.querySelector('.tab[data-path="proj/a.ttl"]'))
    assert.equal(await text(page, "proj/a.ttl"), A)
    assert.equal(await disk(page, "a.ttl"), A)
    await openFile(page, "proj/a.ttl")
    await edit()
    await close()
    await dialog.getByRole("button", { name: "Save", exact: true }).click()
    await page.waitForFunction(() => !document.querySelector('.tab[data-path="proj/a.ttl"]'))
    assert.equal(await disk(page, "a.ttl"), "@prefix ex: <https://e.org/> .\n\n# e\nex:a ex:b ex:c .\n")
  } finally {
    await context.close()
  }
})

test("a folder opened in place stays linked after a reload", inPlace, async () => {
  const context = await inPlaceContext({ "a.ttl": A })
  try {
    const first = await open({ context })
    await first.page.getByRole("button", { name: "Open Folder in Place" }).click()
    await item(first.page, "proj/a.ttl").waitFor()
    await saved(first.page)
    await first.page.close()
    const { page } = await open({ context })
    await openFile(page, "proj/a.ttl")
    await at(page, "ex:a", 0)
    await page.keyboard.type("# after reload\n")
    await page.keyboard.press("ControlOrMeta+s")
    await page.waitForFunction(() => !document.querySelector('.tab[data-path="proj/a.ttl"]').classList.contains("dirty"))
    assert.match(await disk(page, "a.ttl"), /# after reload/)
  } finally {
    await context.close()
  }
})

test("undoing back to the text on disk makes a file clean again", inPlace, async () => {
  const context = await inPlaceContext({ "a.ttl": A })
  try {
    const { page } = await open({ context })
    await page.getByRole("button", { name: "Open Folder in Place" }).click()
    await openFile(page, "proj/a.ttl")
    const isDirty = () => page.evaluate(() => document.querySelector('.tab[data-path="proj/a.ttl"]').classList.contains("dirty"))
    await at(page, "ex:a", 0)
    await page.keyboard.type("x")
    await page.waitForFunction(() => document.querySelector('.tab[data-path="proj/a.ttl"]').classList.contains("dirty"))
    await page.keyboard.press("ControlOrMeta+z")
    await page.waitForFunction(() => !document.querySelector('.tab[data-path="proj/a.ttl"]').classList.contains("dirty"))
    assert.equal(await text(page, "proj/a.ttl"), A)
    // Redo, save, undo: the text on disk is now the redone one.
    await page.keyboard.press("ControlOrMeta+Shift+z")
    await page.waitForFunction(() => document.querySelector('.tab[data-path="proj/a.ttl"]').classList.contains("dirty"))
    await page.keyboard.press("ControlOrMeta+s")
    await page.waitForFunction(() => !document.querySelector('.tab[data-path="proj/a.ttl"]').classList.contains("dirty"))
    await page.keyboard.press("ControlOrMeta+z")
    await page.waitForFunction(() => document.querySelector('.tab[data-path="proj/a.ttl"]').classList.contains("dirty"))
    assert.equal(await isDirty(), true)
  } finally {
    await context.close()
  }
})

test("a disk folder named like a folder of the browser gets its own name; the browser's files stay in the browser", inPlace, async () => {
  const context = await inPlaceContext({ "x.ttl": A }, "data")
  try {
    const { page } = await open({ context })
    await item(page, "data/graphs.trig").waitFor()
    await page.getByRole("button", { name: "Open Folder in Place" }).click()
    await item(page, "data (2)/x.ttl").waitFor()
    await openFile(page, "data/graphs.trig")
    await at(page, "@prefix", 0)
    await page.keyboard.type("# mine\n")
    await page.keyboard.press("ControlOrMeta+s")
    await page.locator("#toast", { hasText: "Kept in this browser" }).waitFor()
    assert.equal(await page.locator('.tab[data-path="data/graphs.trig"]').getAttribute("class"), "tab")
    assert.equal(await disk(page, "graphs.trig", "data"), null)
    // The disk folder's own files still save to it.
    await openFile(page, "data (2)/x.ttl")
    await at(page, "ex:a", 0)
    await page.keyboard.type("# disk\n")
    await page.locator(".tab.dirty").waitFor()
    await page.keyboard.press("ControlOrMeta+s")
    await page.waitForFunction(() => !document.querySelector(".tab.dirty"))
    assert.match(await disk(page, "x.ttl", "data"), /# disk\nex:a/)
  } finally {
    await context.close()
  }
})

test("resetting the workspace unlinks folders opened in place, also after a reload", inPlace, async () => {
  const context = await inPlaceContext({ "x.ttl": A }, "data")
  try {
    const first = await open({ context })
    let page = first.page
    await run(page, "workspace.clear")
    await page.waitForFunction(() => !document.querySelector("[role=treeitem]"))
    await page.getByRole("button", { name: "Open Folder in Place" }).click()
    await item(page, "data/x.ttl").waitFor()
    await run(page, "workspace.sample")
    await item(page, "data/graphs.trig").waitFor()
    const edit = async () => {
      await openFile(page, "data/graphs.trig")
      await at(page, "@prefix", 0)
      await page.keyboard.type("# mine\n")
      await page.keyboard.press("ControlOrMeta+s")
      await page.locator("#toast", { hasText: "Kept in this browser" }).waitFor()
      assert.equal(await page.locator('.tab[data-path="data/graphs.trig"]').getAttribute("class"), "tab")
      assert.equal(await disk(page, "graphs.trig", "data"), null)
    }
    await edit()
    await saved(page)
    await page.close()
    page = (await open({ context })).page
    await edit()
  } finally {
    await context.close()
  }
})

test("renaming a file shown in both groups keeps each group's tabs and active file", async () => {
  const { page, close } = await open()
  try {
    await openFile(page, "data/people.ttl")
    await page.locator('.tab[data-path="start-here.ttl"] [data-close]').dispatchEvent("click")
    await page.waitForFunction(() => !document.querySelector('.tab[data-path="start-here.ttl"]'))
    await page.evaluate(() => window.monaco.editor.getEditors()[0].focus())
    await page.keyboard.press("ControlOrMeta+Backslash")
    await page.locator(".group").nth(1).waitFor()
    await item(page, "ontology/core.ttl").click()
    await page.locator(".group").nth(1).locator('.tab[aria-selected="true"][data-path="ontology/core.ttl"]').waitFor()
    await item(page, "data/people.ttl").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Rename" }).click()
    await page.locator(".tree-input").fill("persons.ttl")
    await page.locator(".tree-input").press("Enter")
    await item(page, "data/persons.ttl").waitFor()
    const groups = () =>
      page.evaluate(() =>
        [...document.querySelectorAll(".group")].map((g) => ({
          tabs: [...g.querySelectorAll(".tab")].map((t) => t.dataset.path),
          active: g.querySelector('.tab[aria-selected="true"]')?.dataset.path,
        }))
      )
    await page.waitForFunction(() => document.querySelectorAll('.tab[data-path="data/persons.ttl"]').length === 2)
    assert.deepEqual(await groups(), [
      { tabs: ["data/persons.ttl"], active: "data/persons.ttl" },
      { tabs: ["data/persons.ttl", "ontology/core.ttl"], active: "ontology/core.ttl" },
    ])
    const models = await page.evaluate(() => window.monaco.editor.getEditors().map((e) => e.getModel()?.uri.path))
    assert.deepEqual(models, ["/work/data/persons.ttl", "/work/ontology/core.ttl"])
  } finally {
    await close()
  }
})

// Where the keyboard focus is: "editor <group>", "tree", or the element.
const focusIs = (page) =>
  page.evaluate(() => {
    const a = document.activeElement
    if (a?.closest(".monaco-editor")) return `editor ${[...document.querySelectorAll(".group")].indexOf(a.closest(".group"))}`
    return a?.id === "tree" ? "tree" : `${a?.tagName}#${a?.id}`
  })

test("Escape gives the focus back: the menu, a name being edited, Settings", async () => {
  const { page, close } = await open()
  try {
    await openFile(page, "data/people.ttl")
    // The explorer's menu and a name being edited go back to the explorer.
    await item(page, "data/people.ttl").click({ button: "right" })
    await page.locator("#menu:not([hidden])").waitFor()
    await page.keyboard.press("Escape")
    await page.locator("#menu").waitFor({ state: "hidden" })
    assert.equal(await focusIs(page), "tree")
    await page.keyboard.press("F2")
    await page.locator(".tree-input").waitFor()
    await page.keyboard.press("Escape")
    await page.locator(".tree-input").waitFor({ state: "detached" })
    assert.equal(await focusIs(page), "tree")
    // Settings goes back to the editor it was opened from, in a split too.
    await page.evaluate(() => window.monaco.editor.getEditors()[0].focus())
    await page.keyboard.press("ControlOrMeta+Backslash")
    await page.locator(".group").nth(1).waitFor()
    await page.evaluate(() => window.monaco.editor.getEditors()[1].focus())
    await page.keyboard.press("ControlOrMeta+Comma")
    await page.getByRole("searchbox", { name: "Search settings" }).waitFor()
    await page.keyboard.press("Escape")
    assert.equal(await focusIs(page), "editor 1")
  } finally {
    await close()
  }
})

test("a first visit shows the note on privacy once; the status bar shows it again", async () => {
  const { page, errors, foreign, close } = await open({ intro: true })
  try {
    const note = page.getByRole("dialog", { name: "Private by design" })
    await note.waitFor()
    await note.getByText("No server ever sees your data").waitFor()
    // The credit links open GitHub and the extension's page in a new tab.
    const links = await note.locator(".intro-foot a").evaluateAll((as) => as.map((a) => [a.textContent, a.href, a.target, a.rel]))
    const gh = "https://github.com/abhishekkundu25/turtle-lsp"
    assert.deepEqual(links, [
      ["turtle-lsp", gh, "_blank", "noopener"],
      ["GitHub", gh, "_blank", "noopener"],
      ["Get it for VS Code", "https://marketplace.visualstudio.com/items?itemName=abhishekkundu25.turtle-language-server", "_blank", "noopener"],
    ])
    assert.equal(await page.locator("#status-version").getAttribute("href"), `${gh}/releases`)
    assert.equal(await page.evaluate(() => document.activeElement.textContent), "Start editing")
    await note.getByRole("button", { name: "Start editing" }).click()
    await note.waitFor({ state: "hidden" })
    assert.equal(await focusIs(page), "editor 0")
    // Not again after a reload.
    await page.reload()
    await page.locator("body[data-ready='true']").waitFor({ timeout: 20_000 })
    assert.equal(await note.isVisible(), false)
    // "Kept in this browser" shows it; Escape closes it, back to the editor.
    await page.locator("#status-storage").click()
    await note.waitFor()
    await page.keyboard.press("Escape")
    await note.waitFor({ state: "hidden" })
    assert.equal(await focusIs(page), "editor 0")
    // "Open my files…" goes straight to the file picker.
    await page.locator("#status-storage").click()
    const chooser = page.waitForEvent("filechooser")
    await note.getByRole("button", { name: "Open my files…" }).click()
    await chooser
    await note.waitFor({ state: "hidden" })
    assert.deepEqual(errors, [])
    assert.deepEqual(foreign, [])
  } finally {
    await close()
  }
})

test("the editor splits into two groups that share each file", async () => {
  const { page, close } = await open()
  try {
    await openFile(page, "data/people.ttl")
    await page.evaluate(() => window.monaco.editor.getEditors()[0].focus())
    await page.keyboard.press("ControlOrMeta+Backslash")
    await page.locator(".group").nth(1).waitFor()
    // The new group's tab is drawn just after the group itself.
    await page.locator('.group .tab[data-path="data/people.ttl"]').nth(1).waitFor()
    assert.equal(await page.locator(".group").count(), 2)
    assert.equal(await page.locator('.group .tab[data-path="data/people.ttl"]').count(), 2)
    // Typing in one group shows in the other: one model per file.
    await page.evaluate(() => {
      const ed = window.monaco.editor.getEditors()[1]
      ed.focus()
      ed.setPosition({ lineNumber: 1, column: 1 })
    })
    await page.keyboard.type("# both\n")
    const editors = await page.evaluate(() => window.monaco.editor.getEditors().map((e) => e.getModel()?.getValue().startsWith("# both")))
    assert.deepEqual(editors, [true, true])
    // Opening a file goes to the focused group; the other keeps its file.
    await item(page, "ontology/core.ttl").click()
    await page.locator(".group").nth(1).locator('.tab[aria-selected="true"][data-path="ontology/core.ttl"]').waitFor()
    assert.equal(await page.locator('.group').nth(0).locator('.tab[aria-selected="true"]').getAttribute("data-path"), "data/people.ttl")
    // Closing a group's last tabs closes the group.
    for (const p of ["ontology/core.ttl", "data/people.ttl"]) await page.locator(".group").nth(1).locator(`.tab[data-path="${p}"] [data-close]`).click()
    await page.waitForFunction(() => document.querySelectorAll(".group").length === 1)
  } finally {
    await close()
  }
})

// --- batch 3: fetching imports, dropping folders --------------------------------------

const IMPORTING = `@prefix owl: <http://www.w3.org/2002/07/owl#> .

<https://e.org/me> a owl:Ontology ;
    owl:imports <https://onto.example.org/core> .
`
async function withImport(page, respond) {
  await page.route("https://onto.example.org/**", respond)
  await page.evaluate((text) => window.monaco.editor.getModel(window.monaco.Uri.parse("file:///work/ontology/labels.ttl")).setValue(text), IMPORTING)
  await openFile(page, "ontology/labels.ttl")
  await page.getByRole("tab", { name: /^Problems/ }).click()
  await page.locator(".problem", { hasText: "is not loaded" }).waitFor()
  await at(page, "<https://onto.example.org/core>", 3, "editor.action.quickFix")
  await page.locator(".action-widget", { hasText: "Fetch https://onto.example.org/core" }).waitFor()
  await page.keyboard.press("Enter")
}

test("the fetch quick fix loads an unresolved import into the workspace", async () => {
  const { page, close } = await open()
  try {
    await withImport(page, (route) =>
      route.fulfill({
        status: 200,
        headers: { "content-type": "text/turtle; charset=utf-8", "access-control-allow-origin": "*" },
        body: "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix c: <https://onto.example.org/core#> .\n\nc:Thing a owl:Class .\n",
      })
    )
    await item(page, "imports/onto.example.org/core.ttl").waitFor()
    assert.match(await text(page, "imports/onto.example.org/core.ttl"), /c:Thing a owl:Class/)
    await settled(page)
    await page.waitForFunction(() => ![...document.querySelectorAll(".problem")].some((p) => p.textContent.includes("is not loaded")))
  } finally {
    await close()
  }
})

async function fetchVocab(page, ext, type, body) {
  const iri = `https://example.org/vocab.${ext}`
  await page.route(iri, (route) => route.fulfill({ headers: { "content-type": type, "access-control-allow-origin": "*" }, body }))
  await page.evaluate((iri) => window.monaco.editor.getEditors()[0].trigger("test", "turtle.fetchImport", iri), iri)
  const path = `imports/example.org/vocab.${ext}`
  await item(page, path).waitFor()
  await settled(page)
  return path
}

const relativeFormats = [["ttl", "text/turtle"], ["trig", "application/trig"]]

test("a fetched import is valid in the syntax of its content type", async () => {
  const { page, close } = await open()
  try {
    const errors = []
    for (const [ext, type] of [...relativeFormats, ["nt", "application/n-triples"], ["nq", "application/n-quads"]]) {
      const path = await fetchVocab(page, ext, type, "<urn:s> <urn:p> <urn:o> .")
      errors.push(...await page.evaluate((path) => {
        const resource = window.monaco.Uri.parse("file:///work/" + path)
        return window.monaco.editor.getModelMarkers({ resource }).filter((m) => m.severity === window.monaco.MarkerSeverity.Error).map((m) => m.message)
      }, path))
    }
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("a fetched import keeps the base it was fetched from", async () => {
  const { page, close } = await open()
  try {
    for (const [ext, type] of relativeFormats) await fetchVocab(page, ext, type, "<#Thing> <urn:p> <urn:o> .")
    await openFile(page, "queries/people.rq")
    await page.evaluate(() => window.monaco.editor.getEditors()[0].getModel().setValue("SELECT ?s WHERE { ?s <urn:p> <urn:o> }"))
    await page.getByLabel("Inferred", { exact: true }).selectOption("off")
    await page.getByRole("button", { name: "Run Query" }).click()
    await page.locator(".qtable").waitFor()
    assert.deepEqual((await page.locator(".qtable td").allTextContents()).sort(), ["<https://example.org/vocab.trig#Thing>", "<https://example.org/vocab.ttl#Thing>"])
  } finally {
    await close()
  }
})

test("a fetch that fails or returns another format says why and adds nothing", async () => {
  for (const [respond, why] of [
    [(route) => route.fulfill({ status: 404, headers: { "access-control-allow-origin": "*" }, body: "" }), /HTTP 404/],
    [(route) => route.fulfill({ status: 200, headers: { "content-type": "application/rdf+xml", "access-control-allow-origin": "*" }, body: "<rdf:RDF/>" }), /application\/rdf\+xml/],
    [(route) => route.abort(), /does not allow|offline/],
  ]) {
    const { page, close } = await open()
    try {
      await withImport(page, respond)
      await page.locator("#toast", { hasText: why }).waitFor()
      assert.equal(await page.locator('[role=treeitem][data-path^="imports"]').count(), 0)
    } finally {
      await close()
    }
  }
})

test("a folder dropped from the desktop lands in the folder under the pointer, structure kept", async () => {
  const { page, errors, close } = await open()
  try {
    // A folder as the browser hands it over (FileSystemEntry API).
    await page.evaluate(() => {
      const file = (name, text, fullPath) => ({ isFile: true, isDirectory: false, name, fullPath, file: (ok) => ok(new File([text], name)) })
      const dir = (name, fullPath, children) => ({
        isFile: false,
        isDirectory: true,
        name,
        fullPath,
        createReader: () => {
          let done = false
          return { readEntries: (ok) => (ok(done ? [] : children), (done = true)) }
        },
      })
      const model = dir("model", "/model", [
        file("a.ttl", "@prefix ex: <https://e.org/> .\nex:a ex:b ex:c .\n", "/model/a.ttl"),
        file("readme.md", "# no\n", "/model/readme.md"),
        dir("shapes", "/model/shapes", [file("b.ttl", "@prefix ex: <https://e.org/> .\nex:d ex:e ex:f .\n", "/model/shapes/b.ttl")]),
      ])
      const drop = new Event("drop", { bubbles: true, cancelable: true })
      Object.defineProperty(drop, "dataTransfer", { value: { getData: () => "", items: [{ webkitGetAsEntry: () => model }], files: [] } })
      document.querySelector('[role=treeitem][data-path="data"]').dispatchEvent(drop)
    })
    await item(page, "data/model/shapes/b.ttl").waitFor()
    await item(page, "data/model/a.ttl").waitFor()
    assert.equal(await item(page, "data/model/readme.md").count(), 0)
    await page.locator("#toast", { hasText: "1 skipped" }).waitFor()
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})
