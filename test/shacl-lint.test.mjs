// SHACL shape lint: one snippet per rule, each with exactly the expected
// `shacl-*` diagnostic at the expected range. The workspace is
// test/fixtures/shacl (vocab.ttl describes the classes, datatype and shapes
// the snippets refer to, and is itself clean).
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import path from "node:path"
import { startServer, uriOf, fixtures, tempDir } from "./lsp-client.mjs"

const dir = path.join(fixtures, "shacl")
const H = `@prefix ex: <http://example.com/shop/> .
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
`

let s
before(async () => {
  s = await startServer({ cwd: dir })
  // Requests wait for the initial index; after this, diagnostics see it.
  await s.request("workspace/symbol", { query: "" })
})
after(async () => {
  await s?.stop()
})

let n = 0
async function shaclDiagnostics(body, server = s, at = dir) {
  const uri = uriOf(path.join(at, `__snippet_${n++}.ttl`))
  server.open(uri, H + body)
  const diags = (await server.diagnosticsFor(uri)).filter((d) => String(d.code).startsWith("shacl-"))
  server.close(uri)
  return diags
}

// The range of `needle` (the `nth` occurrence, 0-based) in H + body; with
// `within`, only that substring of the needle.
function rangeOf(body, needle, nth = 0, within = needle) {
  const text = H + body
  let at = -1
  for (let i = 0; i <= nth; i++) at = text.indexOf(needle, at + 1)
  assert.ok(at >= 0, `no ${needle} in snippet`)
  at += needle.indexOf(within)
  const pos = (off) => {
    const lines = text.slice(0, off).split("\n")
    return { line: lines.length - 1, character: lines.at(-1).length }
  }
  return { start: pos(at), end: pos(at + within.length) }
}

async function expectOne(body, code, severity, needle, nth = 0, within = needle) {
  const diags = await shaclDiagnostics(body)
  assert.deepEqual(
    diags.map((d) => ({ code: d.code, severity: d.severity, range: d.range })),
    [{ code, severity, range: rangeOf(body, needle, nth, within) }],
    JSON.stringify(diags, null, 1)
  )
  return diags[0]
}

const ERROR = 1
const WARNING = 2

test("the fixture vocabulary and its shapes are clean", async () => {
  const diags = await shaclDiagnostics(fs.readFileSync(path.join(dir, "vocab.ttl"), "utf8").replace(/^@prefix.*\n/gm, ""))
  assert.deepEqual(diags, [])
})

test("shacl-missing-path: inline property shape without sh:path", async () => {
  const body = "ex:S1 a sh:NodeShape ;\n    sh:targetClass ex:Product ;\n    sh:property [ sh:minCount 1 ] .\n"
  const d = await expectOne(body, "shacl-missing-path", ERROR, "[")
  assert.match(d.message, /sh:path/)
})

test("shacl-missing-path: typed sh:PropertyShape without sh:path", async () => {
  await expectOne('ex:P2 a sh:PropertyShape ;\n    sh:name "p2" .\n', "shacl-missing-path", ERROR, "ex:P2")
})

// What the shape lint reads of another document: whether it gives a
// property shape its path, and whether it makes an IRI a class. Each is a
// change of that document alone, to a subject it describes already.
for (const [what, code, here, before, edited] of [
  ["a path added in another file clears shacl-missing-path here", "shacl-missing-path", "ex:S a sh:PropertyShape .", "ex:S ex:p ex:o .", "ex:S sh:path ex:o ."],
  ["a path added in another file clears shacl-misplaced here", "shacl-misplaced", "ex:S sh:targetNode ex:x ; sh:minCount 1 .", "ex:S ex:p ex:o .", "ex:S sh:path ex:o ."],
  ["an instance typed in another file clears shacl-unknown-class here", "shacl-unknown-class", "ex:S sh:targetClass ex:C . ex:X a ex:Y .", "ex:i ex:type ex:C .", "ex:i a ex:C ."],
  ["a subclass stated in another file clears shacl-unknown-class here", "shacl-unknown-class", "ex:S sh:targetClass ex:C . ex:X a ex:Y .", "ex:D a rdfs:Class .", "ex:D a rdfs:Class ; rdfs:subClassOf ex:C ."],
]) {
  test(what, async () => {
    const ws = tempDir("turtle-shacl-lint-")
    const srv = await startServer({
      cwd: ws,
      capabilities: { textDocument: { diagnostic: {} }, workspace: { diagnostics: { refreshSupport: true } } },
      initializationOptions: { shacl: { enabled: false }, reasoning: { rules: "off" } },
    })
    try {
      const [a, b] = ["a.ttl", "b.ttl"].map((f) => uriOf(path.join(ws, f)))
      const pull = (previousResultId) => srv.request("textDocument/diagnostic", { textDocument: { uri: a }, previousResultId })
      const codes = (report) => report.items.map((d) => d.code).filter((c) => c.startsWith("shacl-"))
      srv.open(a, H + here)
      srv.open(b, H + before)
      // Until the refreshes of the opens went out.
      await new Promise((r) => setTimeout(r, 700))
      const first = await pull()
      assert.deepEqual(codes(first), [code])
      const from = srv.serverRequests.length
      srv.change(b, H + edited)
      for (let i = 0; i < 80 && srv.serverRequests.length === from; i++) await new Promise((r) => setTimeout(r, 25))
      assert.deepEqual(srv.serverRequests.slice(from).map((r) => r.method), ["workspace/diagnostic/refresh"])
      const again = await pull(first.resultId)
      assert.equal(again.kind, "full")
      assert.deepEqual(codes(again), [])
    } finally {
      await srv.stop()
      fs.rmSync(ws, { recursive: true, force: true })
    }
  })
}

test("a property shape whose path is in another file is not a node shape", async () => {
  // S7-7: the validator reads both files and sees a property shape; the
  // lint called it a node shape and marked its counts.
  const ws = tempDir("turtle-shacl-lint-")
  fs.mkdirSync(path.join(ws, ".git"))
  const a = path.join(ws, "a.ttl")
  fs.writeFileSync(a, H + "ex:PS sh:targetNode ex:x ; sh:minCount 1 ; sh:maxCount 1 .\nex:NS sh:targetNode ex:x ; sh:minCount 1 .\n")
  fs.writeFileSync(path.join(ws, "b.ttl"), H + "ex:PS sh:path ex:name .\n")
  const srv = await startServer({ cwd: ws, initializationOptions: { shacl: { enabled: false }, reasoning: { rules: "off" } } })
  try {
    await srv.request("workspace/symbol", { query: "" })
    srv.open(uriOf(a), fs.readFileSync(a, "utf8"))
    const misplaced = (await srv.diagnosticsFor(uriOf(a))).filter((d) => d.code === "shacl-misplaced")
    // Only the shape with no path anywhere.
    assert.deepEqual(misplaced.map((d) => d.range.start.line), [6], JSON.stringify(misplaced, null, 1))
  } finally {
    await srv.stop()
    fs.rmSync(ws, { recursive: true, force: true })
  }
})

test("shacl-unknown-class: sh:targetClass naming no known class", async () => {
  const body = "ex:S3 a sh:NodeShape ;\n    sh:targetClass ex:Prodcut .\n"
  const d = await expectOne(body, "shacl-unknown-class", WARNING, "ex:Prodcut")
  assert.match(d.message, /ex:Prodcut/)
})

test("shacl-unknown-class: sh:class on a property shape", async () => {
  await expectOne(
    "ex:S4 sh:targetClass ex:Book ;\n    sh:property [ sh:path ex:author ; sh:class ex:Author ] .\n",
    "shacl-unknown-class",
    WARNING,
    "ex:Author"
  )
})

test("shacl-bad-datatype: a class used as sh:datatype", async () => {
  await expectOne(
    "ex:S5 sh:targetClass ex:Book ;\n    sh:property [ sh:path ex:title ; sh:datatype ex:Book ] .\n",
    "shacl-bad-datatype",
    WARNING,
    "ex:Book",
    1
  )
})

test("shacl-bad-datatype: rdfs:Literal is not a datatype", async () => {
  await expectOne(
    "ex:S6 sh:targetClass ex:Book ;\n    sh:property [ sh:path ex:title ; sh:datatype rdfs:Literal ] .\n",
    "shacl-bad-datatype",
    WARNING,
    "rdfs:Literal"
  )
})

test("sh:datatype with a vocabulary class is flagged; with a vocabulary datatype it is not", async () => {
  const foaf = "@prefix foaf: <http://xmlns.com/foaf/0.1/> .\n"
  await expectOne(
    `${foaf}ex:S6b sh:targetClass ex:Book ;\n    sh:property [ sh:path ex:title ; sh:datatype foaf:Person ] .\n`,
    "shacl-bad-datatype",
    WARNING,
    "foaf:Person"
  )
  const geo = "@prefix geo: <http://www.opengis.net/ont/geosparql#> .\n"
  for (const datatype of ["geo:wktLiteral", "rdf:langString", "rdf:PlainLiteral", "owl:real"]) {
    const owl = "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n"
    const body = `${geo}${owl}ex:S6c sh:targetClass ex:Book ;\n    sh:property [ sh:path ex:title ; sh:datatype ${datatype} ] .\n`
    assert.deepEqual(await shaclDiagnostics(body), [], datatype)
  }
})

test("shacl-misplaced: sh:minCount on a node shape", async () => {
  const d = await expectOne(
    "ex:S7 a sh:NodeShape ;\n    sh:targetClass ex:Book ;\n    sh:minCount 1 .\n",
    "shacl-misplaced",
    WARNING,
    "sh:minCount"
  )
  assert.match(d.message, /property shapes/)
})

test("shacl-misplaced: sh:path on a sh:NodeShape", async () => {
  await expectOne("ex:S8 a sh:NodeShape ;\n    sh:path ex:title .\n", "shacl-misplaced", WARNING, "sh:path")
})

test("shacl-dangling-shape: sh:node naming an undescribed shape", async () => {
  await expectOne(
    "ex:S9 sh:targetClass ex:Book ;\n    sh:node ex:MissingShape .\n",
    "shacl-dangling-shape",
    WARNING,
    "ex:MissingShape"
  )
})

test("shacl-dangling-shape: an sh:or member naming an undescribed shape", async () => {
  await expectOne(
    "ex:S10 sh:targetClass ex:Book ;\n    sh:or ( ex:NameShape ex:GoneShape [ sh:datatype xsd:string ] ) .\n",
    "shacl-dangling-shape",
    WARNING,
    "ex:GoneShape"
  )
})

test("shacl-count-conflict: sh:minCount above sh:maxCount", async () => {
  const body = "ex:S11 sh:targetClass ex:Book ;\n    sh:property [ sh:path ex:title ; sh:minCount 2 ; sh:maxCount 1 ] .\n"
  const d = await expectOne(body, "shacl-count-conflict", ERROR, "sh:maxCount 1", 0, "1")
  assert.match(d.message, /sh:maxCount 1 is less than sh:minCount 2/)
})

test("shacl-count-conflict: a negative count", async () => {
  await expectOne(
    "ex:S12 sh:targetClass ex:Book ;\n    sh:property [ sh:path ex:title ; sh:minCount -1 ] .\n",
    "shacl-count-conflict",
    ERROR,
    "-1"
  )
})

test("classes, datatypes and shapes of a namespace the workspace only references stay quiet", async () => {
  const body =
    "@prefix other: <http://example.org/elsewhere/> .\nex:S14 sh:targetClass other:Machine ;\n    sh:node other:MachineShape ;\n    sh:property [ sh:path ex:size ; sh:datatype other:Size ] .\n"
  assert.deepEqual(await shaclDiagnostics(body), [])
})

test("targets and sh:closed on a property shape are allowed", async () => {
  const body = "ex:P13 a sh:PropertyShape ;\n    sh:targetNode ex:book1 ;\n    sh:path ex:title ;\n    sh:closed false .\n"
  assert.deepEqual(await shaclDiagnostics(body), [])
})

test("the project shapes produce no shacl diagnostics", async () => {
  const project = path.join(fixtures, "project")
  const p = await startServer({ cwd: project })
  try {
    await p.request("workspace/symbol", { query: "" })
    const file = path.join(project, "shapes", "asset-shapes.ttl")
    const uri = uriOf(file)
    p.open(uri, fs.readFileSync(file, "utf8"))
    const diags = (await p.diagnosticsFor(uri)).filter((d) => String(d.code).startsWith("shacl-"))
    assert.deepEqual(diags, [])
  } finally {
    await p.stop()
  }
})
