// The custom request `turtle/graph` over stdio: the workspace graph, its
// filters, cap and layout (src/extensions/graph.rs), as a client sees it.
import { test, describe, before, after } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import path from "node:path"
import { createRequire } from "node:module"
import { startServer, uriOf, tempDir, positionOf } from "./lsp-client.mjs"

const { CancellationTokenSource } = createRequire(import.meta.url)("vscode-jsonrpc/node")

const PREFIXES = `@prefix ex: <http://example.org/> .
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
`
const model = `${PREFIXES}ex:Pump a rdfs:Class ; rdfs:label "Pump" .
ex:Valve a rdfs:Class ; rdfs:subClassOf ex:Part .
ex:feeds a rdf:Property .
`
const data = `${PREFIXES}ex:p1 a ex:Pump ; ex:feeds ex:v1 .
ex:v1 a ex:Valve .
`
const EX = "http://example.org/"
const SUBCLASS = "http://www.w3.org/2000/01/rdf-schema#subClassOf"
const InvalidParams = -32602
const RequestCanceled = -32800

const ids = (r) => r.nodes.map((n) => n.id).sort()
const edges = (r) => r.edges.map((e) => `${r.nodes[e.source].id} ${e.predicate} ${r.nodes[e.target].id}`).sort()

// Ask until the indexed workspace answers with `nodes` nodes (the initial
// index lands in the background).
async function indexed(s, nodes, timeoutMs = 10000) {
  const end = Date.now() + timeoutMs
  for (;;) {
    const r = await s.request("turtle/graph", { layout: { iterations: 0 } })
    if (r.total.nodes >= nodes) return r
    if (Date.now() > end) throw new Error(`the graph has ${r.total.nodes} nodes, not ${nodes}`)
    await new Promise((res) => setTimeout(res, 50))
  }
}

describe("turtle/graph", () => {
  let s, dir, modelUri, dataUri
  before(async () => {
    dir = tempDir("turtle-lsp-graph-")
    fs.writeFileSync(path.join(dir, "model.ttl"), model)
    fs.writeFileSync(path.join(dir, "data.ttl"), data)
    modelUri = uriOf(path.join(dir, "model.ttl"))
    dataUri = uriOf(path.join(dir, "data.ttl"))
    s = await startServer({ cwd: dir })
    await indexed(s, 6)
  })
  after(async () => {
    await s?.stop()
    fs.rmSync(dir, { recursive: true, force: true })
  })

  test("is listed under the experimental capabilities", () => {
    assert.deepEqual(s.init.capabilities.experimental, { "turtle/graph": true, "turtle/query": true })
  })

  test("answers the workspace's nodes, edges, positions, totals and facets", async () => {
    // No params at all is every default.
    const r = await s.request("turtle/graph")
    assert.deepEqual(ids(r), ["Part", "Pump", "Valve", "feeds", "p1", "v1"].map((n) => EX + n))
    assert.deepEqual(edges(r), [`${EX}Valve ${SUBCLASS} ${EX}Part`, `${EX}p1 ${EX}feeds ${EX}v1`])
    assert.deepEqual(r.total, { nodes: 6, edges: 2 })
    const kind = Object.fromEntries(r.nodes.map((n) => [n.id.slice(EX.length), n.kind]))
    assert.deepEqual(kind, { Part: "class", Pump: "class", Valve: "class", feeds: "property", p1: "individual", v1: "individual" })
    const pump = r.nodes.find((n) => n.id === EX + "Pump")
    assert.equal(pump.label, "Pump")
    assert.equal(pump.name, "ex:Pump")
    assert.equal(pump.uri, modelUri)
    assert.deepEqual(pump.range.start, positionOf(model, "ex:Pump", 0))
    assert.equal(pump.literal, false)
    assert.equal(r.nodes.find((n) => n.id === EX + "p1").uri, dataUri)
    assert.equal(r.edges.find((e) => e.predicate === EX + "feeds").uri, dataUri)
    assert.equal(r.positions.length, 2 * r.nodes.length)
    assert.ok(r.positions.every(Number.isFinite), String(r.positions))
    assert.deepEqual(r.facets.files.map((f) => f.uri).sort(), [dataUri, modelUri].sort())
    assert.ok(r.facets.namespaces.some((n) => n.iri === EX && n.prefix === "ex"), JSON.stringify(r.facets.namespaces))
    assert.deepEqual(r.facets.predicates.map((p) => p.iri).sort(), [EX + "feeds", SUBCLASS].sort())
  })

  test("passes the filters, the focus and the layout's positions through", async () => {
    const classes = await s.request("turtle/graph", { kinds: ["class"] })
    assert.deepEqual(ids(classes), [EX + "Part", EX + "Pump", EX + "Valve"])
    assert.deepEqual(edges(classes), [`${EX}Valve ${SUBCLASS} ${EX}Part`])
    const noSub = await s.request("turtle/graph", { predicates: { exclude: [SUBCLASS] } })
    assert.deepEqual(edges(noSub), [`${EX}p1 ${EX}feeds ${EX}v1`])
    const typed = await s.request("turtle/graph", { types: true })
    assert.ok(edges(typed).includes(`${EX}p1 http://www.w3.org/1999/02/22-rdf-syntax-ns#type ${EX}Pump`))
    const oneFile = await s.request("turtle/graph", { files: [dataUri] })
    assert.deepEqual(ids(oneFile), [EX + "p1", EX + "v1"])
    const focused = await s.request("turtle/graph", { focus: EX + "p1", depth: 1 })
    assert.deepEqual(ids(focused), [EX + "p1", EX + "v1"])
    const literals = await s.request("turtle/graph", { literals: true })
    assert.ok(literals.nodes.some((n) => n.literal && n.name.includes("Pump")))
    // Positions handed back stay where they are with no layout step.
    const positions = { [EX + "p1"]: [10, 20], [EX + "v1"]: [-30, 40] }
    const kept = await s.request("turtle/graph", { focus: EX + "p1", depth: 1, layout: { iterations: 0, positions } })
    kept.nodes.forEach((n, i) => assert.deepEqual(kept.positions.slice(2 * i, 2 * i + 2), positions[n.id]))
  })

  test("maxNodes caps the nodes, not the totals", async () => {
    const r = await s.request("turtle/graph", { maxNodes: 2 })
    assert.equal(r.nodes.length, 2)
    assert.equal(r.positions.length, 4)
    assert.deepEqual(r.total, { nodes: 6, edges: 2 })
    assert.ok(r.edges.every((e) => e.source < 2 && e.target < 2))
  })

  test("identical requests get identical answers", async () => {
    const params = { types: true, literals: true, layout: { iterations: 100 } }
    const [a, b] = await Promise.all([s.request("turtle/graph", params), s.request("turtle/graph", params)])
    assert.deepEqual(a, b)
    assert.deepEqual(await s.request("turtle/graph", params), a)
  })

  test("invalid parameters are an InvalidParams error, and the server goes on", async () => {
    for (const params of [
      { maxNodes: "many" },
      { kinds: ["planet"] },
      { focus: "" },
      { layout: { positions: { [EX + "p1"]: [1e300, 0] } } },
      [1, 2],
    ]) {
      await assert.rejects(s.request("turtle/graph", params), (e) => {
        assert.equal(e.code, InvalidParams, JSON.stringify(params))
        assert.ok(e.message, JSON.stringify(params))
        return true
      })
    }
    s.open(modelUri, model)
    const hover = await s.request("textDocument/hover", {
      textDocument: { uri: modelUri },
      position: positionOf(model, "ex:Pump", 4),
    })
    assert.match(hover.contents.value, /Pump/)
    assert.equal((await s.request("turtle/graph", {})).total.nodes, 6)
  })
})

describe("turtle/graph on a big workspace", () => {
  const N = 20000
  let s, dir
  before(async () => {
    dir = tempDir("turtle-lsp-graph-big-")
    const lines = [PREFIXES]
    for (let i = 0; i < N; i++) lines.push(`ex:n${i} ex:link ex:n${(i * 7 + 1) % N} , ex:n${(i + 1) % N} .`)
    fs.writeFileSync(path.join(dir, "big.ttl"), lines.join("\n") + "\n")
    fs.writeFileSync(path.join(dir, "small.ttl"), model)
    s = await startServer({ cwd: dir })
    await indexed(s, N, 30000)
  })
  after(async () => {
    await s?.stop()
    fs.rmSync(dir, { recursive: true, force: true })
  })

  test("the largest graph a request can ask for comes over the wire whole", async () => {
    const r = await s.request("turtle/graph", { maxNodes: N, layout: { iterations: 0 } })
    assert.equal(r.nodes.length, N)
    assert.equal(r.positions.length, 2 * N)
  })

  // The largest layout a request can ask for: seconds on any machine (3 s
  // on 12 cores, 15 s on one). No test waits for it to end.
  const LONGEST = { maxNodes: N, layout: { iterations: 1000 } }

  test("a long layout does not hold back other requests, and $/cancelRequest stops it", async () => {
    const smallUri = uriOf(path.join(dir, "small.ttl"))
    s.open(smallUri, model)
    await s.diagnosticsFor(smallUri)
    const source = new CancellationTokenSource()
    let graphDone = null
    const t0 = performance.now()
    const graph = s.request("turtle/graph", LONGEST, source.token).then(
      (r) => ((graphDone = performance.now()), r),
      (e) => ((graphDone = performance.now()), e),
    )
    // Let the server take the graph request first.
    await new Promise((r) => setTimeout(r, 50))
    const hover = await s.request("textDocument/hover", {
      textDocument: { uri: smallUri },
      position: positionOf(model, "ex:Pump", 4),
    })
    const hoverDone = performance.now()
    assert.match(hover.contents.value, /Pump/)
    assert.equal(graphDone, null, `the graph was answered before the hover (${Math.round(graphDone - t0)} ms)`)
    assert.ok(hoverDone - t0 < 1000, `hover took ${Math.round(hoverDone - t0)} ms`)
    // Cancelled while it runs: the layout stops at its next step (one step
    // of 20,000 nodes is about 15 ms on one core).
    const cancelled = performance.now()
    source.cancel()
    const answer = await graph
    assert.equal(answer.code, RequestCanceled, JSON.stringify(answer))
    assert.ok(graphDone - cancelled < 1000, `the layout went on for ${Math.round(graphDone - cancelled)} ms after the cancel`)
  })

  test("shutdown stops a running layout: the server exits at once", async () => {
    const own = await startServer({ cwd: dir })
    try {
      await indexed(own, N)
      own.request("turtle/graph", LONGEST).catch(() => {})
      // Messages are taken in order: once this is answered, the layout runs.
      await own.request("workspace/symbol", { query: "n1" })
    } catch (e) {
      await own.stop()
      throw e
    }
    const t0 = performance.now()
    await own.stop()
    const took = performance.now() - t0
    assert.ok(took < 1000, `the server took ${Math.round(took)} ms to exit`)
  })
})

describe("turtle/graph with an .owl file", () => {
  let s, dir
  const owl = `<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
     xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#">
    <rdfs:Class rdf:about="http://example.org/Pump">
        <rdfs:label>Pump</rdfs:label>
        <rdfs:subClassOf rdf:resource="http://example.org/Machine"/>
    </rdfs:Class>
</rdf:RDF>
`
  before(async () => {
    dir = tempDir("turtle-lsp-graph-owl-")
    fs.writeFileSync(path.join(dir, "onto.owl"), owl)
    fs.writeFileSync(path.join(dir, "data.ttl"), data)
    s = await startServer({ cwd: dir })
    await indexed(s, 4)
  })
  after(async () => {
    await s?.stop()
    fs.rmSync(dir, { recursive: true, force: true })
  })

  test("its triples are nodes and edges of the workspace graph, placed in the .owl file", async () => {
    const r = await s.request("turtle/graph", { layout: { iterations: 0 } })
    assert.ok(edges(r).includes(`${EX}Pump ${SUBCLASS} ${EX}Machine`), JSON.stringify(edges(r)))
    const pump = r.nodes.find((n) => n.id === EX + "Pump")
    assert.equal(pump.label, "Pump")
    assert.equal(pump.kind, "class")
    const owlUri = uriOf(path.join(dir, "onto.owl"))
    assert.equal(pump.uri, owlUri)
    assert.equal(pump.range.start.line, 3)
    assert.ok(r.facets.files.some((f) => f.uri === owlUri), JSON.stringify(r.facets.files))
  })
})

test("the ids of a blank node and a literal stay when another file or triple is added", async (t) => {
  const dir = tempDir("turtle-lsp-graph-")
  const s = await startServer({ cwd: dir })
  t.after(async () => {
    await s.stop()
    fs.rmSync(dir, { recursive: true, force: true })
  })
  const a = uriOf(path.join(dir, "a.ttl"))
  const b = uriOf(path.join(dir, "b.ttl"))
  const body = 'ex:s ex:p [ ex:name "in b" ] ; ex:v "lit b" .\n'
  const graph = (params) => s.request("turtle/graph", { literals: true, layout: { iterations: 0 }, ...params })
  s.open(b, PREFIXES + body)
  const before = await graph()
  const blank = before.nodes.find((n) => n.id.startsWith("_:")).id
  const literal = before.nodes.find((n) => n.name === '"lit b"').id
  const near = await graph({ focus: blank, depth: 1 })
  assert.equal(near.nodes.length, 3)
  s.open(a, PREFIXES + 'ex:t ex:p [ ex:name "in a" ] .\n')
  s.change(b, PREFIXES + "ex:z ex:p ex:x .\n" + body)
  const after = await graph()
  assert.deepEqual(ids(await graph({ focus: blank, depth: 1 })), ids(near))
  assert.equal(after.nodes.find((n) => n.uri === b && n.id.startsWith("_:")).id, blank)
  assert.equal(after.nodes.find((n) => n.name === '"lit b"').id, literal)
  s.change(b, PREFIXES + 'ex:s ex:v "other" .\n')
  for (const focus of [blank, literal]) assert.deepEqual(ids(await graph({ focus, depth: 1 })), [])
})

test("an instance whose type is named like a class or a property is neither", async (t) => {
  const dir = tempDir("turtle-lsp-graph-")
  const s = await startServer({ cwd: dir })
  t.after(async () => {
    await s.stop()
    fs.rmSync(dir, { recursive: true, force: true })
  })
  const uri = uriOf(path.join(dir, "names.ttl"))
  s.open(uri, PREFIXES + "ex:a a ex:BusinessClass .\nex:b a ex:RentalProperty .\n")
  const r = await s.request("turtle/graph", { layout: { iterations: 0 } })
  const kind = Object.fromEntries(r.nodes.map((n) => [n.id.slice(EX.length), n.kind]))
  assert.deepEqual(kind, { a: "individual", b: "individual" })
})
