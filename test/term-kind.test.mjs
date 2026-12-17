// What each feature says a term is, against one table of literals: the
// outline, workspace symbols, Turtle completion, the OWL Functional slots
// completion offers a term in, the type hierarchy, `turtle/graph` and, for
// the vocabulary's datatype and class, the `sh:datatype` lint. A row where
// two features disagree with the table names the feature.
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import path from "node:path"
import { startServer, tempDir, uriOf, positionOf, serverPath } from "./lsp-client.mjs"
import { processesOf } from "./procs.mjs"

const PREFIXES = `@prefix ex: <http://example.org/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix foaf: <http://xmlns.com/foaf/0.1/> .
@prefix geo: <http://www.opengis.net/ont/geosparql#> .
`
const MODEL = `${PREFIXES}ex:BusinessClass a owl:Class .
ex:b1 a ex:BusinessClass .
ex:RentalProperty a owl:Class .
ex:r1 a ex:RentalProperty .
ex:Puppy rdfs:subClassOf ex:Dog .
ex:age a owl:DatatypeProperty , owl:FunctionalProperty .
ex:knows a owl:ObjectProperty .
ex:PersonShape a sh:NodeShape ; sh:targetClass foaf:Person .
`
const EX = "http://example.org/"

// LSP kinds: symbols (Class 5, Property 7, Interface 11, Object 19),
// completion items (Property 10, Class 7, Reference 18).
// `ofn`: the Functional-syntax slots that offer the term (class,
// object property, data property, individual).
// `datatype`: whether `sh:datatype` accepts it.
const TABLE = {
  "ex:BusinessClass": { outline: 5, workspace: 5, completion: 7, ofn: ["class"], hierarchy: 5, graph: "class" },
  "ex:b1": { outline: 19, workspace: 19, completion: 18, ofn: ["individual"], hierarchy: null, graph: "individual" },
  "ex:RentalProperty": { outline: 5, workspace: 5, completion: 7, ofn: ["class"], hierarchy: 5, graph: "class" },
  "ex:r1": { outline: 19, workspace: 19, completion: 18, ofn: ["individual"], hierarchy: null, graph: "individual" },
  "ex:Puppy": { outline: 5, workspace: 5, completion: 7, ofn: ["class"], hierarchy: 5, graph: "class" },
  "ex:age": { outline: 7, workspace: 7, completion: 10, ofn: ["data property"], hierarchy: 7, graph: "property" },
  "ex:knows": { outline: 7, workspace: 7, completion: 10, ofn: ["object property"], hierarchy: 7, graph: "property" },
  "ex:PersonShape": { outline: 11, workspace: 11, completion: 7, ofn: ["individual"], hierarchy: null, graph: "shape" },
  "geo:wktLiteral": { hierarchy: 5, datatype: true },
  "foaf:Person": { hierarchy: 5, datatype: false },
}
const SLOTS = {
  class: "SubClassOf(ex:Dog ",
  "object property": "ObjectPropertyAssertion(",
  "data property": "DataPropertyAssertion(",
  individual: "ClassAssertion(ex:BusinessClass ",
}

let s, dir, model
before(async () => {
  dir = tempDir("turtle-term-kind-")
  fs.writeFileSync(path.join(dir, "model.ttl"), MODEL)
  model = uriOf(path.join(dir, "model.ttl"))
  s = await startServer({ cwd: dir })
  await s.request("workspace/symbol", { query: "" })
})
after(async () => {
  const pid = s?.proc.pid
  await s?.stop()
  fs.rmSync(dir, { recursive: true, force: true })
  assert.ok(!processesOf(serverPath).includes(pid), "the server is still running")
})

// The answers of every feature for every term, in the table's shape.
async function answers() {
  const got = Object.fromEntries(Object.keys(TABLE).map((t) => [t, {}]))
  const ex = Object.keys(TABLE).filter((t) => t.startsWith("ex:"))

  s.open(model, MODEL)
  await s.diagnosticsFor(model)
  for (const sym of await s.request("textDocument/documentSymbol", { textDocument: { uri: model } })) {
    if (got[sym.name]) got[sym.name].outline = sym.kind
  }
  for (const sym of await s.request("workspace/symbol", { query: "" })) {
    if (got[sym.name]) got[sym.name].workspace = sym.kind
  }

  const use = uriOf(path.join(dir, "use.ttl"))
  const useText = `${PREFIXES}ex:z ex:q ex:`
  s.open(use, useText)
  await s.diagnosticsFor(use)
  const res = await s.request("textDocument/completion", { textDocument: { uri: use }, position: positionOf(useText, "ex:z ex:q ex:") })
  for (const item of Array.isArray(res) ? res : res.items) {
    if (ex.includes(item.label)) got[item.label].completion = item.kind
  }
  s.close(use)

  const ofn = uriOf(path.join(dir, "use.ofn"))
  for (const t of ex) got[t].ofn = []
  for (const [slot, axiom] of Object.entries(SLOTS)) {
    const text = `Prefix(ex:=<${EX}>)\nOntology(<${EX}o>\n${axiom}\n)\n`
    s.open(ofn, text, "owl-functional")
    await s.diagnosticsFor(ofn)
    const r = await s.request("textDocument/completion", { textDocument: { uri: ofn }, position: positionOf(text, axiom) })
    const labels = (Array.isArray(r) ? r : r.items).map((i) => i.label)
    for (const t of ex) if (labels.includes(t)) got[t].ofn.push(slot)
    s.close(ofn)
  }

  for (const t of ex) {
    const item = await s.request("textDocument/prepareTypeHierarchy", { textDocument: { uri: model }, position: positionOf(MODEL, `\n${t} `, 2) })
    got[t].hierarchy = item?.[0]?.kind ?? null
  }
  const graph = await s.request("turtle/graph", { layout: { iterations: 0 } })
  for (const n of graph.nodes) {
    const t = n.id.startsWith(EX) ? `ex:${n.id.slice(EX.length)}` : null
    if (got[t]) got[t].graph = n.kind
  }

  for (const t of ["geo:wktLiteral", "foaf:Person"]) {
    // A file per term: the empty diagnostics a close publishes must not
    // answer the next open.
    const uri = uriOf(path.join(dir, `shape-${t.replace(":", "-")}.ttl`))
    const text = `${PREFIXES}ex:S sh:targetClass ex:BusinessClass ;\n    sh:property [ sh:path ex:age ; sh:datatype ${t} ] .\n`
    s.open(uri, text)
    const diags = await s.diagnosticsFor(uri)
    got[t].datatype = !diags.some((d) => d.code === "shacl-bad-datatype")
    const item = await s.request("textDocument/prepareTypeHierarchy", { textDocument: { uri }, position: positionOf(text, t, 2) })
    got[t].hierarchy = item?.[0]?.kind ?? null
    s.close(uri)
  }
  return got
}

test("every feature gives each term the kind of the table", async () => {
  const got = await answers()
  const wrong = []
  for (const [term, want] of Object.entries(TABLE)) {
    for (const [feature, kind] of Object.entries(want)) {
      const have = JSON.stringify(got[term][feature] ?? null)
      if (have !== JSON.stringify(kind)) wrong.push(`${term} ${feature}: ${have}, not ${JSON.stringify(kind)}`)
    }
  }
  assert.deepEqual(wrong, [])
})
