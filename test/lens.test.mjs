// Reference lenses: textDocument/codeLens and codeLens/resolve.
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import path from "node:path"
import { startServer, uriOf, tempDir } from "./lsp-client.mjs"

const VOCAB = `@prefix ex: <http://example.org/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .

ex:Person a rdfs:Class .

ex:name a ex:Property ;
    rdfs:domain ex:Person .

ex:alice a ex:Person ;
    ex:name "Alice" .
`
const DATA = `@prefix ex: <http://example.org/> .
ex:bob a ex:Person ;
    ex:name "Bob" ;
    ex:knows ex:alice .
`
const JSONLD = `{
  "@context": {"ex": "http://example.org/"},
  "@id": "ex:carol",
  "@type": "ex:Person",
  "ex:knows": {"@id": "ex:alice"}
}
`

let ws, s
const at = (name) => uriOf(path.join(ws, name))
before(async () => {
  ws = tempDir("turtle-lens-")
  fs.writeFileSync(path.join(ws, "vocab.ttl"), VOCAB)
  fs.writeFileSync(path.join(ws, "data.ttl"), DATA)
  fs.writeFileSync(path.join(ws, "carol.jsonld"), JSONLD)
  fs.writeFileSync(path.join(ws, "q.rq"), "PREFIX ex: <http://example.org/>\nSELECT * { ?s a ex:Person }\n")
  s = await startServer({ cwd: ws })
  s.open(at("vocab.ttl"), VOCAB)
  await s.diagnosticsFor(at("vocab.ttl"))
})
after(async () => {
  await s.stop()
  fs.rmSync(ws, { recursive: true, force: true })
})

const lenses = (uri) => s.request("textDocument/codeLens", { textDocument: { uri } })
const resolveAll = (ls) => Promise.all(ls.map((l) => s.request("codeLens/resolve", l)))

test("the server offers lenses with resolve, and no showReferences command", () => {
  assert.deepEqual(s.init.capabilities.codeLensProvider, { resolveProvider: true })
  const cmds = s.init.capabilities.executeCommandProvider?.commands ?? []
  assert.ok(!cmds.includes("turtle.showReferences"), cmds.join(", "))
})

test("one lens per described subject, on its first description, with no command", async () => {
  const ls = await lenses(at("vocab.ttl"))
  assert.deepEqual(
    ls.map((l) => [l.range.start.line, l.range.start.character, l.range.end.character]),
    [
      [3, 0, 9],
      [5, 0, 7],
      [8, 0, 8],
    ],
  )
  for (const l of ls) {
    assert.equal(l.command, undefined)
    assert.equal(l.data.uri, at("vocab.ttl"))
  }
  assert.deepEqual(
    ls.map((l) => l.data.iri),
    ["http://example.org/Person", "http://example.org/name", "http://example.org/alice"],
  )
})

test("resolve counts the workspace's references, declarations left out", async () => {
  const ls = await resolveAll(await lenses(at("vocab.ttl")))
  // ex:Person: vocab domain, alice's type, bob's type, carol's @type, q.rq.
  // ex:name: alice's and bob's property. ex:alice: data.ttl and carol.jsonld.
  assert.deepEqual(
    ls.map((l) => l.command.title),
    ["5 references", "2 references", "2 references"],
  )
})

test("the lens command is turtle.showReferences with uri, position and locations", async () => {
  const [, name] = await resolveAll(await lenses(at("vocab.ttl")))
  assert.equal(name.command.command, "turtle.showReferences")
  const [uri, pos, locs] = name.command.arguments
  assert.equal(uri, at("vocab.ttl"))
  assert.deepEqual(pos, { line: 5, character: 0 })
  assert.deepEqual(
    locs.map((l) => [path.basename(new URL(l.uri).pathname), l.range.start.line]).sort(),
    [
      ["data.ttl", 2],
      ["vocab.ttl", 9],
    ],
  )
})

test("a single reference reads 1 reference", async () => {
  const uri = at("__one.ttl")
  const text = "@prefix ex: <http://example.org/> .\nex:solo ex:p ex:o .\nex:x ex:p ex:solo .\n"
  s.open(uri, text)
  await s.diagnosticsFor(uri)
  const ls = await resolveAll(await lenses(uri))
  assert.deepEqual(
    ls.map((l) => [l.data.iri, l.command.title]),
    [
      ["http://example.org/solo", "1 reference"],
      ["http://example.org/x", "0 references"],
    ],
  )
  s.close(uri)
})

test("JSON-LD lenses are the nodes with an @id the document describes", async () => {
  const uri = at("carol.jsonld")
  s.open(uri, JSONLD, "jsonld")
  await s.diagnosticsFor(uri)
  const ls = await resolveAll(await lenses(uri))
  assert.deepEqual(
    ls.map((l) => [l.data.iri, l.range.start.line, l.command.title]),
    [["http://example.org/carol", 2, "0 references"]],
  )
})

test("SPARQL documents get no reference lenses, only Run query", async () => {
  const uri = at("q.rq")
  s.open(uri, fs.readFileSync(path.join(ws, "q.rq"), "utf8"), "sparql")
  const ls = await lenses(uri)
  assert.deepEqual(ls.map((l) => l.command?.command), ["turtle.runQuery"])
})

// A reference lens counts the uses in queries too, and a query is in no
// index whose changes the server hears of: its open, edit and close, and a
// query file's change on disk, ask for the lenses again, and for nothing else.
test("a query that starts to use a term refreshes that term's lens", async () => {
  const dir = tempDir("turtle-lens-query-")
  const refresh = { refreshSupport: true }
  const srv = await startServer({
    cwd: dir,
    capabilities: { workspace: { codeLens: refresh, inlayHint: refresh, semanticTokens: refresh, didChangeWatchedFiles: { dynamicRegistration: true } } },
  })
  try {
    const [data, query, onDisk] = ["a.ttl", "b.rq", "c.rq"].map((f) => uriOf(path.join(dir, f)))
    const uses = "ASK { <http://example.org/a> ?p ?o }"
    srv.open(data, "<http://example.org/a> <http://example.org/p> 1 .")
    srv.open(query, "ASK { ?s ?p ?o }", "sparql")
    const [lens] = await srv.request("textDocument/codeLens", { textDocument: { uri: data } })
    const title = async () => (await srv.request("codeLens/resolve", lens)).command.title
    // The server requests since `from`, once they stopped coming.
    const requests = async (from) => {
      for (let n = -1; n !== srv.serverRequests.length; ) {
        n = srv.serverRequests.length
        await new Promise((r) => setTimeout(r, 600))
      }
      return srv.serverRequests.slice(from).map((r) => r.method)
    }
    await requests(0)
    assert.equal(await title(), "0 references")

    let from = srv.serverRequests.length
    const publications = srv.publications.length
    srv.change(query, uses)
    assert.deepEqual(await requests(from), ["workspace/codeLens/refresh"], "an edit of the query")
    assert.equal(await title(), "1 reference")
    assert.deepEqual(srv.publications.slice(publications).filter((p) => p.uri === data), [], "no diagnostics for the other document")

    // Ten edits while typing: one refresh, once it pauses.
    from = srv.serverRequests.length
    for (let i = 0; i < 10; i++) {
      srv.change(query, `${uses} # ${i}`)
      await new Promise((r) => setTimeout(r, 10))
    }
    assert.deepEqual(await requests(from), ["workspace/codeLens/refresh"])

    from = srv.serverRequests.length
    srv.close(query)
    assert.deepEqual(await requests(from), ["workspace/codeLens/refresh"], "the query closed")
    assert.equal(await title(), "0 references")

    from = srv.serverRequests.length
    fs.writeFileSync(path.join(dir, "c.rq"), uses)
    srv.notify("workspace/didChangeWatchedFiles", { changes: [{ uri: onDisk, type: 1 }] })
    assert.deepEqual(await requests(from), ["workspace/codeLens/refresh"], "a query file on disk")
    assert.equal(await title(), "1 reference")
  } finally {
    await srv.stop()
    fs.rmSync(dir, { recursive: true, force: true })
  }
})

// A file name with `[`, `]`, `^` or `|`: its URI escapes them, as VS Code's
// does. Unescaped, the URI is not one, and every lens whose term the file
// uses failed with "valid uri: ParseError".
test("a file whose name a URI must escape is counted, listed and has lenses", async () => {
  const dir = tempDir("turtle-lens-")
  // As VS Code writes a file's URI: everything but letters, digits and -._~!'()* escaped.
  const escaped = (name) => `${uriOf(dir)}/${encodeURIComponent(name)}`
  const uses = "@prefix ex: <http://example.org/> .\nex:dan ex:knows ex:alice .\n"
  fs.writeFileSync(path.join(dir, "vocab.ttl"), VOCAB)
  fs.writeFileSync(path.join(dir, "notes [draft]^2.ttl"), uses)
  fs.writeFileSync(path.join(dir, "open [1].ttl"), uses.replace("ex:dan", "ex:eve"))
  const srv = await startServer({ cwd: dir })
  try {
    const vocab = uriOf(path.join(dir, "vocab.ttl"))
    srv.open(vocab, VOCAB)
    await srv.diagnosticsFor(vocab)
    const open = escaped("open [1].ttl")
    srv.open(open, uses.replace("ex:dan", "ex:eve"))
    await srv.diagnosticsFor(open)

    const ls = await srv.request("textDocument/codeLens", { textDocument: { uri: vocab } })
    const alice = await srv.request("codeLens/resolve", ls.find((l) => l.data.iri === "http://example.org/alice"))
    assert.equal(alice.command.title, "2 references")
    assert.deepEqual(alice.command.arguments[2].map((l) => l.uri).sort(), [escaped("notes [draft]^2.ttl"), open])

    const own = await srv.request("textDocument/codeLens", { textDocument: { uri: open } })
    assert.deepEqual(
      (await Promise.all(own.map((l) => srv.request("codeLens/resolve", l)))).map((l) => l.command.title),
      ["0 references"],
    )
    const refs = await srv.request("textDocument/references", {
      textDocument: { uri: vocab },
      position: { line: 8, character: 4 },
      context: { includeDeclaration: false },
    })
    assert.equal(refs.length, 2)
  } finally {
    await srv.stop()
    fs.rmSync(dir, { recursive: true, force: true })
  }
})

test("codeLens.references off gives no lenses", async () => {
  const off = await startServer({ cwd: ws, initializationOptions: { codeLens: { references: false } } })
  try {
    const uri = at("vocab.ttl")
    off.open(uri, VOCAB)
    await off.diagnosticsFor(uri)
    assert.deepEqual(await off.request("textDocument/codeLens", { textDocument: { uri } }), [])
  } finally {
    await off.stop()
  }
})

// The 30,000-line document of bench/perf.mjs: 5000 subjects of 6 lines.
function bigDoc(n) {
  let out = `@prefix ex: <http://example.org/> .
@prefix foaf: <http://xmlns.com/foaf/0.1/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix schema: <https://schema.org/> .
`
  for (let i = 0; i < n; i++) {
    out += `
ex:p${i} a foaf:Person ;
    foaf:name "Person ${i}" ;
    rdfs:comment """A longer
multi-line description ${i}""" ;
    foaf:knows ex:p${(i + 1) % n} .
`
  }
  return out
}

// How long the lenses of this document take: latency.test.mjs.
test("lenses on a 30,000-line document: one per subject, each resolved", { timeout: 60_000 }, async () => {
  const dir = tempDir("turtle-lens-big-")
  const big = await startServer({ cwd: dir })
  try {
    const text = bigDoc(5000)
    const uri = uriOf(path.join(dir, "big.ttl"))
    big.open(uri, text)
    await big.diagnosticsFor(uri, 30_000)
    const ls = await big.request("textDocument/codeLens", { textDocument: { uri } })
    assert.equal(ls.length, 5000)
    // Unresolved in the list: the counts come with codeLens/resolve.
    assert.ok(ls.every((l) => l.command === undefined || l.command === null), JSON.stringify(ls[0]))
    const resolved = await Promise.all(ls.map((l) => big.request("codeLens/resolve", l)))
    assert.ok(resolved.every((l) => l.command.title === "1 reference"))
  } finally {
    await big.stop()
    fs.rmSync(dir, { recursive: true, force: true })
  }
})
