// Ontology- and shape-aware completion ranking: what the classes, domains,
// ranges and SHACL shapes in the workspace expect at the cursor comes first.
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import path from "node:path"
import { startServer, uriOf, fixtures, positionOf } from "./lsp-client.mjs"

const project = path.join(fixtures, "project")
const workspace = path.join(fixtures, "workspace")

let p, w
before(async () => {
  ;[p, w] = await Promise.all([startServer({ cwd: project }), startServer({ cwd: workspace })])
})
after(async () => {
  await Promise.all([p.stop(), w.stop()])
})

let n = 0
async function complete(server, dir, text, needle = text) {
  const uri = uriOf(path.join(dir, `__ranking-${n++}.ttl`))
  server.open(uri, text)
  await server.diagnosticsFor(uri)
  const res = await server.request("textDocument/completion", { textDocument: { uri }, position: positionOf(text, needle) })
  return res
}
const labels = (res) => res.items.map((i) => i.label)
const show = (res) => labels(res).slice(0, 12).join(", ")

test("predicate after 'a sd:Asset ;': shape-required property first, then the other shape paths", async () => {
  const res = await complete(p, path.join(project, "data"), "obj:x a sd:Asset ;\n    ")
  assert.deepEqual(labels(res).slice(0, 2), ["sd:designation", "sd:fillsPosition"], show(res))
  const designation = res.items[0]
  assert.match(designation.detail, /^required by sdsh:AssetShape$/, designation.detail)
  assert.equal(designation.kind, 10, "property kind")
  // Domain via the superclass sd:PhysicalObject comes next.
  assert.equal(labels(res)[2], "sd:locatedIn", show(res))
  assert.ok(res.items.length <= 200 && res.isIncomplete)
})

test("predicate ranking applies when a prefix is typed too", async () => {
  const res = await complete(p, path.join(project, "data"), "obj:x a sd:Asset ;\n    sd:")
  assert.deepEqual(labels(res).slice(0, 3), ["sd:designation", "sd:fillsPosition", "sd:locatedIn"], show(res))
})

test("types written inside [ ] rank properties for the blank node", async () => {
  const res = await complete(p, path.join(project, "data"), "obj:y sd:hasPart [ a sd:Asset ; ")
  assert.deepEqual(labels(res).slice(0, 2), ["sd:designation", "sd:fillsPosition"], show(res))
})

test("subject types from the workspace count without 'a' in this statement", async () => {
  const res = await complete(p, path.join(project, "data"), "obj:mill-0517 rdfs:comment \"x\" ;\n    ")
  assert.deepEqual(labels(res).slice(0, 2), ["sd:designation", "sd:fillsPosition"], show(res))
})

test("object of sd:fillsPosition: instances of sd:Position and its subclasses first", async () => {
  const res = await complete(p, path.join(project, "data"), "obj:x a sd:Asset ;\n    sd:fillsPosition ")
  assert.deepEqual(new Set(labels(res).slice(0, 2)), new Set(["obj:pos-mc2", "obj:cell-3"]), show(res))
  assert.equal(res.items.find((i) => i.label === "obj:pos-mc2").detail, "Milling cell 2")
})

test("object range comes from a superproperty without any shape", async () => {
  // sd:fillsPosition has no range of its own; sd:locatedIn's is sd:Position.
  const res = await complete(p, path.join(project, "data"), "obj:z sd:fillsPosition obj:")
  assert.deepEqual(new Set(labels(res).slice(0, 2)), new Set(["obj:pos-mc2", "obj:cell-3"]), show(res))
})

test("sh:in of a sequence path is offered inside the intermediate [ ]", async () => {
  // asset-shapes: sh:path ( sd:fillsPosition sd:hasFunction ) ; sh:in ( fn:Milling )
  const res = await complete(p, path.join(project, "data"), "obj:x a sd:Asset ;\n    sd:fillsPosition [ sd:hasFunction ")
  const first = res.items[0]
  assert.equal(first?.label, "fn:Milling", show(res))
  assert.equal(first.detail, "allowed by sdsh:AssetShape")
})

const SH = "@prefix sh: <http://www.w3.org/ns/shacl#> .\n"

test("a deactivated shape requires nothing", async () => {
  // The validator checks nothing for a deactivated shape or property shape;
  // completion called its property required, first in the list.
  const ex = "@prefix ex: <http://example.org/t2-08/> .\n"
  const shapes =
    "ex:S sh:deactivated true ; sh:targetClass ex:C ; sh:property [ sh:path ex:p ; sh:minCount 1 ] .\n" +
    "ex:T sh:targetClass ex:C ; sh:property [ sh:deactivated true ; sh:path ex:q ; sh:minCount 1 ] , [ sh:path ex:r ; sh:minCount 1 ] .\n"
  const text = `${SH}${ex}${shapes}ex:x a ex:C ;\n    `
  const res = await complete(w, workspace, text)
  const detail = (label) => res.items.find((i) => i.label === label)?.detail
  assert.equal(detail("ex:r"), "required by ex:T", show(res))
  assert.equal(labels(res)[0], "ex:r", show(res))
  for (const off of ["ex:p", "ex:q"]) assert.doesNotMatch(detail(off) ?? "", /required by/, `${off}: ${show(res)}`)
})

test("a named property shape with a sequence path offers its last step", async () => {
  // The path was looked for in the statement that holds sh:property only.
  const ex = "@prefix ex: <http://example.org/t2-09/> .\n"
  const shapes = "ex:S sh:targetClass ex:C ; sh:property ex:P .\nex:P sh:path ( ex:p ex:q ) ; sh:minCount 1 .\n"
  const text = `${SH}${ex}${shapes}ex:x a ex:C ;\n    ex:p [ `
  const res = await complete(w, workspace, text)
  const q = res.items.find((i) => i.label === "ex:q")
  assert.equal(q?.detail, "required by ex:S", show(res))
  assert.equal(labels(res)[0], "ex:q", show(res))
})

test("datatype ranges offer no instances", async () => {
  const res = await complete(p, path.join(project, "data"), "obj:x a sd:Asset ;\n    sd:designation ")
  assert.ok(!labels(res).some((l) => /^obj:./.test(l)), show(res))
})

test("foaf:knows object: foaf:Person instances (and of its subclasses) first", async () => {
  const text = `@prefix ex: <http://example.org/> .
@prefix foaf: <http://xmlns.com/foaf/0.1/> .
ex:zed a foaf:Person ;
    foaf:knows `
  const res = await complete(w, workspace, text)
  const top = labels(res).slice(0, 4)
  assert.deepEqual(new Set(top), new Set(["ex:alice", "ex:bob", "ex:dave", "ex:erin"]), show(res))
  assert.ok(!labels(res).includes("ex:zed"), "the subject itself is not offered")
  assert.ok(!top.includes("ex:acme"))
})

test("vocabulary domains rank properties for a vocabulary class", async () => {
  const text = `@prefix ex: <http://example.org/> .
@prefix foaf: <http://xmlns.com/foaf/0.1/> .
ex:zed a ex:Manager ;
    foaf:`
  const res = await complete(w, workspace, text)
  // ex:Manager < ex:Employee < foaf:Person; foaf:knows has domain foaf:Person.
  const knows = labels(res).indexOf("foaf:knows")
  const page = labels(res).indexOf("foaf:page") // domain owl:Thing: not ranked
  assert.ok(knows >= 0 && (page < 0 || knows < page), show(res))
  assert.ok(res.items.slice(0, knows).every((i) => i.kind === 10), show(res))
})

test("no ranking for an untyped subject keeps the old order", async () => {
  const res = await complete(p, path.join(project, "data"), "obj:q ")
  assert.equal(labels(res)[0], "a", show(res))
})

test("instances typed in a long list of classes are offered for a range", async () => {
  // `ex:late` is typed with 150 classes before ex:Target; the predicate of that
  // object used to be looked for in the 64 references before it.
  const classes = Array.from({ length: 150 }, (_, i) => `ex:Other${i}`).join(" , ")
  const head = "@prefix ex: <http://example.org/long/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n"
  const data = `${head}ex:knows rdfs:range ex:Target .\nex:early a ex:Target .\nex:late a ${classes} , ex:Target .\nex:untyped ex:uses ex:Target .\n`
  const uri = uriOf(path.join(workspace, `__ranking-long-${n++}.ttl`))
  w.open(uri, data)
  await w.diagnosticsFor(uri)
  const text = `${head}ex:s ex:knows ex:`
  const res = await complete(w, workspace, text)
  assert.deepEqual(new Set(labels(res).slice(0, 2)), new Set(["ex:early", "ex:late"]), show(res))
  assert.ok(!labels(res).slice(0, 2).includes("ex:untyped"))
})

test("a long list is cut to the 200 first, in the order of the full list", async () => {
  // 600 terms of one namespace, so the list is cut; the order is by how well
  // the name starts with what was typed, then length, then name.
  const head = "@prefix long: <http://example.org/many/> .\n"
  const names = [
    ...Array.from({ length: 300 }, (_, i) => `px${i}`),
    ...Array.from({ length: 150 }, (_, i) => `xp${i}`),
    ...Array.from({ length: 150 }, (_, i) => `Pq${i}`),
  ]
  const uri = uriOf(path.join(workspace, `__ranking-many-${n++}.ttl`))
  w.open(uri, head + names.map((x) => `long:${x} a long:K .\n`).join(""))
  await w.diagnosticsFor(uri)
  const res = await complete(w, workspace, `${head}long:s long:rel long:p`)
  const got = labels(res).filter((l) => l.startsWith("long:"))
  assert.equal(got.length, 200)
  assert.ok(res.isIncomplete)
  // Names that start with p (any case) come first: by length, then by name.
  // (The word being typed is a term of the document being edited too.)
  const starts = [...names, "p"].filter((x) => x.toLowerCase().startsWith("p")).map((x) => `long:${x}`)
  const expected = starts.sort((a, b) => a.length - b.length || (a < b ? -1 : a > b ? 1 : 0)).slice(0, 200)
  assert.deepEqual(got, expected)
})
