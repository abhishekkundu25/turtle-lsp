// Semantic tokens and label inlay hints over stdio, on test/fixtures/display:
// model.ttl describes the terms (classes, properties, labels), data.ttl uses
// them, so classes, properties and labels come from another file.
import { test, describe, before, after } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import path from "node:path"
import { startServer, uriOf, fixtures, positionOf, tempDir } from "./lsp-client.mjs"

const dir = path.join(fixtures, "display")
const dataPath = path.join(dir, "data.ttl")
const data = fs.readFileSync(dataPath, "utf8")
const uri = uriOf(dataPath)

// Decode LSP semantic tokens into { text, type, mods, line, character }.
// `utf8` selects the position encoding the server was given.
function decode(result, legend, text, utf8 = false) {
  const lines = text.split("\n")
  const units = (l) => (utf8 ? Buffer.from(l, "utf8") : l)
  const slice = (l, a, b) => (utf8 ? units(l).subarray(a, b).toString("utf8") : l.slice(a, b))
  const out = []
  let line = 0
  let character = 0
  const d = result.data
  for (let i = 0; i < d.length; i += 5) {
    if (d[i] > 0) character = 0
    line += d[i]
    character += d[i + 1]
    const mods = legend.tokenModifiers.filter((_, bit) => d[i + 4] & (1 << bit))
    out.push({ text: slice(lines[line], character, character + d[i + 2]), type: legend.tokenTypes[d[i + 3]], mods, line, character })
  }
  return out
}

const pick = (tokens, text) => tokens.filter((t) => t.text === text).map((t) => [t.type, t.mods.join(",")])
const labels = (hints) => hints.map((h) => [h.label, h.position.line, h.position.character])
const wholeFile = { start: { line: 0, character: 0 }, end: { line: 999, character: 0 } }

describe("display (UTF-16 positions)", () => {
  let s
  let legend
  before(async () => {
    s = await startServer({ cwd: dir })
    legend = s.init.capabilities.semanticTokensProvider.legend
    s.open(uri, data)
    await s.diagnosticsFor(uri)
  })
  after(async () => {
    await s.stop()
  })

  test("advertises semantic tokens (full + range) with the standard legend, and inlay hints", () => {
    const p = s.init.capabilities.semanticTokensProvider
    assert.equal(p.full, true)
    assert.equal(p.range, true)
    // SPARQL adds variable and function after the RDF types, so their indices stay put.
    assert.deepEqual(legend.tokenTypes, ["namespace", "class", "property", "enumMember", "type", "keyword", "variable", "function"])
    assert.deepEqual(legend.tokenModifiers, ["declaration", "deprecated", "defaultLibrary", "undescribed"])
    assert.equal(s.init.capabilities.inlayHintProvider, true)
  })

  test("tokens classify prefixes, classes, properties, individuals, datatypes and keywords", async () => {
    const t = decode(await s.request("textDocument/semanticTokens/full", { textDocument: { uri } }), legend, data)
    assert.deepEqual(pick(t, "@prefix"), [["keyword", ""]])
    assert.deepEqual(pick(t, "PREFIX"), [["keyword", ""]])
    assert.deepEqual(pick(t, "a"), [["keyword", ""], ["keyword", ""]])
    assert.deepEqual(pick(t, "ex").slice(0, 2), [["namespace", "declaration"], ["namespace", ""]])
    assert.deepEqual(pick(t, "vcard")[0], ["namespace", "declaration"])
    // ex:Pump is an owl:Class in model.ttl.
    assert.deepEqual(pick(t, "Pump"), [["class", ""]])
    // owl:DatatypeProperty / owl:ObjectProperty in model.ttl.
    assert.deepEqual(pick(t, "P0042"), [["property", ""], ["property", ""]])
    assert.deepEqual(pick(t, "locatedIn"), [["property", ""]])
    assert.deepEqual(pick(t, "hasEmail"), [["property", "defaultLibrary"]])
    assert.deepEqual(pick(t, "pump1"), [["enumMember", "declaration"]])
    assert.deepEqual(pick(t, "<http://www.w3.org/2001/XMLSchema#decimal>"), [["type", "defaultLibrary"]])
  })

  test("deprecated vocabulary terms and undescribed own-namespace terms carry modifiers", async () => {
    const t = decode(await s.request("textDocument/semanticTokens/full", { textDocument: { uri } }), legend, data)
    assert.deepEqual(pick(t, "Email"), [["class", "deprecated,defaultLibrary"]])
    // https://example.com/plant# is an own namespace; ex:hall7 is described nowhere.
    assert.deepEqual(pick(t, "hall7"), [["enumMember", "undescribed"]])
  })

  test("tokens are sorted, never overlap and use UTF-16 columns", async () => {
    const t = decode(await s.request("textDocument/semanticTokens/full", { textDocument: { uri } }), legend, data)
    for (let i = 1; i < t.length; i++) {
      const [a, b] = [t[i - 1], t[i]]
      assert.ok(b.line > a.line || b.character >= a.character + a.text.length, `${a.text} overlaps ${b.text}`)
    }
    const cafe = t.find((x) => x.text === "café")
    assert.deepEqual([cafe.type, cafe.mods], ["enumMember", ["declaration"]])
    const after = t.filter((x) => x.line === cafe.line && x.text === "P0042")
    assert.deepEqual(after.map((x) => x.character), [positionOf(data, "ex:café ex:", 11).character])
  })

  test("a range request returns only the tokens in the range", async () => {
    const line = positionOf(data, "    ex:locatedIn", 0).line
    const range = { start: { line, character: 0 }, end: { line, character: 100 } }
    const res = await s.request("textDocument/semanticTokens/range", { textDocument: { uri }, range })
    const t = decode(res, legend, data)
    assert.deepEqual(t.map((x) => x.text), ["ex", "locatedIn", "ex", "hall7"])
    assert.ok(t.every((x) => x.line === line))
  })

  test("inlay hints: the label after an opaque name, from another file; none for readable names", async () => {
    const hints = await s.request("textDocument/inlayHint", { textDocument: { uri }, range: wholeFile })
    const p0042 = positionOf(data, "ex:P0042")
    const second = positionOf(data, "ex:café ex:P0042")
    assert.deepEqual(labels(hints), [
      ["pump pressure", p0042.line, p0042.character],
      ["pump pressure", second.line, second.character],
    ])
    assert.equal(hints[0].paddingLeft, true)
    assert.equal(hints[0].tooltip, "<https://example.com/plant#P0042>")
    assert.equal(hints[0].kind, undefined)
  })

  test("inlay hints only for the requested range", async () => {
    const line = positionOf(data, "ex:café", 0).line
    const range = { start: { line, character: 0 }, end: { line: line + 1, character: 0 } }
    const hints = await s.request("textDocument/inlayHint", { textDocument: { uri }, range })
    assert.equal(hints.length, 1)
    assert.equal(hints[0].position.line, line)
  })

  test("inlay hints: none outside the range asked, and a JSON-LD hint after the closing quote", async () => {
    // A range that ends inside the second ex:P0042: its hint, after it, is out.
    const second = positionOf(data, "ex:café ex:P0042")
    const range = { start: { line: second.line, character: 0 }, end: { line: second.line, character: second.character - 2 } }
    assert.deepEqual(await s.request("textDocument/inlayHint", { textDocument: { uri }, range }), [])
    const json = '{"@context": {"ex": "https://example.com/plant#"}, "@id": "ex:pump1", "ex:P0042": 1}\n'
    const jsonUri = uriOf(path.join(dir, "__inlay.jsonld"))
    s.open(jsonUri, json, "jsonld")
    await s.diagnosticsFor(jsonUri)
    const hints = await s.request("textDocument/inlayHint", { textDocument: { uri: jsonUri }, range: wholeFile })
    s.close(jsonUri)
    const quote = positionOf(json, '"ex:P0042"')
    assert.deepEqual(labels(hints), [["pump pressure", quote.line, quote.character]])
  })

  test("didChangeConfiguration switches labels to all, then off", async () => {
    s.notify("workspace/didChangeConfiguration", { settings: { turtle: { inlayHints: { labels: "all" } } } })
    const all = await s.request("textDocument/inlayHint", { textDocument: { uri }, range: wholeFile })
    const texts = all.map((h) => h.label)
    for (const l of ["Pump", "pump pressure", "located in"]) assert.ok(texts.includes(l), `${l} missing: ${texts}`)
    s.notify("workspace/didChangeConfiguration", { settings: { turtle: { inlayHints: { labels: "off" } } } })
    assert.deepEqual(await s.request("textDocument/inlayHint", { textDocument: { uri }, range: wholeFile }), [])
    s.notify("workspace/didChangeConfiguration", { settings: { turtle: { inlayHints: { labels: "opaque" } } } })
  })

  // A1/S8/S8-6: each run of declarations folds alone, and the `prefixes`
  // symbol covers the first; neither hides the statement between them.
  test("folding ranges: each run of prefix declarations folds alone", async () => {
    const runs = path.join(dir, "runs.ttl")
    const u = uriOf(runs)
    const text = "@prefix a: <urn:a:> .\n# why\n@prefix b: <urn:b:> .\n<urn:s> <urn:p> 1 .\n@prefix c: <urn:c:> .\n@prefix d: <urn:d:> .\n"
    s.open(u, text)
    await s.diagnosticsFor(u)
    const folds = await s.request("textDocument/foldingRange", { textDocument: { uri: u } })
    assert.deepEqual(
      folds.filter((f) => f.kind === "imports").map((f) => [f.startLine, f.endLine]),
      [
        [0, 2],
        [4, 5],
      ],
    )
    const symbols = await s.request("textDocument/documentSymbol", { textDocument: { uri: u } })
    const prefixes = symbols.find((x) => x.name === "prefixes")
    assert.deepEqual([prefixes.range.start.line, prefixes.range.end.line, prefixes.detail], [0, 2, "4"])
    s.close(u)
  })
})

describe("display (UTF-8 positions, initializationOptions)", () => {
  let s
  before(async () => {
    s = await startServer({
      cwd: dir,
      capabilities: { general: { positionEncodings: ["utf-8", "utf-16"] }, workspace: { inlayHint: { refreshSupport: true }, codeLens: { refreshSupport: true } } },
      initializationOptions: { inlayHints: { labels: "all" } },
    })
    s.open(uri, data)
    await s.diagnosticsFor(uri)
  })
  after(async () => {
    await s.stop()
  })

  test("columns and lengths are bytes", async () => {
    assert.equal(s.init.capabilities.positionEncoding, "utf-8")
    const legend = s.init.capabilities.semanticTokensProvider.legend
    const t = decode(await s.request("textDocument/semanticTokens/full", { textDocument: { uri } }), legend, data, true)
    const cafe = t.find((x) => x.text === "café")
    const p = t.find((x) => x.line === cafe.line && x.text === "P0042")
    assert.equal(p.character, Buffer.byteLength("ex:café ex:"))
  })

  test("initializationOptions labels: all; hint positions are bytes", async () => {
    const hints = await s.request("textDocument/inlayHint", { textDocument: { uri }, range: wholeFile })
    assert.ok(hints.some((h) => h.label === "located in"), labels(hints).join(" | "))
    const line = positionOf(data, "ex:café", 0).line
    const h = hints.find((x) => x.position.line === line)
    assert.equal(h.position.character, Buffer.byteLength("ex:café ex:P0042"))
  })

  test("the client is asked to refresh inlay hints and code lenses once the workspace is indexed", async () => {
    for (let i = 0; i < 40 && !s.serverRequests.length; i++) await new Promise((r) => setTimeout(r, 25))
    assert.ok(s.serverRequests.some((r) => r.method === "workspace/inlayHint/refresh"))
    assert.ok(s.serverRequests.some((r) => r.method === "workspace/codeLens/refresh"))
  })
})

// What another open document shows of a file: its labels (inlay hints) and
// whether it uses a term as a predicate (semantic tokens). Neither changes
// a diagnostic, so each has only the display refreshes to follow it.
describe("display follows an edit of another file", () => {
  // The first server request of `method` after `since` requests, within 3 s.
  const refreshed = async (s, method, since) => {
    for (let i = 0; i < 120; i++) {
      if (s.serverRequests.slice(since).some((r) => r.method === method)) return true
      await new Promise((r) => setTimeout(r, 25))
    }
    return false
  }
  // Until the refreshes of the opens went out.
  const settled = (s) => new Promise((r) => setTimeout(r, 700))

  for (const pull of [false, true]) {
    test(`a label edited in one file refreshes the hints of another (${pull ? "pulled" : "pushed"} diagnostics)`, async () => {
      const cwd = tempDir("turtle-display-label-")
      const [a, b] = ["a.ttl", "b.ttl"].map((f) => uriOf(path.join(cwd, f)))
      const label = (v) => `<http://example.org/A> <http://www.w3.org/2000/01/rdf-schema#label> "${v}" .`
      const workspace = { inlayHint: { refreshSupport: true }, ...(pull ? { diagnostics: { refreshSupport: true } } : {}) }
      const s = await startServer({
        cwd,
        capabilities: { workspace, textDocument: pull ? { diagnostic: {} } : {} },
        initializationOptions: { "inlayHints.labels": "all" },
      })
      try {
        const hints = async () =>
          (await s.request("textDocument/inlayHint", { textDocument: { uri: b }, range: wholeFile })).map((h) => h.label)
        const report = (previousResultId) => s.request("textDocument/diagnostic", { textDocument: { uri: b }, previousResultId })
        s.open(a, label("Apple"))
        s.open(b, "<urn:b> <urn:p> <http://example.org/A> .")
        assert.deepEqual(await hints(), ["Apple"])
        await settled(s)
        const first = pull ? await report() : null
        const [requests, publications] = [s.serverRequests.length, s.publications.length]

        s.change(a, label("Pear"))
        assert.ok(await refreshed(s, "workspace/inlayHint/refresh", requests), `new refreshes ${s.serverRequests.length - requests}`)
        assert.deepEqual(await hints(), ["Pear"])
        // A change of what is displayed is no change of any diagnostic.
        assert.deepEqual(s.serverRequests.slice(requests).map((r) => r.method), ["workspace/inlayHint/refresh"])
        assert.deepEqual(s.publications.slice(publications).filter((p) => p.uri === b), [])
        if (pull) assert.equal((await report(first.resultId)).kind, "unchanged")

        // A change of letter case only is a change of the label too.
        const before = s.serverRequests.length
        s.change(a, label("pear"))
        assert.ok(await refreshed(s, "workspace/inlayHint/refresh", before))
        assert.deepEqual(await hints(), ["pear"])
      } finally {
        await s.stop()
        fs.rmSync(cwd, { recursive: true, force: true })
      }
    })
  }

  test("an IRI first used as a predicate in one file is a property in another", async () => {
    const cwd = tempDir("turtle-display-predicate-")
    const [a, b] = ["a.ttl", "b.ttl"].map((f) => uriOf(path.join(cwd, f)))
    const s = await startServer({ cwd, capabilities: { workspace: { semanticTokens: { refreshSupport: true } } } })
    try {
      const legend = s.init.capabilities.semanticTokensProvider.legend
      const aText = "<urn:a> <urn:q> <urn:x> ."
      const kind = async () => {
        const t = decode(await s.request("textDocument/semanticTokens/full", { textDocument: { uri: a } }), legend, aText)
        return t.find((x) => x.text === "<urn:x>").type
      }
      s.open(a, aText)
      s.open(b, "<urn:s> <urn:p> <urn:y> .")
      await s.diagnosticsFor(b)
      await settled(s)
      assert.equal(await kind(), "enumMember")
      const requests = s.serverRequests.length
      s.change(b, "<urn:s> <urn:x> <urn:y> .")
      assert.ok(await refreshed(s, "workspace/semanticTokens/refresh", requests), `new refreshes ${s.serverRequests.length - requests}`)
      assert.equal(await kind(), "property")
    } finally {
      await s.stop()
      fs.rmSync(cwd, { recursive: true, force: true })
    }
  })
})

test("a label and a comment are shown as written", async () => {
  const label = "A](http://evil) <img src=x>"
  const comment = "a_b_c *x*\n\n# h\n[l](command:x)\n1. one\n- two"
  const text =
    "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n" +
    `<http://example.org/T> a rdfs:Class ; rdfs:label ${JSON.stringify(label)} ; rdfs:comment ${JSON.stringify(comment)} .\n` +
    "<http://example.org/x> a <http://example.org/T> .\n"
  const cwd = tempDir("turtle-display-markdown-")
  const uri = uriOf(path.join(cwd, "a.ttl"))
  const s = await startServer({ cwd })
  try {
    s.open(uri, text)
    await s.diagnosticsFor(uri)
    const hover = await s.request("textDocument/hover", { textDocument: { uri }, position: positionOf(text, "<http://example.org/T> .", 3) })
    const value = hover.contents.value
    // Without its escapes, the hover holds the two texts as written.
    const unescaped = value.replace(/\\([!-/:-@[-`{-~])/g, "$1")
    assert.ok(unescaped.includes(`**${label}**`), value)
    assert.ok(unescaped.includes(comment), value)
    // In the Markdown, no character of theirs starts a construct: a link, an
    // image or HTML, emphasis, a heading or a list.
    const body = value.slice(value.indexOf("`\n\n**") + 5, value.lastIndexOf("\n\n_"))
    assert.doesNotMatch(body.replace("**\n\n", "\n\n"), /(^|[^\\])[`*_[\]<>#|~!]|^\d+[.)]|^[-+]/m, value)
  } finally {
    await s.stop()
    fs.rmSync(cwd, { recursive: true, force: true })
  }
})

test("the outline of a subject with many types stays small, and a JSON-LD graph holds its own nodes", async () => {
  const cwd = tempDir("turtle-display-outline-")
  const s = await startServer({ cwd })
  try {
    const ttl = uriOf(path.join(cwd, "many.ttl"))
    const text = Array.from({ length: 1000 }, (_, i) => `<urn:s> a <urn:C${String(i).padStart(4, "0")}> .\n`).join("")
    s.open(ttl, text)
    await s.diagnosticsFor(ttl)
    const syms = await s.request("textDocument/documentSymbol", { textDocument: { uri: ttl } })
    assert.equal(syms.length, 1000)
    assert.equal(syms[0].detail, "urn:C0000, urn:C0001, urn:C0002, … (+997)")
    assert.ok(JSON.stringify(syms).length < 300_000, `${JSON.stringify(syms).length} bytes`)
    const jsonld = uriOf(path.join(cwd, "graph.jsonld"))
    s.open(
      jsonld,
      '{"@context": {"ex": "http://example.org/"}, "@id": "ex:g", "@graph": [{"@id": "ex:a", "ex:p": 1}], "ex:creator": {"@id": "ex:n", "ex:name": "N"}}\n',
      "jsonld",
    )
    await s.diagnosticsFor(jsonld)
    const outline = (await s.request("textDocument/documentSymbol", { textDocument: { uri: jsonld } })).map((x) => [
      x.name,
      (x.children ?? []).map((c) => c.name),
    ])
    assert.deepEqual(outline, [["ex:g", ["ex:a"]], ["ex:n", []]])
  } finally {
    await s.stop()
    fs.rmSync(cwd, { recursive: true, force: true })
  }
})

test("hover on an IRI shows no label taken from an undeclared name", async () => {
  const cwd = tempDir("turtle-display-unresolved-")
  const u = uriOf(path.join(cwd, "a.ttl"))
  const s = await startServer({ cwd })
  try {
    // `ex:` is not declared: the first triple is about no IRI, not <ex:x>.
    const text = 'ex:x <http://www.w3.org/2000/01/rdf-schema#label> "Wrong label" .\n<ex:x> <urn:p> 1 .\n'
    s.open(u, text)
    await s.diagnosticsFor(u)
    const hover = await s.request("textDocument/hover", { textDocument: { uri: u }, position: positionOf(text, "<ex:x>", 2) })
    assert.ok(hover, "a hover")
    assert.ok(!JSON.stringify(hover).includes("Wrong label"), JSON.stringify(hover))
  } finally {
    await s.stop()
    fs.rmSync(cwd, { recursive: true, force: true })
  }
})
