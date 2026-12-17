// SHACL validation on save and after typing pauses. Each test runs in a temporary copy of
// test/fixtures/project (whose data conforms to its shapes) with one more
// data file, data/pump.ttl, that is valid until a test makes it violate
// sdsh:AssetShape's designation pattern.
import { test } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { startServer, tempDir, uriOf, fixtures } from "./lsp-client.mjs"

const GOOD = `# A pump (fragment)
obj:pump-07 a sd:Asset ;
    rdfs:label "Pump 07" ;
    sd:designation "=P07" .
`
const BAD = GOOD.replace('"=P07"', '"P07"')
const MESSAGE = "Every asset needs exactly one designation like =MC2.M05"
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

function workspace(extra = {}) {
  const dir = tempDir("turtle-shacl-")
  fs.cpSync(path.join(fixtures, "project"), dir, { recursive: true })
  fs.writeFileSync(path.join(dir, "data", "pump.ttl"), GOOD)
  for (const [f, text] of Object.entries(extra)) fs.writeFileSync(path.join(dir, f), text)
  return dir
}

async function session(opts = {}, extra) {
  const dir = workspace(extra)
  const s = await startServer({ cwd: dir, ...opts })
  // Requests wait for the initial index, so validation has been scheduled.
  await s.request("workspace/symbol", { query: "" })
  const pump = uriOf(path.join(dir, "data", "pump.ttl"))
  return {
    s,
    dir,
    pump,
    async end() {
      await s.stop()
      fs.rmSync(dir, { recursive: true, force: true })
    },
  }
}

const shacl = (diags) => diags.filter((d) => String(d.code).startsWith("shacl-violation") || d.code === "shacl-skipped")

// Wait until the published diagnostics of `uri` satisfy `ok`.
async function until(s, uri, ok, ms = 5000) {
  const end = Date.now() + ms
  for (;;) {
    const d = await s.diagnosticsFor(uri, ms)
    if (ok(d)) return d
    if (Date.now() > end) throw new Error(`timed out; last diagnostics: ${JSON.stringify(d, null, 1)}`)
    await sleep(25)
  }
}

function save(s, uri, file, text) {
  fs.writeFileSync(file, text)
  s.notify("textDocument/didSave", { textDocument: { uri } })
}

function rangeOf(text, needle) {
  const at = text.indexOf(needle)
  const pos = (off) => {
    const lines = text.slice(0, off).split("\n")
    return { line: lines.length - 1, character: lines.at(-1).length }
  }
  return { start: pos(at), end: pos(at + needle.length) }
}

test("saving a violating file shows the violation on its triple; fixing it clears it", async () => {
  const w = await session()
  const file = path.join(w.dir, "data", "pump.ttl")
  try {
    w.s.open(w.pump, GOOD)
    assert.deepEqual(shacl(await w.s.diagnosticsFor(w.pump)), [])
    w.s.change(w.pump, BAD)
    // Typing validates only once it pauses for a second.
    await sleep(300)
    assert.deepEqual(shacl(await w.s.diagnosticsFor(w.pump)), [])

    save(w.s, w.pump, file, BAD)
    const diags = shacl(await until(w.s, w.pump, (d) => shacl(d).length > 0))
    assert.equal(diags.length, 1, JSON.stringify(diags, null, 1))
    const [d] = diags
    assert.equal(d.code, "shacl-violation")
    assert.equal(d.severity, 1)
    assert.equal(d.message, MESSAGE)
    assert.deepEqual(d.range, rangeOf(BAD, '"P07"'))
    const rel = d.relatedInformation?.[0]
    assert.ok(rel?.location.uri.endsWith("/shapes/asset-shapes.ttl"), JSON.stringify(d))
    assert.match(rel.message, /shape/)

    w.s.change(w.pump, GOOD)
    save(w.s, w.pump, file, GOOD)
    await until(w.s, w.pump, (d) => shacl(d).length === 0)
  } finally {
    await w.end()
  }
})

test("a component message names the path and value when there is no sh:message", async () => {
  const w = await session()
  const file = path.join(w.dir, "data", "pump.ttl")
  try {
    const text = GOOD.replace(" .\n", " ;\n    sd:fillsPosition obj:mill-0517 .\n")
    w.s.open(w.pump, text)
    save(w.s, w.pump, file, text)
    const [d] = shacl(await until(w.s, w.pump, (d) => shacl(d).length > 0))
    assert.equal(d.message, "obj:mill-0517 (sd:fillsPosition of obj:pump-07) is not an instance of sd:Position")
    assert.deepEqual(d.range, rangeOf(text, "obj:mill-0517"))
  } finally {
    await w.end()
  }
})

test("an unresolved import turns a class violation into a warning naming it, until it resolves", async () => {
  const ONTO = `@prefix owl: <http://www.w3.org/2002/07/owl#> .
<http://example.com/site> a owl:Ontology ;
    owl:imports <http://example.invalid/units> .
`
  const w = await session({}, { "site.ttl": ONTO })
  const file = path.join(w.dir, "data", "pump.ttl")
  const site = path.join(w.dir, "site.ttl")
  try {
    const text = GOOD.replace(" .\n", " ;\n    sd:fillsPosition obj:mill-0517 .\n")
    w.s.open(w.pump, text)
    save(w.s, w.pump, file, text)
    const [d] = shacl(await until(w.s, w.pump, (d) => shacl(d).some((x) => x.severity === 2)))
    assert.equal(
      d.message,
      "obj:mill-0517 (sd:fillsPosition of obj:pump-07) is not an instance of sd:Position (may change once these imports resolve: http://example.invalid/units)",
    )
    // The import goes away: the next validation is strict again.
    const resolved = ONTO.replace(" ;\n    owl:imports <http://example.invalid/units>", "")
    const siteUri = uriOf(site)
    w.s.open(siteUri, resolved)
    save(w.s, siteUri, site, resolved)
    const [e] = shacl(await until(w.s, w.pump, (d) => shacl(d).some((x) => x.severity === 1)))
    assert.equal(e.message, "obj:mill-0517 (sd:fillsPosition of obj:pump-07) is not an instance of sd:Position")
  } finally {
    await w.end()
  }
})

test("pull clients get the results after a refresh", async () => {
  const w = await session({
    capabilities: {
      textDocument: { diagnostic: { dynamicRegistration: false } },
      workspace: { diagnostics: { refreshSupport: true } },
    },
  })
  try {
    // The buffer is the file's text: opening it changes no data, so nothing
    // is validated and the first pull has no results. (A buffer that differs
    // from the file is validated at once, racing the pull.)
    w.s.open(w.pump, GOOD)
    const pull = () => w.s.request("textDocument/diagnostic", { textDocument: { uri: w.pump } })
    assert.deepEqual(shacl((await pull()).items), [])
    const refreshes = () => w.s.serverRequests.filter((r) => r.method === "workspace/diagnostic/refresh").length
    // Typed, not saved: a save changes the indexed file, whose own refresh
    // would bring the results as well. Once typing pauses the violation is
    // validated, and the server asks the client to pull again.
    let asked = refreshes()
    w.s.change(w.pump, BAD)
    const end = Date.now() + 5000
    for (;;) {
      while (refreshes() === asked) {
        if (Date.now() > end) throw new Error("no workspace/diagnostic/refresh brought the violation within 5 s")
        await sleep(25)
      }
      asked = refreshes()
      const items = shacl((await pull()).items)
      if (items.length === 0) continue
      assert.equal(items.length, 1, JSON.stringify(items, null, 1))
      assert.equal(items[0].message, MESSAGE)
      break
    }
  } finally {
    await w.end()
  }
})

test("requests are answered while a validation runs", async () => {
  // Every node of a 8,000-node chain is a focus node with an ex:next* path,
  // so validation takes a while (quadratic in the chain).
  let chain = "@prefix ex: <http://example.com/chain/> .\n"
  for (let i = 0; i < 8000; i++) chain += `ex:n${i} ex:next ex:n${i + 1} .\n`
  const shapes = `@prefix ex: <http://example.com/chain/> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
ex:ChainShape sh:targetSubjectsOf ex:next ;
  sh:property [ sh:path [ sh:zeroOrMorePath ex:next ] ; sh:minCount 1 ] .
`
  const w = await session({}, { "chain.ttl": chain, "chain-shapes.ttl": shapes })
  const file = path.join(w.dir, "data", "pump.ttl")
  try {
    w.s.open(w.pump, BAD)
    await w.s.diagnosticsFor(w.pump)
    // The run after the initial index may still be going; start a new one.
    const before = w.s.publications.length
    const validated = () => w.s.publications.slice(before).some((p) => p.uri === w.pump && shacl(p.diagnostics).length > 0)
    save(w.s, w.pump, file, BAD)
    // Ordered, not timed (how fast: latency.test.mjs): every hover is
    // answered before the validation's results are published.
    for (let i = 0; i < 5; i++) {
      await w.s.request("textDocument/hover", { textDocument: { uri: w.pump }, position: { line: 1, character: 3 } })
      assert.equal(validated(), false, `the validation ended before hover ${i} was answered`)
    }
    await until(w.s, w.pump, (d) => shacl(d).length > 0, 20000)
  } finally {
    await w.end()
  }
})

test("over shacl.maxTriples, each file with shapes explains the skip", async () => {
  const w = await session({ initializationOptions: { shacl: { maxTriples: 1 } } })
  try {
    const shapes = uriOf(path.join(w.dir, "shapes", "asset-shapes.ttl"))
    w.s.open(shapes, fs.readFileSync(path.join(w.dir, "shapes", "asset-shapes.ttl"), "utf8"))
    const d = shacl(await until(w.s, shapes, (d) => shacl(d).length > 0))
    assert.equal(d.length, 1)
    assert.equal(d[0].code, "shacl-skipped")
    assert.equal(d[0].severity, 3)
    assert.match(d[0].message, /skipped.*maxTriples/)
    w.s.open(w.pump, BAD)
    assert.deepEqual(shacl(await w.s.diagnosticsFor(w.pump)), [])
  } finally {
    await w.end()
  }
})

test("shacl.maxTriples 0 validates, whatever the size", async () => {
  const w = await session({ initializationOptions: { shacl: { maxTriples: 0 } } })
  try {
    w.s.open(w.pump, BAD)
    const d = shacl(await until(w.s, w.pump, (d) => shacl(d).length > 0))
    assert.deepEqual(d.map((x) => [x.code, x.message]), [["shacl-violation", MESSAGE]])
  } finally {
    await w.end()
  }
})

test("shacl.enabled false: no validation", async () => {
  const w = await session({ initializationOptions: { shacl: { enabled: false } } })
  const file = path.join(w.dir, "data", "pump.ttl")
  try {
    w.s.open(w.pump, BAD)
    save(w.s, w.pump, file, BAD)
    await sleep(500)
    assert.deepEqual(shacl(await w.s.diagnosticsFor(w.pump)), [])
    // Turning it on validates; off again clears.
    w.s.notify("workspace/didChangeConfiguration", { settings: { turtle: { shacl: { enabled: true } } } })
    await until(w.s, w.pump, (d) => shacl(d).length === 1)
    w.s.notify("workspace/didChangeConfiguration", { settings: { turtle: { shacl: { enabled: false } } } })
    await until(w.s, w.pump, (d) => shacl(d).length === 0)
  } finally {
    await w.end()
  }
})

test("TriG datasets are validated with the shared graph but never merged with each other", async () => {
  // Two simulation runs reuse the same IRIs; a third gives one asset two designations.
  const run = (designations) => `{ obj:pump-08 a sd:Asset ;\n    sd:designation ${designations} . }\n`
  const { s, dir, end } = await session({}, {
    "run1.trig": run('"=P08A"'),
    "run2.trig": run('"=P08B"'),
    "run3.trig": run('"=P08A" , "=P08B"'),
  })
  try {
    const open = (f) => {
      const uri = uriOf(path.join(dir, f))
      s.conn.sendNotification("textDocument/didOpen", {
        textDocument: { uri, languageId: "trig", version: 1, text: fs.readFileSync(path.join(dir, f), "utf8") },
      })
      s.notify("textDocument/didSave", { textDocument: { uri } })
      return uri
    }
    const [r1, r2, r3] = ["run1.trig", "run2.trig", "run3.trig"].map(open)
    const d3 = await until(s, r3, (d) => shacl(d).length > 0)
    assert.equal(shacl(d3).length, 1, JSON.stringify(shacl(d3)))
    for (const uri of [r1, r2]) assert.deepEqual(shacl(await s.diagnosticsFor(uri)), [])
  } finally {
    await end()
  }
})

test("a violation that only exists with a dataset merged in is reported in that dataset", async () => {
  // data/pump.ttl (shared) gives obj:pump-07 one designation; this run adds a second.
  const { s, dir, end } = await session({}, { "run4.trig": '{ obj:pump-07 sd:designation "=P07B" . }\n' })
  try {
    const uri = uriOf(path.join(dir, "run4.trig"))
    s.conn.sendNotification("textDocument/didOpen", {
      textDocument: { uri, languageId: "trig", version: 1, text: fs.readFileSync(path.join(dir, "run4.trig"), "utf8") },
    })
    s.notify("textDocument/didSave", { textDocument: { uri } })
    const d = shacl(await until(s, uri, (d) => shacl(d).length > 0))
    assert.equal(d.length, 1, JSON.stringify(d))
    assert.equal(d[0].range.start.line, 0)
    // The shared file on its own conforms.
    s.open(uriOf(path.join(dir, "data", "pump.ttl")), GOOD)
    assert.deepEqual(shacl(await s.diagnosticsFor(uriOf(path.join(dir, "data", "pump.ttl")))), [])
  } finally {
    await end()
  }
})


test("a dataset that mentions a violating shared node does not repeat its violation", async () => {
  // Without a designation: shown on the node, which the dataset also describes.
  const missing = GOOD.replace(' ;\n    sd:designation "=P07" .', " .")
  const run5 = '{ obj:pump-07 rdfs:label "Pump 07, run 5" . }\n'
  const { s, dir, pump, end } = await session({}, { "run5.trig": run5 })
  const file = path.join(dir, "data", "pump.ttl")
  try {
    const uri = uriOf(path.join(dir, "run5.trig"))
    s.conn.sendNotification("textDocument/didOpen", {
      textDocument: { uri, languageId: "trig", version: 1, text: run5 },
    })
    assert.notEqual(missing, GOOD)
    s.open(pump, missing)
    save(s, pump, file, missing)
    const d = shacl(await until(s, pump, (d) => shacl(d).length > 0))
    assert.equal(d.length, 1, JSON.stringify(d))
    assert.equal(d[0].message, MESSAGE)
    assert.deepEqual(shacl(await s.diagnosticsFor(uri)), [])
  } finally {
    await end()
  }
})

test("typing validates the unsaved text once typing pauses; editing back clears it", async () => {
  const w = await session()
  try {
    w.s.open(w.pump, GOOD)
    assert.deepEqual(shacl(await w.s.diagnosticsFor(w.pump)), [])
    w.s.change(w.pump, BAD)
    const diags = shacl(await until(w.s, w.pump, (d) => shacl(d).length > 0, 5000))
    assert.equal(diags.length, 1)
    assert.equal(diags[0].message, MESSAGE)
    w.s.change(w.pump, GOOD)
    await until(w.s, w.pump, (d) => shacl(d).length === 0, 5000)
  } finally {
    await w.end()
  }
})

test("a burst of edits is validated once, after it ends", async () => {
  const w = await session()
  try {
    w.s.open(w.pump, GOOD)
    assert.deepEqual(shacl(await w.s.diagnosticsFor(w.pump)), [])
    const from = w.s.publications.length
    // Alternate between violating and conforming text, ending violating: a
    // validation during the burst would leave a violation on every later
    // publication.
    for (let i = 0; i < 20; i++) {
      w.s.change(w.pump, i % 2 === 0 ? GOOD : BAD)
      await sleep(50)
    }
    const burstEnd = performance.now()
    await until(w.s, w.pump, (d) => shacl(d).length > 0, 5000)
    await sleep(1500)
    const withViolation = w.s.publications
      .slice(from)
      .filter((p) => p.uri === w.pump && shacl(p.diagnostics).length > 0)
    assert.equal(withViolation.length, 1, `${withViolation.length} publications with the violation`)
    assert.ok(withViolation[0].at - burstEnd > 800, `validated ${(withViolation[0].at - burstEnd).toFixed(0)} ms after the burst`)
  } finally {
    await w.end()
  }
})

test("shacl.onType false: typing does not validate, saving does", async () => {
  const w = await session({ initializationOptions: { shacl: { onType: false } } })
  const file = path.join(w.dir, "data", "pump.ttl")
  try {
    w.s.open(w.pump, GOOD)
    assert.deepEqual(shacl(await w.s.diagnosticsFor(w.pump)), [])
    w.s.change(w.pump, BAD)
    await sleep(1500)
    assert.deepEqual(shacl(await w.s.diagnosticsFor(w.pump)), [])
    save(w.s, w.pump, file, BAD)
    await until(w.s, w.pump, (d) => shacl(d).length > 0)
  } finally {
    await w.end()
  }
})

test("after an edit above it, a violation is published on its own line, and none past the end of the text", async () => {
  const w = await session({ initializationOptions: { shacl: { onType: false } } })
  const file = path.join(w.dir, "data", "pump.ttl")
  try {
    w.s.open(w.pump, BAD)
    save(w.s, w.pump, file, BAD)
    const [first] = shacl(await until(w.s, w.pump, (d) => shacl(d).length > 0))
    const line = first.range.start.line
    assert.equal(BAD.split("\n")[line].slice(first.range.start.character, first.range.end.character), '"P07"')
    // A line above: the violation is one line down, on the same text.
    w.s.edit(w.pump, { start: { line: 0, character: 0 }, end: { line: 0, character: 0 } }, "# one more line\n")
    const moved = shacl(await w.s.diagnosticsFor(w.pump))
    assert.deepEqual(
      moved.map((d) => d.range),
      [{ start: { ...first.range.start, line: line + 1 }, end: { ...first.range.end, line: line + 1 } }],
    )
    // Its statement deleted (all but the comment lines): the violation goes with it.
    const lines = BAD.split("\n").length
    w.s.edit(w.pump, { start: { line: 2, character: 0 }, end: { line: lines, character: 0 } }, "")
    assert.deepEqual(shacl(await w.s.diagnosticsFor(w.pump)), [])
  } finally {
    await w.end()
  }
})

// Five pumps, each with a designation that breaks the shape: the result is
// on the designation's value.
const PUMP_SHAPES = `@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix ex: <http://example.org/> .
ex:PumpShape a sh:NodeShape ; sh:targetClass ex:Pump ;
  sh:property [ sh:path ex:designation ; sh:pattern "^=" ] .
`
const pumps = (n) =>
  "@prefix ex: <http://example.org/> .\n" +
  Array.from({ length: n }, (_, i) => `\nex:pump${i} a ex:Pump ;\n    ex:label "Pump ${i}" ;\n    ex:designation "P${i}" .\n`).join("")

// A server over the shapes and `text` as data.ttl, the document open; its
// SHACL results once there are `count`.
async function pumpServer(text, count, opts = {}) {
  const dir = tempDir("turtle-shacl-pumps-")
  fs.writeFileSync(path.join(dir, "shapes.ttl"), PUMP_SHAPES)
  fs.writeFileSync(path.join(dir, "data.ttl"), text)
  const s = await startServer({ cwd: dir, ...opts })
  await s.request("workspace/symbol", { query: "" })
  const uri = uriOf(path.join(dir, "data.ttl"))
  const end = async () => {
    await s.stop()
    fs.rmSync(dir, { recursive: true, force: true })
  }
  try {
    s.open(uri, text)
    const results = shacl(await until(s, uri, (d) => shacl(d).length === count))
    return { s, dir, uri, results, end }
  } catch (e) {
    await end()
    throw e
  }
}

test("whatever is typed, every published SHACL result is where a fresh run puts it, or absent", async () => {
  const seed = Number(process.env.SHACL_EDIT_SEED ?? 20261216)
  let state = seed
  const random = (n) => {
    // mulberry32
    state = (state + 0x6d2b79f5) | 0
    let t = Math.imul(state ^ (state >>> 15), 1 | state)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return (((t ^ (t >>> 14)) >>> 0) % n)
  }
  let text = pumps(5)
  const w = await pumpServer(text, 5, { initializationOptions: { shacl: { onType: false } } })
  const key = (d) => JSON.stringify(d.range)
  // The pumps whose flagged value an edit changed: their result may be absent.
  const touched = new Set()
  const log = []
  try {
    for (let step = 0; step < 24; step++) {
      const lines = text.split("\n")
      const left = lines.flatMap((l, i) => (/^ex:pump\d+ a /.test(l) ? [i] : []))
      const first = left[random(left.length)]
      const id = Number(/^ex:pump(\d+)/.exec(lines[first])[1])
      // Its label's line and its designation's: lines may have come between.
      const labelled = lines.findIndex((l, i) => i > first && l.includes("ex:label"))
      const flagged = lines.findIndex((l, i) => i > first && l.includes("ex:designation"))
      // The flagged value, with its language tag when it has one.
      const written = /"P[^"]*"(@en)?/.exec(lines[flagged])
      const value = { line: flagged, character: written.index }
      const valueEnd = { line: flagged, character: written.index + written[0].length }
      const inside = { line: flagged, character: written.index + 2 }
      const at = (p, insert) => [{ start: p, end: p }, insert]
      const lineStart = (line) => ({ line, character: 0 })
      const kinds = [
        () => at(lineStart(random(lines.length)), `# step ${step}\n`),
        () => at(lineStart(random(lines.length)), "\n"),
        // A statement above this pump's, which starts as it does.
        () => at(lineStart(first), `ex:other${step} ex:label "o" .\n`),
        () => at({ line: labelled, character: lines[labelled].lastIndexOf('"') }, "x"),
        // Beside the flagged value, with white space between.
        () => at(valueEnd, " "),
        () => at(value, " "),
        () => at({ line: flagged, character: lines[flagged].length }, " # more"),
        // Inside the flagged value, and against it (a language tag, once).
        () => (touched.add(id), at(inside, "x")),
        () => (touched.add(id), written[1] ? at(inside, "y") : at(valueEnd, "@en")),
        // The whole statement, while more than two are left.
        () => (left.length > 2 ? [{ start: lineStart(first), end: lineStart(flagged + 1) }, ""] : at(lineStart(0), "\n")),
        // The line break of an empty line above it becomes a space, and a
        // space a line break: no byte moves, the lines after do.
        () => (first >= 2 && lines[first - 1] === "" ? [{ start: { line: first - 2, character: lines[first - 2].length }, end: lineStart(first - 1) }, " "] : at(lineStart(0), "\n")),
        () => (lines[labelled].startsWith(" ") ? [{ start: lineStart(labelled), end: { line: labelled, character: 1 } }, "\n"] : at(lineStart(labelled), "\n")),
      ]
      const kind = random(kinds.length)
      const [range, insert] = kinds[kind]()
      log.push(`${kind}@${range.start.line}:${range.start.character}`)
      const offset = (p) => lines.slice(0, p.line).reduce((n, l) => n + l.length + 1, 0) + p.character
      text = text.slice(0, offset(range.start)) + insert + text.slice(offset(range.end))
      w.s.edit(w.uri, range, insert)
      const published = shacl(await w.s.diagnosticsFor(w.uri).catch((e) => Promise.reject(new Error(`${log.join(" ")}: ${e.message}\n${w.s.stderr}`))))

      const now = text.split("\n")
      const count = now.filter((l) => /^ex:pump\d+ a /.test(l)).length
      const fresh = await pumpServer(text, count)
      await fresh.end()
      const where = `SHACL_EDIT_SEED=${seed}, step ${step} (${log.join(" ")})`
      const expected = new Set(fresh.results.map(key))
      for (const d of published) assert.ok(expected.has(key(d)), `${where}: a result at ${key(d)}, where a fresh run has none`)
      // A result no edit touched is still there.
      const shown = new Set(published.map(key))
      for (const d of fresh.results) {
        let line = d.range.start.line
        while (!/^ex:pump\d+ a /.test(now[line])) line--
        const pump = Number(/^ex:pump(\d+)/.exec(now[line])[1])
        assert.ok(touched.has(pump) || shown.has(key(d)), `${where}: the result of ex:pump${pump} is gone`)
      }
      if (step === 23) {
        // A save validates again: the list is complete.
        save(w.s, w.uri, path.join(w.dir, "data.ttl"), text)
        const all = await until(w.s, w.uri, (d) => shacl(d).length === count)
        assert.deepEqual(shacl(all).map(key).sort(), [...expected].sort(), where)
      }
    }
  } finally {
    await w.end()
  }
})

// The test client answers window/workDoneProgress/create with null (success).
const PROGRESS = { window: { workDoneProgress: true } }

// The progress of each token: { title, end } (end is the end message, or
// true without one), in the order begun.
function progressByToken(s) {
  const by = new Map()
  for (const { token, value } of s.progress) {
    if (value.kind === "begin") by.set(token, { title: value.title, end: undefined })
    else if (value.kind === "end" && by.has(token)) by.get(token).end = value.message ?? true
  }
  return by
}

test("progress: indexing is created, begun and ended", async () => {
  const w = await session({ capabilities: PROGRESS })
  try {
    const created = w.s.serverRequests
      .filter((r) => r.method === "window/workDoneProgress/create")
      .map((r) => r.params.token)
    // begin goes out once the client has answered create: wait for the end.
    const indexed = () => [...progressByToken(w.s)].find(([, p]) => /index/i.test(p.title) && p.end)
    for (let i = 0; i < 100 && !indexed(); i++) await sleep(20)
    const indexing = indexed()
    assert.ok(indexing, JSON.stringify(w.s.progress))
    assert.ok(created.includes(indexing[0]), "token created before use")
    assert.match(String(indexing[1].end), /\d+ files?/)
  } finally {
    await w.end()
  }
})

const CHAIN_SHAPES = `@prefix ex: <http://example.com/chain/> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
ex:ChainShape sh:targetSubjectsOf ex:next ;
  sh:property [ sh:path [ sh:zeroOrMorePath ex:next ] ; sh:minCount 1 ] .
`
function chain() {
  let text = "@prefix ex: <http://example.com/chain/> .\n"
  for (let i = 0; i < 8000; i++) text += `ex:n${i} ex:next ex:n${i + 1} .\n`
  return text
}

test("progress: a slow SHACL run reports begin and ends with a count", async () => {
  const w = await session({ capabilities: PROGRESS }, { "chain.ttl": chain(), "chain-shapes.ttl": CHAIN_SHAPES })
  const file = path.join(w.dir, "data", "pump.ttl")
  try {
    w.s.open(w.pump, BAD)
    save(w.s, w.pump, file, BAD)
    await until(w.s, w.pump, (d) => shacl(d).length > 0, 20000)
    await sleep(100)
    const runs = [...progressByToken(w.s).values()].filter((p) => /SHACL/.test(p.title))
    assert.ok(runs.length > 0, JSON.stringify(w.s.progress))
    assert.ok(
      runs.some((p) => /^\d+ errors? in \d+ files?$/.test(p.end)),
      JSON.stringify(runs)
    )
    // No pop-ups.
    assert.ok(!w.s.serverRequests.some((r) => r.method === "window/showMessageRequest"))
  } finally {
    await w.end()
  }
})

test("progress: none without the client capability", async () => {
  const w = await session({}, { "chain.ttl": chain(), "chain-shapes.ttl": CHAIN_SHAPES })
  const file = path.join(w.dir, "data", "pump.ttl")
  try {
    w.s.open(w.pump, BAD)
    save(w.s, w.pump, file, BAD)
    await until(w.s, w.pump, (d) => shacl(d).length > 0, 20000)
    assert.deepEqual(w.s.progress, [])
    assert.ok(!w.s.serverRequests.some((r) => r.method === "window/workDoneProgress/create"))
  } finally {
    await w.end()
  }
})

test("progress: nothing is sent for a token the client refuses", async () => {
  const w = await session({
    capabilities: PROGRESS,
    onRequest: (method) => {
      if (method === "window/workDoneProgress/create") throw new Error("no progress here")
      return null
    },
  })
  try {
    assert.ok(w.s.serverRequests.some((r) => r.method === "window/workDoneProgress/create"))
    await sleep(200)
    assert.deepEqual(w.s.progress, [])
  } finally {
    await w.end()
  }
})

// A shape's path nested 20,000 steps deep (flat triples, so the file itself is
// not nested) cannot be read: the shape is not validated, and says so.
const nestedPath = (steps) => {
  let text = `@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix ex: <http://example.com/> .
ex:PathShape${steps} sh:targetNode ex:a${steps} ;
    sh:property [ sh:path _:b0 ; sh:minCount 1 ] .
ex:a${steps} ex:other 1 .
`
  for (let i = 0; i < steps; i++) text += `_:b${i} sh:inversePath _:b${i + 1} .\n`
  return text + `_:b${steps} sh:inversePath ex:p .\n`
}
const invalidPath = (diags) => diags.filter((d) => d.code === "shacl-invalid-path")

test("a path too deep to read is an error on its shape; a short one validates", async () => {
  const deep = nestedPath(20000)
  const short = nestedPath(10)
  const w = await session({}, { "deep-shape.ttl": deep, "short-shape.ttl": short })
  try {
    const deepUri = uriOf(path.join(w.dir, "deep-shape.ttl"))
    w.s.open(deepUri, deep)
    const [d] = invalidPath(await until(w.s, deepUri, (d) => invalidPath(d).length > 0, 10000))
    assert.equal(d.severity, 1)
    assert.equal(deep.split("\n")[d.range.start.line].trim().startsWith("sh:property"), true, JSON.stringify(d.range))
    // 11 steps are read: the missing value is a violation, not a path error.
    const shortUri = uriOf(path.join(w.dir, "short-shape.ttl"))
    w.s.open(shortUri, short)
    const diags = await until(w.s, shortUri, (d) => shacl(d).length > 0, 10000)
    assert.deepEqual(invalidPath(diags), [])
  } finally {
    await w.end()
  }
})

test("an .ofn file's data is validated against the shapes: closed, in workspace diagnostics; open, on save, at its assertion's object", async () => {
  const ofn = (designation) => `Prefix(sd:=<https://ontology.example.com/plant/core/>)
Prefix(rdfs:=<http://www.w3.org/2000/01/rdf-schema#>)
Ontology(
ClassAssertion(sd:Asset <https://data.example.com/plant/obj/pump-08>)
AnnotationAssertion(rdfs:label <https://data.example.com/plant/obj/pump-08> "Pump 08")
DataPropertyAssertion(sd:designation <https://data.example.com/plant/obj/pump-08> "${designation}")
)
`
  const w = await session({ initializationOptions: { diagnostics: { workspace: true } } }, { "data/pump-08.ofn": ofn("P08") })
  const file = path.join(w.dir, "data", "pump-08.ofn")
  const uri = uriOf(file)
  try {
    const closed = shacl(await until(w.s, uri, (d) => shacl(d).length > 0, 10000))
    assert.deepEqual(closed.map((d) => [d.code, d.message]), [["shacl-violation", MESSAGE]])
    // On the assertion of the value, line 6.
    assert.equal(closed[0].range.start.line, 5, JSON.stringify(closed))
    // Open with its own language id; a fix on disk clears it.
    w.s.open(uri, ofn("P08"), "ofn")
    w.s.change(uri, ofn("=P08"))
    save(w.s, uri, file, ofn("=P08"))
    await until(w.s, uri, (d) => shacl(d).length === 0, 10000)
  } finally {
    await w.end()
  }
})

test("an .owx file's data is validated against the shapes: closed, in workspace diagnostics; open, on save, at its assertion's object", async () => {
  const owx = (designation) => `<?xml version="1.0"?>
<Ontology xmlns="http://www.w3.org/2002/07/owl#">
<Prefix name="sd" IRI="https://ontology.example.com/plant/core/"/>
<Prefix name="rdfs" IRI="http://www.w3.org/2000/01/rdf-schema#"/>
<ClassAssertion><Class abbreviatedIRI="sd:Asset"/><NamedIndividual IRI="https://data.example.com/plant/obj/pump-08"/></ClassAssertion>
<AnnotationAssertion><AnnotationProperty abbreviatedIRI="rdfs:label"/><IRI>https://data.example.com/plant/obj/pump-08</IRI><Literal>Pump 08</Literal></AnnotationAssertion>
<DataPropertyAssertion><DataProperty abbreviatedIRI="sd:designation"/><NamedIndividual IRI="https://data.example.com/plant/obj/pump-08"/><Literal>${designation}</Literal></DataPropertyAssertion>
</Ontology>
`
  const w = await session({ initializationOptions: { diagnostics: { workspace: true } } }, { "data/pump-08.owx": owx("P08") })
  const file = path.join(w.dir, "data", "pump-08.owx")
  const uri = uriOf(file)
  try {
    const closed = shacl(await until(w.s, uri, (d) => shacl(d).length > 0, 10000))
    assert.deepEqual(closed.map((d) => [d.code, d.message]), [["shacl-violation", MESSAGE]])
    // On the assertion's object, the Literal element of line 7.
    assert.deepEqual(closed[0].range, rangeOf(owx("P08"), "<Literal>P08</Literal>"), JSON.stringify(closed))
    // Open with XML's language id; a fix on disk clears it.
    w.s.open(uri, owx("P08"), "xml")
    w.s.change(uri, owx("=P08"))
    save(w.s, uri, file, owx("=P08"))
    await until(w.s, uri, (d) => shacl(d).length === 0, 10000)
  } finally {
    await w.end()
  }
})

test("an .owl file's data is validated against the shapes: closed, in workspace diagnostics; open as XML, on save, at its element's line", async () => {
  const owl = (designation) => `<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
     xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#"
     xmlns:sd="https://ontology.example.com/plant/core/">
    <sd:Asset rdf:about="https://data.example.com/plant/obj/pump-08">
        <rdfs:label>Pump 08</rdfs:label>
        <sd:designation>${designation}</sd:designation>
    </sd:Asset>
</rdf:RDF>
`
  const w = await session({ initializationOptions: { diagnostics: { workspace: true } } }, { "data/pump-08.owl": owl("P08") })
  const file = path.join(w.dir, "data", "pump-08.owl")
  const uri = uriOf(file)
  try {
    const closed = shacl(await until(w.s, uri, (d) => shacl(d).length > 0, 10000))
    assert.deepEqual(closed.map((d) => [d.code, d.message]), [["shacl-violation", MESSAGE]])
    // At the tag the triple ends at: the property element, on line 7.
    assert.equal(closed[0].range.start.line, 6, JSON.stringify(closed))
    // The web editor opens it with XML's language id; a fix on disk clears it.
    w.s.open(uri, owl("P08"), "xml")
    w.s.change(uri, owl("=P08"))
    save(w.s, uri, file, owl("=P08"))
    await until(w.s, uri, (d) => shacl(d).length === 0, 10000)
  } finally {
    await w.end()
  }
})

// The message oracle (tickets 15, 16 and 19): the same data in Turtle,
// JSON-LD and OWL Functional syntax gets the same message text for a
// literal with a combining mark, typed literals and a computed SPARQL value.
test("a message reads the same in Turtle, JSON-LD and OWL Functional syntax", async () => {
  const SHAPES = `@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix ex: <http://example.org/> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
ex:S a sh:NodeShape ; sh:targetClass ex:C ;
  sh:property [ sh:path ex:label ; sh:in ( "x" ) ] ;
  sh:property [ sh:path ex:size ; sh:maxInclusive 5 ] ;
  sh:property [ sh:path ex:code ; sh:datatype xsd:string ] ;
  sh:sparql [ sh:select "SELECT $this ?value WHERE { $this <http://example.org/label> ?l . BIND (CONCAT(STR(?l), \\"!\\") AS ?value) }" ] .
`
  const label = "été"
  const data = {
    "data.ttl": `@prefix ex: <http://example.org/> .
@prefix xsd: <http://www.w3.org/2001/XMLSchema#> .
ex:b a ex:C ; ex:label "${label}" ; ex:size "7.50"^^xsd:decimal ; ex:code "A1"^^ex:Code .
`,
    "data.jsonld": JSON.stringify({
      "@context": { ex: "http://example.org/", xsd: "http://www.w3.org/2001/XMLSchema#" },
      "@id": "ex:b",
      "@type": "ex:C",
      "ex:label": label,
      "ex:size": { "@value": "7.50", "@type": "xsd:decimal" },
      "ex:code": { "@value": "A1", "@type": "ex:Code" },
    }),
    "data.ofn": `Prefix(ex:=<http://example.org/>)
Prefix(xsd:=<http://www.w3.org/2001/XMLSchema#>)
Ontology(
ClassAssertion(ex:C ex:b)
DataPropertyAssertion(ex:label ex:b "${label}")
DataPropertyAssertion(ex:size ex:b "7.50"^^xsd:decimal)
DataPropertyAssertion(ex:code ex:b "A1"^^ex:Code)
)
`,
  }
  const messages = {}
  for (const [name, text] of Object.entries(data)) {
    const dir = tempDir("turtle-shacl-message-")
    fs.writeFileSync(path.join(dir, "shapes.ttl"), SHAPES)
    fs.writeFileSync(path.join(dir, name), text)
    const s = await startServer({ cwd: dir, initializationOptions: { diagnostics: { workspace: true } } })
    try {
      const uri = uriOf(path.join(dir, name))
      const found = shacl(await until(s, uri, (d) => shacl(d).length >= 4, 10000))
      messages[name] = found.map((d) => d.message).sort()
    } finally {
      await s.stop()
      fs.rmSync(dir, { recursive: true, force: true })
    }
  }
  const turtle = messages["data.ttl"]
  assert.equal(turtle.length, 4, JSON.stringify(messages, null, 1))
  const all = turtle.join("\n")
  // Written as Turtle reads it: the text as it is, a typed literal with its datatype.
  assert.ok(all.includes(`"${label}"`), all)
  assert.ok(all.includes(`"${label}!"`), all)
  assert.ok(all.includes('"A1"^^ex:Code'), all)
  assert.ok(!all.includes("\\u"), all)
  assert.deepEqual(messages["data.jsonld"], turtle)
  assert.deepEqual(messages["data.ofn"], turtle)
})
