// The page's LSP host (lsp-host.js) in Node with the real engine wrapped so
// that it crashes on demand: ranged edits are tracked, and after a crash a
// fresh server gets the open documents as they are now.
import { test } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import path from "node:path"
import { fileURLToPath } from "node:url"
import { createEngine } from "../app/engine.js"
import { EmbeddedServer, plan, track } from "../app/lsp-host.js"
import { work } from "../app/text.js"
import { LspClient, currentSettings } from "../app/editor-lsp.js"

const wasm = fs.readFileSync(path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "app", "engine.wasm"))
const URI = "file:///work/a.ttl"
const TEXT = "@prefix ex: <https://e.org/> .\n\nex:a ex:b ex:c .\n"

test("ranged edits are kept, and a crash restarts the server with the documents as edited", async () => {
  const real = await createEngine(wasm)
  let crashNext = false
  const engine = {
    calls: [],
    call(op, payload) {
      this.calls.push({ op, payload })
      if (crashNext && op === "lsp") {
        crashNext = false
        throw Object.assign(new Error("unreachable"), { crashed: true })
      }
      return real.call(op, payload)
    },
  }
  const crashes = []
  const host = new EmbeddedServer(engine, { crash: (e) => crashes.push(e.message) })
  await host.initialize({ processId: null, rootUri: null, capabilities: {} })
  host.notify("workspace/didChangeConfiguration", { settings: { turtle: { inlayHints: { labels: "all" } } } })
  host.notify("textDocument/didOpen", { textDocument: { uri: URI, languageId: "turtle", version: 1, text: TEXT } })
  // Insert a broken statement at line 3, then fix a word on line 2 by range.
  host.notify("textDocument/didChange", {
    textDocument: { uri: URI, version: 2 },
    contentChanges: [{ range: { start: { line: 3, character: 0 }, end: { line: 3, character: 0 } }, text: "ex:x ex:y .\n" }],
  })
  host.notify("textDocument/didChange", {
    textDocument: { uri: URI, version: 3 },
    contentChanges: [{ range: { start: { line: 2, character: 8 }, end: { line: 2, character: 14 } }, text: "ex:dd" }],
  })
  const want = "@prefix ex: <https://e.org/> .\n\nex:a ex:ex:dd .\nex:x ex:y .\n"
  assert.equal(host.open.get(URI).text, want)
  await host.settle()
  const before = host.diagnostics(URI).map((d) => [d.range.start.line, d.message])

  crashNext = true
  await assert.rejects(host.request("textDocument/hover", { textDocument: { uri: URI }, position: { line: 0, character: 1 } }), /unreachable/)
  assert.equal(crashes.length, 1)
  await host.settle()
  // The fresh server has the edited text, and nothing the host keeps beside it.
  const replayed = engine.calls.flatMap((c) => c.payload.messages ?? []).filter((m) => m.method === "textDocument/didOpen").at(-1)
  assert.deepEqual(replayed.params.textDocument, { uri: URI, languageId: "turtle", version: 3, text: want })
  // Same diagnostics, and it answers again.
  assert.deepEqual(host.diagnostics(URI).map((d) => [d.range.start.line, d.message]), before)
  assert.ok(before.some(([line]) => line === 3), JSON.stringify(before))
  const fmt = await host.request("textDocument/formatting", { textDocument: { uri: URI }, options: { tabSize: 4, insertSpaces: true } })
  assert.ok(Array.isArray(fmt))
  // The settings came back too.
  assert.deepEqual(host.config, { settings: { turtle: { inlayHints: { labels: "all" } } } })
  assert.equal(engine.calls.filter((c) => c.op === "lsp" && c.payload.messages.some((m) => m.method === "workspace/didChangeConfiguration")).length, 2)
})

test("a document that crashes the replay too is left out, and the server keeps working for the others", async () => {
  const real = await createEngine(wasm)
  let crashNext = false
  // Once armed, opening a document that holds POISON crashes the engine.
  let armed = false
  const poisoned = (messages) =>
    messages.some((m) => m.method === "textDocument/didOpen" && m.params.textDocument.text.includes("POISON"))
  const engine = {
    call(op, payload) {
      if (op === "lsp" && (crashNext || (armed && poisoned(payload.messages)))) {
        crashNext = false
        throw Object.assign(new Error("unreachable"), { crashed: true })
      }
      return real.call(op, payload)
    },
  }
  const crashes = []
  const host = new EmbeddedServer(engine, { crash: (e) => crashes.push(e) })
  await host.initialize({ processId: null, rootUri: null, capabilities: {} })
  const [a, b, c] = ["a", "b", "c"].map((n) => `file:///work/${n}.ttl`)
  host.notify("textDocument/didOpen", { textDocument: { uri: a, languageId: "turtle", version: 1, text: TEXT } })
  host.notify("textDocument/didOpen", { textDocument: { uri: b, languageId: "turtle", version: 1, text: "# POISON\n" + TEXT } })
  host.notify("textDocument/didOpen", { textDocument: { uri: c, languageId: "turtle", version: 1, text: "ex:x ex:y .\n" } })
  await host.settle()
  // Where and what, not the data (it counts the files using a namespace).
  const seen = (uri) => host.diagnostics(uri).map((d) => [d.range.start.line, d.message])
  const before = { a: seen(a), c: seen(c) }
  assert.ok(before.c.length > 0)

  armed = true
  crashNext = true
  await assert.rejects(host.request("textDocument/hover", { textDocument: { uri: a }, position: { line: 0, character: 1 } }), /unreachable/)
  assert.equal(crashes.length, 1)
  assert.equal(crashes[0].state, "dropped")
  assert.deepEqual(crashes[0].dropped, [b])
  assert.deepEqual([...host.open.keys()], [a, c])
  await host.settle()
  assert.deepEqual(seen(a), before.a)
  assert.deepEqual(seen(c), before.c)
  assert.deepEqual(host.diagnostics(b), [])
  const fmt = await host.request("textDocument/formatting", { textDocument: { uri: c }, options: { tabSize: 4, insertSpaces: true } })
  assert.ok(Array.isArray(fmt))
  assert.equal(crashes.length, 1)
})

test("stop ends the server's timers: settle resolves and no step runs after it, however often it is called", async () => {
  const real = await createEngine(wasm)
  let ticks = 0
  const engine = {
    call(op, payload) {
      if (op === "lsp_tick") ticks++
      return real.call(op, payload)
    },
  }
  const host = new EmbeddedServer(engine)
  await host.initialize({ processId: null, rootUri: null, capabilities: {} })
  host.notify("textDocument/didOpen", { textDocument: { uri: URI, languageId: "turtle", version: 1, text: TEXT } })
  assert.ok(host.timer, "the open document has a timer pending")
  const settled = host.settle()
  host.stop()
  host.stop()
  await settled
  await host.settle()
  await new Promise((r) => setTimeout(r, 1500))
  assert.equal(ticks, 0, "no timer ran after stop")
})

test("crashes that a restart does not stop (a timer) turn the server off instead of looping", async () => {
  const real = await createEngine(wasm)
  // Once armed, every timer step crashes, whatever is open, as a SHACL run
  // that panics after each pause in typing would.
  let armed = false
  let ticks = 0
  const engine = {
    call(op, payload) {
      if (op === "lsp_tick") ticks++
      if (armed && op === "lsp_tick") throw Object.assign(new Error("panic in a timer"), { crashed: true })
      return real.call(op, payload)
    },
  }
  const crashes = []
  const host = new EmbeddedServer(engine, { crash: (e) => crashes.push(e) })
  await host.initialize({ processId: null, rootUri: null, capabilities: {} })
  host.notify("textDocument/didOpen", { textDocument: { uri: URI, languageId: "turtle", version: 1, text: TEXT } })
  await host.settle()
  armed = true
  for (let i = 0; i < 5; i++) host.run("lsp_tick", {})
  assert.deepEqual(crashes.map((e) => e.state), ["restarted", "restarted", "off", "off", "off"].slice(0, crashes.length))
  assert.equal(crashes[2].state, "off")
  assert.deepEqual(crashes[2].dropped, [URI])
  // Off: nothing is open, so no timer is due and nothing crashes on its own.
  assert.equal(host.open.size, 0)
  const before = ticks
  await new Promise((r) => setTimeout(r, 1500))
  assert.equal(ticks, before, "no timer runs while the server is off")
  // It still answers.
  assert.ok(await host.request("textDocument/hover", { textDocument: { uri: URI }, position: { line: 2, character: 1 } }).then(() => true, () => true))
})

// ---- a burst of edits is one analysis ----------------------------------------------

// The real engine, counting its calls.
async function counted() {
  const real = await createEngine(wasm)
  const engine = { calls: [], call: (op, payload) => (engine.calls.push(op), real.call(op, payload)) }
  return engine
}
const edit = (i) => ({
  textDocument: { uri: URI, version: 2 + i },
  contentChanges: [{ range: { start: { line: 3 + i, character: 0 }, end: { line: 3 + i, character: 0 } }, text: `ex:s${i} nope:p ex:o${i} .\n` }],
})

test("50 queued edits go to the engine in one call and publish as one edit does", async () => {
  const run = async (burst, n = 50) => {
    const engine = await counted()
    const published = []
    const host = new EmbeddedServer(engine, { diagnostics: (uri, list) => published.push(list.length) })
    await host.initialize({ processId: null, rootUri: null, capabilities: {} })
    host.notify("textDocument/didOpen", { textDocument: { uri: URI, languageId: "turtle", version: 1, text: TEXT } })
    await host.settle()
    const before = { calls: engine.calls.filter((op) => op === "lsp").length, published: published.length }
    const send = () => {
      for (let i = 0; i < n; i++) host.notify("textDocument/didChange", edit(i))
    }
    if (burst) host.batch(send)
    else send()
    await host.settle()
    return {
      calls: engine.calls.filter((op) => op === "lsp").length - before.calls,
      published: published.length - before.published,
      text: host.open.get(URI).text,
      version: host.open.get(URI).version,
      diagnostics: host.diagnostics(URI).map((d) => [d.range.start.line, d.message]),
    }
  }
  const one = await run(true)
  const each = await run(false)
  const single = await run(false, 1)
  assert.equal(one.calls, 1)
  assert.equal(each.calls, 50)
  // As many publications as one edit gives (the step's, then the timer's),
  // where an engine call for each edit publishes after each.
  assert.equal(one.published, single.published)
  assert.ok(each.published >= 50, `${each.published}`)
  // The same document and the same problems either way.
  assert.equal(one.text, each.text)
  assert.equal(one.version, 51)
  assert.deepEqual(one.diagnostics, each.diagnostics)
  assert.equal(one.diagnostics.length, 50)
})

test("a batch keeps the order of its messages, and a full text drops the edits before it", async () => {
  const engine = await counted()
  const sent = []
  const host = new EmbeddedServer({ call: (op, p) => (sent.push(p), engine.call(op, p)) })
  await host.initialize({ processId: null, rootUri: null, capabilities: {} })
  host.notify("textDocument/didOpen", { textDocument: { uri: URI, languageId: "turtle", version: 1, text: TEXT } })
  const other = "file:///work/b.ttl"
  host.notify("textDocument/didOpen", { textDocument: { uri: other, languageId: "turtle", version: 1, text: TEXT } })
  sent.length = 0
  let hover
  host.batch(() => {
    host.notify("textDocument/didChange", edit(0))
    host.notify("textDocument/didChange", edit(1))
    host.notify("textDocument/didChange", { textDocument: { uri: URI, version: 4 }, contentChanges: [{ text: "# all new\n" }] })
    host.notify("textDocument/didChange", { textDocument: { uri: other, version: 2 }, contentChanges: [{ text: "# b\n" }] })
    host.notify("textDocument/didChange", { textDocument: { uri: URI, version: 5 }, contentChanges: [{ range: { start: { line: 0, character: 2 }, end: { line: 0, character: 5 } }, text: "OLD" }] })
    hover = host.request("textDocument/hover", { textDocument: { uri: URI }, position: { line: 0, character: 1 } })
  })
  await hover
  assert.equal(sent.length, 1)
  const methods = sent[0].messages.map((m) => [m.method, m.params?.textDocument?.uri, m.params?.textDocument?.version])
  assert.deepEqual(methods, [
    ["textDocument/didChange", URI, 4],
    ["textDocument/didChange", other, 2],
    ["textDocument/didChange", URI, 5],
    ["textDocument/hover", URI, undefined],
  ])
  assert.deepEqual(sent[0].messages[0].params.contentChanges, [{ text: "# all new\n" }])
  assert.equal(host.open.get(URI).text, "# OLD new\n")
  assert.equal(host.open.get(other).text, "# b\n")
})

test("a batch that the engine refuses fails its requests instead of leaving them waiting", async () => {
  const real = await createEngine(wasm)
  const refuse = (op, p) => {
    if (op === "lsp" && p.messages.some((m) => m.method === "textDocument/hover")) throw new Error("bad LSP messages")
    return real.call(op, p)
  }
  const host = new EmbeddedServer({ call: refuse })
  await host.initialize({ processId: null, rootUri: null, capabilities: {} })
  let hover
  assert.throws(() => host.batch(() => (hover = host.request("textDocument/hover", { textDocument: { uri: URI }, position: { line: 0, character: 0 } }))), /bad LSP messages/)
  await assert.rejects(hover, /bad LSP messages/)
})

test("a document's lines end with \\n, \\r\\n or \\r when edits are applied to the host's copy", async () => {
  const engine = await counted()
  const host = new EmbeddedServer(engine)
  await host.initialize({ processId: null, rootUri: null, capabilities: {} })
  const text = "# a\r\n# b\r# c\n# d\r\n"
  host.notify("textDocument/didOpen", { textDocument: { uri: URI, languageId: "turtle", version: 1, text } })
  const at = (line, character) => ({ line, character })
  const change = (version, start, end, insert) =>
    host.notify("textDocument/didChange", { textDocument: { uri: URI, version }, contentChanges: [{ range: { start, end }, text: insert }] })
  change(2, at(1, 2), at(1, 3), "B")
  change(3, at(2, 2), at(2, 3), "C")
  change(4, at(3, 2), at(3, 3), "D")
  assert.equal(host.open.get(URI).text, "# a\r\n# B\r# C\n# D\r\n")
})

// What a client that pulls diagnostics sees of the document, with no wait
// for a timer of the server: its problems and its outline.
const pulls = { textDocument: { diagnostic: {} } }
const seen = async (host, uri = URI) => {
  const report = await host.request("textDocument/diagnostic", { textDocument: { uri } })
  const symbols = await host.request("textDocument/documentSymbol", { textDocument: { uri } })
  return { problems: report.items.map((d) => [d.code, d.range]), symbols }
}

// The engine refuses a didChange for a lower version than the document's (a
// late message). The host refuses it for its own copy too, and does not
// merge it into the newer change before it: the merged pair took the lower
// version, so the engine refused both and lost the newer text.
test("a late didChange for a lower version, alone or in a batch, changes neither the host's copy nor the engine's text", async () => {
  const newer = "<urn:new> <urn:p> 1 .\n"
  const older = "<urn:old> <urn:p> 1 .\n<urn:older> <urn:p> 2 .\n"
  for (const batched of [true, false]) {
    const host = new EmbeddedServer(await createEngine(wasm))
    await host.initialize({ processId: null, rootUri: null, capabilities: pulls })
    host.notify("textDocument/didOpen", { textDocument: { uri: URI, languageId: "turtle", version: 4, text: TEXT } })
    const send = () => {
      host.notify("textDocument/didChange", { textDocument: { uri: URI, version: 5 }, contentChanges: [{ text: newer }] })
      host.notify("textDocument/didChange", { textDocument: { uri: URI, version: 3 }, contentChanges: [{ text: older }] })
    }
    if (batched) host.batch(send)
    else send()
    assert.deepEqual([host.open.get(URI).text, host.open.get(URI).version], [newer, 5], `batched: ${batched}`)
    // The engine has the newer text, and a server started from the host's
    // copy answers the same.
    const live = await seen(host)
    assert.match(JSON.stringify(live.symbols), /urn:new/, `batched: ${batched}`)
    assert.doesNotMatch(JSON.stringify(live.symbols), /urn:old/, `batched: ${batched}`)
    host.restart()
    assert.deepEqual(await seen(host), live, `batched: ${batched}`)
    host.stop()
  }
})

test("a late didChange before a newer one in a batch is not merged into it", async () => {
  // The document is at version 4. A late version 3 and then a version 5 come
  // in one batch, also with a newer full text first: the engine must apply
  // only what is not older than its text, as the host's copy does.
  const at = { line: 1, character: 0 }
  const cases = [
    [
      { version: 3, contentChanges: [{ text: "<urn:stale> <urn:p> 1 .\n" }] },
      { version: 5, contentChanges: [{ range: { start: at, end: at }, text: "<urn:added> <urn:p> 2 .\n" }] },
    ],
    [
      { version: 5, contentChanges: [{ text: "<urn:v5> <urn:p> 1 .\n" }] },
      { version: 3, contentChanges: [{ text: "<urn:stale3> <urn:p> 1 .\n" }] },
      { version: 6, contentChanges: [{ range: { start: at, end: at }, text: "<urn:v6> <urn:p> 2 .\n" }] },
    ],
  ]
  for (const changes of cases) {
    const host = new EmbeddedServer(await createEngine(wasm))
    await host.initialize({ processId: null, rootUri: null, capabilities: pulls })
    host.notify("textDocument/didOpen", { textDocument: { uri: URI, languageId: "turtle", version: 4, text: "<urn:orig> <urn:p> 1 .\n" } })
    host.batch(() => {
      for (const { version, contentChanges } of changes) host.notify("textDocument/didChange", { textDocument: { uri: URI, version }, contentChanges })
    })
    const live = await seen(host)
    assert.doesNotMatch(JSON.stringify(live.symbols), /urn:stale/, JSON.stringify(live.symbols))
    host.restart()
    assert.deepEqual(await seen(host), live, "a server started from the host's copy answers the same")
    host.stop()
  }
})

test("an edit past the end of its line is replayed where the engine applied it", async () => {
  const host = new EmbeddedServer(await createEngine(wasm))
  await host.initialize({ processId: null, rootUri: null, capabilities: pulls })
  host.notify("textDocument/didOpen", { textDocument: { uri: URI, languageId: "turtle", version: 1, text: "#\n<urn:s> <urn:p> <urn:o> ." } })
  const at = { line: 0, character: 100 }
  host.notify("textDocument/didChange", { textDocument: { uri: URI, version: 2 }, contentChanges: [{ range: { start: at, end: at }, text: "XXX" }] })
  const live = await seen(host)
  assert.deepEqual(live.problems, [])
  assert.equal(host.open.get(URI).text, "#XXX\n<urn:s> <urn:p> <urn:o> .")
  host.restart()
  assert.deepEqual(await seen(host), live)
  host.stop()
})

test("the host asks the engine for UTF-16 positions whatever the client offers", async () => {
  const host = new EmbeddedServer(await createEngine(wasm))
  const init = await host.initialize({ processId: null, rootUri: null, capabilities: { ...pulls, general: { positionEncodings: ["utf-8", "utf-16"] } } })
  assert.equal(init.capabilities.positionEncoding, "utf-16")
  host.notify("textDocument/didOpen", { textDocument: { uri: URI, languageId: "turtle", version: 1, text: "#😀\n<urn:s> <urn:p> <urn:o> ." } })
  // After the comment, whose `😀` is two UTF-16 units and four UTF-8 bytes.
  const at = { line: 0, character: 3 }
  host.notify("textDocument/didChange", { textDocument: { uri: URI, version: 2 }, contentChanges: [{ range: { start: at, end: at }, text: "\n<urn:t> <urn:p> 1 ." }] })
  const live = await seen(host)
  assert.deepEqual(live.problems, [])
  assert.deepEqual(live.symbols.map((x) => x.name), ["<urn:t>", "<urn:s>"])
  host.restart()
  assert.deepEqual(await seen(host), live)
  host.stop()
})

// A ranged change applied as the engine applies it, each position found by
// scanning the text from its start. The reference the tracked text is
// checked against.
function spliced(text, range, insert) {
  const lineStart = (line) => {
    if (line === 0) return 0
    const eol = /\r\n?|\n/g
    for (let l = 1, m; (m = eol.exec(text)); l++) if (l === line) return m.index + m[0].length
    return -1
  }
  // A column past the end of its line is the end of the line's content.
  const at = ({ line, character }) => {
    const i = lineStart(line)
    if (i < 0) return text.length
    const content = /^[^\r\n]*/.exec(text.slice(i))[0].length
    return i + Math.min(character, content)
  }
  // A range that ends before it starts is the range between the two.
  const [a, b] = [at(range.start), at(range.end)]
  return text.slice(0, Math.min(a, b)) + insert + text.slice(Math.max(a, b))
}
const applied = (text, changes) => changes.reduce((t, c) => (c.range ? spliced(t, c.range, c.text) : c.text), text)

// `changes` as one didChange of a fresh copy of `text`, or as one didChange each.
function tracked(text, changes, oneByOne = false) {
  const state = { open: new Map(), config: null }
  track(state, "textDocument/didOpen", { textDocument: { uri: URI, languageId: "turtle", version: 1, text } })
  const notes = oneByOne ? changes.map((c) => [c]) : [changes]
  notes.forEach((contentChanges, i) => track(state, "textDocument/didChange", { textDocument: { uri: URI, version: i + 2 }, contentChanges }))
  return state.open.get(URI).text
}

const span = (sl, sc, el, ec) => ({ start: { line: sl, character: sc }, end: { line: el, character: ec } })

test("a Replace All, its changes in one didChange, leaves the text that its changes one by one leave", () => {
  const lines = Array.from({ length: 2_000 }, (_, i) => `ex:s${i} ex:p "value ${i}" .`)
  // Lines that end in \n, \r\n and a lone \r in turn.
  const text = lines.map((l, i) => l + ["\n", "\r\n", "\r"][i % 3]).join("")
  // `value` -> `amount` on every seventh line, the last first, as Monaco sends them.
  const changes = []
  for (let i = lines.length - 1; i >= 0; i -= 7) {
    const c = lines[i].indexOf("value")
    changes.push({ range: span(i, c, i, c + 5), text: "amount" })
  }
  const want = applied(text, changes)
  assert.ok(want !== text && want.split("amount").length === changes.length + 1)
  assert.equal(tracked(text, changes), want)
  assert.equal(tracked(text, changes, true), want)
})

// A seeded generator, so a failure names its input.
function random(seed) {
  let s = seed >>> 0 || 1
  return (n) => {
    s ^= s << 13
    s ^= s >>> 17
    s ^= s << 5
    return (s >>> 0) % n
  }
}

test("ranged changes in one didChange apply as they do one by one: touching, at one offset, out of order, past the end, with line breaks", () => {
  const pieces = ["a", "b", "\r", "\n", "\r\n"]
  const inserts = ["", "x", "\n", "\r", "\r\n", "y\rz"]
  for (let seed = 1; seed <= 5_000; seed++) {
    const r = random(seed)
    const text = Array.from({ length: r(24) }, () => pieces[r(pieces.length)]).join("")
    const rows = text.split(/\r\n?|\n/).length
    const pos = () => ({ line: r(rows + 2), character: r(5) })
    const changes = []
    // Mostly a run from the end towards the start, as a multi-edit sends it.
    let at = { line: rows + 1, character: 4 }
    for (let k = r(6); k >= 0; k--) {
      const kind = r(10)
      if (kind === 0) changes.push({ text: Array.from({ length: r(8) }, () => pieces[r(pieces.length)]).join("") })
      else if (kind === 1) changes.push({ range: { start: pos(), end: pos() }, text: inserts[r(inserts.length)] })
      else {
        const end = r(3) ? at : { ...at, character: Math.max(0, at.character - r(3)) }
        const start = r(2) ? end : { line: Math.max(0, end.line - r(2)), character: r(5) }
        changes.push({ range: { start, end }, text: inserts[r(inserts.length)] })
        at = r(4) ? start : { line: Math.max(0, start.line - 1), character: r(5) }
      }
    }
    const want = applied(text, changes)
    const input = JSON.stringify({ text, changes })
    assert.equal(tracked(text, changes), want, `seed ${seed}: ${input}`)
    assert.equal(tracked(text, changes, true), want, `seed ${seed}: ${input}`)
  }
})

test("random ranged changes leave the host's copy equal to the engine's text", async () => {
  const host = new EmbeddedServer(await createEngine(wasm))
  await host.initialize({ processId: null, rootUri: null, capabilities: pulls })
  const ends = ["\n", "\r\n", "\r"]
  const inserts = ["", "x", " ", "😀", "# c", "<urn:n> <urn:p> 1 .", "\n", "\r", "\r\n", "\n<urn:m> <urn:q> \"é\" .\r\n"]
  for (let seed = 1; seed <= 1_500; seed++) {
    const r = random(seed)
    const line = (i) => [`<urn:s${i}> <urn:p> <urn:o${i}> .`, `# 😀 ${i}`, "", `<urn:s${i}> <urn:p> "é😀" ; <urn:q> ${i} .`][r(4)]
    const text = Array.from({ length: r(8) }, (_, i) => line(i) + ends[r(3)]).join("")
    const rows = text.split(/\r\n?|\n/).length
    // Columns in and past the line, lines in and past the document.
    const pos = () => ({ line: r(rows + 2), character: [r(6), r(40), 100, 4294967295][r(4)] })
    const changes = Array.from({ length: 1 + r(5) }, () => {
      const start = pos()
      const end = r(3) ? start : pos()
      return { range: { start, end }, text: inserts[r(inserts.length)] }
    })
    const uri = `file:///work/random-${seed}.ttl`
    host.notify("textDocument/didOpen", { textDocument: { uri, languageId: "turtle", version: 1, text } })
    host.notify("textDocument/didChange", { textDocument: { uri, version: 2 }, contentChanges: changes })
    const live = await seen(host, uri)
    // A server started from the host's copy, as after a crash.
    host.restart()
    assert.deepEqual(await seen(host, uri), live, `seed ${seed}: ${JSON.stringify({ text, changes, copy: host.open.get(uri).text })}`)
    host.notify("textDocument/didClose", { textDocument: { uri } })
  }
  host.stop()
})

test("a keystroke on the last line and a Replace All scan what they change, not the lines before it", () => {
  const lines = Array.from({ length: 10_000 }, (_, i) => `ex:s${i} ex:p "value ${i}" .`)
  const state = { open: new Map(), config: null }
  track(state, "textDocument/didOpen", { textDocument: { uri: URI, languageId: "turtle", version: 1, text: lines.join("\n") } })
  const last = lines.length - 1
  let character = lines[last].length
  const key = (version) => {
    const range = span(last, character, last, character++)
    track(state, "textDocument/didChange", { textDocument: { uri: URI, version }, contentChanges: [{ range, text: "x" }] })
  }
  // The first ranged change finds the line starts; the next ones keep them.
  key(2)
  work.scanned = work.moved = 0
  for (let v = 3; v < 103; v++) key(v)
  assert.ok(work.scanned <= 200 && work.moved <= 100, `100 keystrokes: ${JSON.stringify(work)}`)
  const changes = []
  for (let i = last - 10; i >= 0; i -= 10) {
    const c = lines[i].indexOf("value")
    changes.push({ range: span(i, c, i, c + 5), text: "amount" })
  }
  work.scanned = work.moved = 0
  track(state, "textDocument/didChange", { textDocument: { uri: URI, version: 103 }, contentChanges: changes })
  assert.ok(work.scanned <= 7 * changes.length && work.moved <= lines.length, `a Replace All of ${changes.length}: ${JSON.stringify(work)}`)
  const doc = state.open.get(URI).text
  assert.equal(doc.split("amount").length, changes.length + 1)
  assert.ok(doc.endsWith("x".repeat(101)))
})

test("settings, the open documents and a restart: a burst before a crash is replayed as edited", async () => {
  const real = await createEngine(wasm)
  let crashNext = false
  const engine = {
    call(op, payload) {
      if (crashNext && op === "lsp") {
        crashNext = false
        throw Object.assign(new Error("unreachable"), { crashed: true })
      }
      return real.call(op, payload)
    },
  }
  const crashes = []
  const host = new EmbeddedServer(engine, { crash: (e) => crashes.push(e.state) })
  await host.initialize({ processId: null, rootUri: null, capabilities: {} })
  host.notify("textDocument/didOpen", { textDocument: { uri: URI, languageId: "turtle", version: 1, text: TEXT } })
  crashNext = true
  let hover
  host.batch(() => {
    for (let i = 0; i < 5; i++) host.notify("textDocument/didChange", edit(i))
    hover = host.request("textDocument/hover", { textDocument: { uri: URI }, position: { line: 0, character: 1 } })
  })
  await assert.rejects(hover, /unreachable/)
  assert.deepEqual(crashes, ["restarted"])
  await host.settle()
  assert.equal(host.diagnostics(URI).length, 5)
})

// ---- the worker: what waits is handled as one batch ------------------------------------

test("plan: a cancelled request is dropped, a cancel for one already answered is ignored", () => {
  const items = [
    { kind: "request", id: 1 },
    { kind: "notify", method: "m" },
    { kind: "request", id: 2 },
    { kind: "cancel", id: 1 },
    { kind: "cancel", id: 99 },
    { kind: "fixAll", id: 3 },
  ]
  const { run, dropped } = plan(items)
  assert.deepEqual(dropped.map((i) => i.id), [1])
  assert.deepEqual(run.map((i) => i.id ?? i.method), ["m", 2, 3])
})

test("the worker takes what has queued as one batch: edits merge, cancelled requests are skipped, each message is acknowledged", async () => {
  const posted = []
  globalThis.self = { postMessage: (m) => posted.push(m) }
  const realFetch = globalThis.fetch
  globalThis.fetch = async () => ({ ok: true, arrayBuffer: async () => wasm })
  try {
    await import("../app/lsp-worker.js")
    const send = (m) => self.onmessage({ data: m })
    const acked = () => posted.reduce((n, m) => n + (m.type === "idle" && m.ack ? Number(m.ack) : 0), 0)
    const until = async (f) => {
      for (let i = 0; i < 500 && !f(); i++) await new Promise((r) => setTimeout(r, 10))
      assert.ok(f(), JSON.stringify(posted.slice(-3)).slice(0, 300))
    }
    send({ kind: "initialize", id: 1, params: { processId: null, rootUri: null, capabilities: {} } })
    send({ kind: "notify", method: "textDocument/didOpen", params: { textDocument: { uri: URI, languageId: "turtle", version: 1, text: TEXT } } })
    await until(() => acked() === 2)
    assert.ok(posted.some((m) => m.type === "response" && m.id === 1 && m.result.capabilities))
    posted.length = 0
    // Everything arrives while the engine is busy: 50 edits, two requests,
    // and the page gives up on the first.
    for (let i = 0; i < 50; i++) send({ kind: "notify", method: "textDocument/didChange", params: edit(i) })
    const hover = { textDocument: { uri: URI }, position: { line: 0, character: 1 } }
    send({ kind: "request", id: 2, method: "textDocument/hover", params: hover })
    send({ kind: "request", id: 3, method: "textDocument/hover", params: hover })
    send({ kind: "cancel", id: 2 })
    await until(() => acked() === 52)
    const answer = (id) => posted.find((m) => m.type === "response" && m.id === id)
    assert.equal(answer(2).error, "request cancelled")
    assert.equal(answer(3).error, undefined)
    // The edits were one analysis: its few publications, not 51.
    await until(() => posted.findLast((m) => m.type === "idle")?.busy === false)
    const published = posted.filter((m) => m.type === "diagnostics" && m.uri === URI)
    assert.ok(published.length > 0 && published.length <= 3, String(published.length))
    assert.equal(published.at(-1).list.length, 50)
    // Fix All runs apart from the server, with the settings it is given.
    posted.length = 0
    send({ kind: "fixAll", id: 4, params: { files: [{ name: "b.ttl", text: "foaf:a foaf:b foaf:c .\n" }], settings: { "turtle.prefixes": { foaf: "https://e.org/foaf#" } } } })
    await until(() => acked() === 1)
    assert.equal(answer(4).result.applied, 0)
  } finally {
    delete globalThis.self
    globalThis.fetch = realFetch
  }
})

// ---- LspClient -------------------------------------------------------------------------

class FakeWorker {
  static all = []
  constructor(url, options) {
    Object.assign(this, { url, options, sent: [], terminated: false })
    FakeWorker.all.push(this)
  }
  postMessage(m) {
    this.sent.push(m)
  }
  terminate() {
    this.terminated = true
  }
}
// `documents`: what the page has open, as LspClient asks for it.
async function fakeClient(documents = []) {
  FakeWorker.all = []
  globalThis.Worker = FakeWorker
  const client = new LspClient("worker.js", () => documents)
  const events = { crash: [], busy: [] }
  client.on("crash", (message, info) => events.crash.push({ message, ...info }))
  client.on("busy", (b) => events.busy.push(b))
  return { client, events, worker: () => FakeWorker.all.at(-1) }
}
const settled = (p) => p.then(() => "resolved", (e) => e)
const die = (w, message = "boom") => w.onerror({ message, preventDefault() {} })

test("a worker that dies fails what waits on it, and a new one takes over with the documents as edited", async () => {
  const doc = { uri: URI, languageId: "turtle", version: 1, text: "a\r\nb\n" }
  const { client, events, worker } = await fakeClient([doc])
  const first = worker()
  const init = client.initialize({ processId: null, capabilities: {} })
  first.onmessage({ data: { type: "response", id: 1, result: { capabilities: {} } } })
  await init
  client.notify("workspace/didChangeConfiguration", { settings: { turtle: { prefixes: { zz: "https://e.org/" } } } })
  client.notify("textDocument/didOpen", { textDocument: { ...doc } })
  // An edit changes the page's document, then is sent.
  Object.assign(doc, { version: 2, text: "a\r\nB\n" })
  client.notify("textDocument/didChange", {
    textDocument: { uri: URI, version: 2 },
    contentChanges: [{ range: { start: { line: 1, character: 0 }, end: { line: 1, character: 1 } }, text: "B" }],
  })
  const hover = client.request("textDocument/hover", { textDocument: { uri: URI } })
  assert.ok(client.busy)
  die(first)
  assert.match((await settled(hover)).message, /the language server stopped: boom/)
  assert.equal(first.terminated, true)
  // Only what the new worker was sent is waited for.
  assert.equal(client.inflight, 3)
  assert.deepEqual(events.busy.slice(-4), [false, true, true, true])
  assert.equal(events.crash.length, 1)
  assert.equal(events.crash[0].state, "restarted")
  assert.match(events.crash[0].message, /boom/)
  // The new worker is started like the first, and has what the page had sent.
  const second = worker()
  assert.notEqual(second, first)
  assert.deepEqual(second.sent.map((m) => [m.kind, m.method]), [
    ["initialize", undefined],
    ["notify", "workspace/didChangeConfiguration"],
    ["notify", "textDocument/didOpen"],
  ])
  assert.deepEqual(second.sent[0].params, { processId: null, capabilities: {} })
  // The document as edited.
  assert.deepEqual(second.sent[2].params.textDocument, { uri: URI, languageId: "turtle", version: 2, text: "a\r\nB\n" })
  // Late words from the dead worker are not heard; the new one is.
  first.onmessage({ data: { type: "idle", busy: false, ack: 9 } })
  assert.equal(client.inflight, 3)
  second.onmessage({ data: { type: "idle", busy: false, ack: 3 } })
  assert.equal(client.inflight, 0)
  const again = client.request("textDocument/hover", { textDocument: { uri: URI } })
  second.onmessage({ data: { type: "response", id: client.nextId, result: null } })
  assert.equal(await again, null)
})

test("a message the worker cannot read is a death too, and the third in a minute leaves the language server off", async () => {
  const doc = { uri: URI, languageId: "turtle", version: 1, text: "x" }
  const documents = []
  const { client, events, worker } = await fakeClient(documents)
  const startup = client.initialize({ processId: null })
  worker().onmessageerror({ preventDefault() {} })
  assert.deepEqual(events.crash.map((c) => c.state), ["restarted"])
  die(worker())
  assert.deepEqual(events.crash.map((c) => c.state), ["restarted", "restarted"])
  const count = FakeWorker.all.length
  documents.push(doc)
  client.notify("textDocument/didOpen", { textDocument: doc })
  die(worker())
  assert.deepEqual(events.crash.map((c) => c.state), ["restarted", "restarted", "off"])
  assert.deepEqual(events.crash[2].dropped, [URI])
  await assert.rejects(startup, /language server stopped/)
  assert.equal(FakeWorker.all.length, count)
  assert.equal(client.inflight, 0)
  assert.match((await settled(client.request("textDocument/hover", {}))).message, /is off/)
  client.notify("textDocument/didChange", { textDocument: { uri: URI, version: 2 }, contentChanges: [{ text: "y" }] })
  assert.equal(client.inflight, 0)
})

test("a worker that fails to load before it was started is off, with nothing to start again", async () => {
  const { client, events, worker } = await fakeClient()
  die(worker(), "no such file")
  assert.deepEqual(events.crash.map((c) => c.state), ["off"])
  assert.equal(FakeWorker.all.length, 1)
})

test("a request whose token is cancelled fails with Canceled at once and tells the worker; an answer that comes after is ignored", async () => {
  const { client, worker } = await fakeClient()
  const token = (cancelled = false) => ({
    isCancellationRequested: cancelled,
    disposed: false,
    onCancellationRequested(f) {
      this.cancel = f
      return { dispose: () => (this.disposed = true) }
    },
  })
  const t = token()
  const p = client.request("textDocument/hover", {}, t)
  const id = client.nextId
  assert.equal(t.disposed, false)
  t.cancel()
  const e = await settled(p)
  assert.equal(e.name, "Canceled")
  assert.deepEqual(worker().sent.at(-1), { kind: "cancel", id })
  worker().onmessage({ data: { type: "response", id, error: "request cancelled" } })
  worker().onmessage({ data: { type: "idle", busy: false, ack: 1 } })
  assert.equal(client.inflight, 0)
  // Cancelled before it was sent: nothing is.
  const sent = worker().sent.length
  assert.equal((await settled(client.request("textDocument/hover", {}, token(true)))).name, "Canceled")
  assert.equal(worker().sent.length, sent)
  // Answered: the token is let go.
  const t2 = token()
  const q = client.request("textDocument/hover", {}, t2)
  worker().onmessage({ data: { type: "response", id: client.nextId, result: 5 } })
  assert.equal(await q, 5)
  assert.equal(t2.disposed, true)
})

test("Fix All is asked with the settings last sent to the server", async () => {
  const { client, worker } = await fakeClient()
  const settings = { turtle: { format: { lineWidth: 60 } } }
  client.notify("workspace/didChangeConfiguration", { settings })
  assert.deepEqual(currentSettings(), settings)
  const files = [{ name: "a.ttl", text: "" }]
  client.fixAll(files).catch(() => {})
  assert.deepEqual(worker().sent.at(-1), { kind: "fixAll", params: { files, settings }, id: client.nextId })
})

function trapEngine(t) {
  const Instance = WebAssembly.Instance
  let trap
  t.mock.method(WebAssembly, "Instance", function (...args) {
    const { exports } = new Instance(...args)
    const wrapped = {
      ...exports,
      tl_call(ptr, length) {
        const bytes = new Uint8Array(exports.memory.buffer, ptr, length)
        if (trap && JSON.parse(new TextDecoder().decode(bytes)).op === trap) {
          trap = false
          throw new WebAssembly.RuntimeError("injected trap")
        }
        return exports.tl_call(ptr, length)
      },
    }
    return { exports: wrapped }
  })
  t.mock.method(globalThis, "fetch", async () => new Response(wasm))
  return (op) => (trap = op)
}

test("a trap in Fix All restarts the server with the open documents", async (t) => {
  const arm = trapEngine(t)
  let answer, idle
  globalThis.self = {
    postMessage(m) {
      if (m.type === "response") answer(m)
      if (m.type === "idle" && !m.busy) idle?.()
    },
  }
  t.after(() => delete globalThis.self)
  await import("../app/lsp-worker.js?trap")
  let id = 0
  const send = (kind, params, method) => new Promise((resolve) => {
    answer = resolve
    self.onmessage({ data: { id: ++id, kind, params, method } })
  })
  const textDocument = { uri: URI }
  await send("initialize", { capabilities: {} })
  self.onmessage({ data: { kind: "notify", method: "textDocument/didOpen", params: {
    textDocument: { ...textDocument, languageId: "turtle", version: 1, text: TEXT },
  } } })
  const symbols = () => send("request", { textDocument }, "textDocument/documentSymbol")
  const settled = new Promise((resolve) => (idle = resolve))
  const before = await symbols()
  await settled
  assert.ok(before.result.length)
  arm("fix_all")
  assert.match((await send("fixAll", { files: [] })).error, /injected trap/)
  const replayed = new Promise((resolve) => (idle = resolve))
  const after = await symbols()
  assert.equal(after.error, undefined)
  assert.deepEqual(after.result, before.result)
  await replayed
})

test("a closed document leaves no entry in the host's publications", async (t) => {
  const host = new EmbeddedServer(await createEngine(wasm))
  t.after(() => host.stop())
  await host.initialize({ capabilities: {} })
  for (let i = 0; i < 100; i++) {
    const uri = `file:///work/${i}.ttl`
    host.notify("textDocument/didOpen", { textDocument: { uri, languageId: "turtle", version: 1, text: "" } })
    host.notify("textDocument/didClose", { textDocument: { uri } })
  }
  assert.equal(host.published.size, 0)
})

test("a trap at each step either replays the current document or reports the server off", async () => {
  for (const op of ["lsp", "fix_all", "lsp_tick"]) {
    for (const step of ["before initialize", "after open", "after edit"]) {
      const real = await createEngine(wasm)
      let armed = false
      const crashes = []
      const host = new EmbeddedServer({
        call(name, payload) {
          if (armed && name === op) {
            armed = false
            throw Object.assign(new Error("injected trap"), { crashed: true })
          }
          return real.call(name, payload)
        },
      }, { crash: (e) => crashes.push(e.state) })
      const textDocument = { uri: URI }
      const symbols = () => host.request("textDocument/documentSymbol", { textDocument })
      try {
        if (step !== "before initialize") {
          await host.initialize({ capabilities: {} })
          host.notify("textDocument/didOpen", { textDocument: { ...textDocument, languageId: "turtle", version: 1, text: TEXT } })
          if (step === "after edit") host.notify("textDocument/didChange", {
            textDocument: { ...textDocument, version: 2 }, contentChanges: [{ text: TEXT.replace("ex:a", "ex:edited") }],
          })
        }
        armed = true
        if (op === "fix_all") assert.throws(() => host.call(op, { files: [] }), /injected trap/)
        else if (op === "lsp_tick") host.run(op, {})
        else await assert.rejects(symbols(), /injected trap/)
        assert.deepEqual(crashes, [step === "before initialize" ? "off" : "restarted"], `${op} ${step}`)
        if (step !== "before initialize") {
          const names = (await symbols()).map((s) => s.name)
          assert.ok(names.includes(step === "after edit" ? "ex:edited" : "ex:a"), JSON.stringify(names))
        }
      } finally {
        host.stop()
      }
    }
  }
})

for (const adapter of ["page", "VS Code"]) {
  test(`${adapter} worker recovers from traps armed before initialization, after open and after edit`, async (t) => {
    const { createHandler } = await import("../../editors/vscode/src/web/handler.ts")
    const arm = trapEngine(t)
    const page = adapter === "page"
    if (page) t.after(() => delete globalThis.self)
    for (const op of page ? ["lsp", "fix_all", "lsp_tick"] : ["lsp", "lsp_tick"]) {
      for (const step of ["before initialize", "after open", "after edit"]) {
        const crashed = Promise.withResolvers()
        let answer, idle, id = 0
        const post = (m) => {
          if (m.id === id && !m.method) answer(m)
          if (m.type === "crash") crashed.resolve(m.state)
          if (m.method === "window/showMessage" && m.params.message.includes("crashed")) {
            crashed.resolve(m.params.message.includes("restarted with") ? "restarted" : "off")
          }
          if (m.type === "idle" && !m.busy) idle?.()
        }
        let handler
        if (page) {
          globalThis.self = { postMessage: post }
          await import(`../app/lsp-worker.js?${op}-${step}`)
        } else handler = createHandler(await createEngine(wasm), post)
        const send = (kind, method, params, id) => page
          ? self.onmessage({ data: { kind, id, method, params } })
          : handler.receive({ jsonrpc: "2.0", id, method, params })
        const request = (method, params, kind = "request") => new Promise((resolve) => {
          answer = resolve
          send(kind, method, params, ++id)
        })
        const symbols = () => request("textDocument/documentSymbol", { textDocument: { uri: URI } })
        if (step === "before initialize") {
          arm(op)
          if (op === "fix_all") {
            assert.match((await request(null, { files: [] }, "fixAll")).error, /injected trap/)
            assert.equal(await crashed.promise, "off")
            continue
          }
        }
        await request("initialize", { capabilities: {} }, "initialize")
        send("notify", "textDocument/didOpen", { textDocument: { uri: URI, languageId: "turtle", version: 1, text: TEXT } })
        if (step === "after edit") send("notify", "textDocument/didChange", {
          textDocument: { uri: URI, version: 2 }, contentChanges: [{ text: TEXT.replace("ex:a", "ex:edited") }],
        })
        if (step !== "before initialize") {
          await symbols()
          arm(op)
          if (op === "fix_all") await request(null, { files: [] }, "fixAll")
          if (op === "lsp") await symbols()
        }
        assert.equal(await crashed.promise, "restarted", `${op} ${step}`)
        const result = await symbols()
        assert.ok(result.result?.some((s) => s.name === (step === "after edit" ? "ex:edited" : "ex:a")), JSON.stringify(result))
        if (page) {
          const closed = new Promise((resolve) => (idle = resolve))
          send("notify", "textDocument/didClose", { textDocument: { uri: URI } })
          await closed
        } else await handler.idle()
      }
    }
  })
}
