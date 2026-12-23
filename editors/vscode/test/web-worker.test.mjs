// The server worker's message handling (src/web/handler.ts) in Node, with the
// real engine (web/app/engine.wasm, built by `node web/build.mjs`): JSON-RPC
// messages in as the language client posts them, messages out.
import { test } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import path from "node:path"
import { fileURLToPath } from "node:url"
import { createEngine } from "../../../web/app/engine.js"
import { createHandler, SETTINGS_FILE_TEXT } from "../src/web/handler.ts"
import { OPT_IN } from "../src/client.ts"

const WASM = path.join(path.dirname(fileURLToPath(import.meta.url)), "..", "..", "..", "web", "app", "engine.wasm")
// Skipped without the engine, except where it must be there: CI's Browser job
// builds it and sets TURTLE_REQUIRE_ENGINE=1, so a missing engine fails there.
if (!fs.existsSync(WASM) && process.env.TURTLE_REQUIRE_ENGINE === "1") throw new Error(`${WASM} is missing and TURTLE_REQUIRE_ENGINE=1`)
const skip = fs.existsSync(WASM) ? false : `${WASM} is missing: build it with \`node web/build.mjs\``
const bytes = skip ? null : fs.readFileSync(WASM)

const ROOT = "vscode-test-web://mount"
const A = `${ROOT}/a.ttl`
const DEFS = `${ROOT}/defs.ttl`
const PREFIX = "@prefix ex: <http://example.org/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n"
const DEFS_TEXT = `${PREFIX}\nex:Thing a rdfs:Class ;\n  rdfs:label "Thing" .\n`
const A_TEXT = `${PREFIX}\nex:x a ex:Thing .\n`
const BROKEN = `${PREFIX}\nex:x a nope:Thing .\n`

// A client: the handler, what it posted, and helpers that speak JSON-RPC.
async function client({ engine } = {}) {
  const posted = []
  const handler = createHandler(engine ?? (await createEngine(bytes)), (m) => posted.push(m))
  let next = 0
  const c = {
    posted,
    handler,
    send: (m) => handler.receive({ jsonrpc: "2.0", ...m }),
    notify: (method, params) => c.send({ method, params }),
    // Sends a request; its answer (the response message) once posted.
    request(method, params, id = ++next) {
      c.send({ id, method, params })
      return c.answer(id)
    },
    async answer(id) {
      await handler.idle()
      return posted.find((m) => m.id === id && !("method" in m))
    },
    // The last diagnostics published for `uri`.
    diagnostics: (uri) => posted.filter((m) => m.method === "textDocument/publishDiagnostics" && m.params.uri === uri).at(-1)?.params.diagnostics,
    open: (uri, text, version = 1) => c.notify("textDocument/didOpen", { textDocument: { uri, languageId: "turtle", version, text } }),
    at: (uri, text, needle) => {
      const i = text.indexOf(needle)
      const before = text.slice(0, i).split("\n")
      return { textDocument: { uri }, position: { line: before.length - 1, character: before.at(-1).length + 1 } }
    },
  }
  return c
}

const initialize = (c) =>
  c.request("initialize", {
    processId: null,
    rootUri: ROOT,
    workspaceFolders: [{ uri: ROOT, name: "mount" }],
    capabilities: { workspace: { configuration: true, didChangeWatchedFiles: { dynamicRegistration: true } } },
  })

test("initialize answers under the client's id, with the server's capabilities", { skip }, async () => {
  const c = await client()
  const r = await initialize(c)
  assert.equal(r.jsonrpc, "2.0")
  assert.ok(r.result.capabilities.hoverProvider, JSON.stringify(r))
  // No watcher registration: the files come in turtle/web/files.
  assert.ok(!c.posted.some((m) => m.method === "client/registerCapability"))
})

const dynamic = { dynamicRegistration: true }
// As VS Code declares them: code actions as literals.
const literals = { codeActionLiteralSupport: { codeActionKind: { valueSet: ["quickfix", "refactor", "source"] } } }
const DYNAMIC = { textDocument: { formatting: dynamic, rename: dynamic, completion: dynamic, codeAction: { ...dynamic, ...literals } } }

test("a client that can register features but does not opt in gets them in the initialize answer, and no registration", { skip }, async () => {
  const c = await client()
  const r = await c.request("initialize", { processId: null, rootUri: ROOT, workspaceFolders: [{ uri: ROOT, name: "mount" }], capabilities: DYNAMIC })
  c.open(A, A_TEXT)
  await c.handler.idle()
  const caps = r.result.capabilities
  assert.equal(caps.documentFormattingProvider, true)
  assert.deepEqual(caps.renameProvider, { prepareProvider: true })
  assert.equal(caps.completionProvider.resolveProvider, true)
  assert.equal(caps.codeActionProvider.resolveProvider, true)
  assert.ok(!c.posted.some((m) => m.method === "client/registerCapability"))
})

test("the features the server writes with are registered after the initialize answer, once, and leave .owl, .rdf, .owx and .ofn out but for completion and rename, which take them all", { skip }, async () => {
  const real = await createEngine(bytes)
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
  const c = await client({ engine })
  const r = await c.request("initialize", {
    processId: null,
    rootUri: ROOT,
    workspaceFolders: [{ uri: ROOT, name: "mount" }],
    capabilities: DYNAMIC,
    initializationOptions: { [OPT_IN]: true },
  })
  await c.handler.idle()
  for (const p of ["documentFormattingProvider", "renameProvider", "completionProvider", "codeActionProvider"]) assert.equal(r.result.capabilities[p], undefined, p)
  const registrations = () => c.posted.filter((m) => m.method === "client/registerCapability")
  assert.equal(registrations().length, 1)
  // The client ignores a registration that comes before its initialize answer.
  assert.ok(c.posted.indexOf(registrations()[0]) > c.posted.indexOf(r), "registered before the initialize answer")
  const regs = registrations()[0].params.registrations
  assert.deepEqual(regs.map((x) => x.method).sort(), [
    "textDocument/codeAction",
    "textDocument/completion",
    "textDocument/completion",
    "textDocument/formatting",
    "textDocument/rename",
  ])
  for (const x of regs) {
    const selector = x.registerOptions.documentSelector
    const text = JSON.stringify(selector)
    const xml = selector.filter((f) => /owl|rdf|xml|owx/.test(JSON.stringify(f)))
    // Non-XML completion includes ofn; XML completion covers .owl, .rdf and
    // .owx with XML trigger characters; rename takes all four.
    if (x.id === "turtle-completion") {
      assert.match(text, /"language":"ofn"/)
      assert.deepEqual(xml, [])
      assert.deepEqual(x.registerOptions.triggerCharacters, [":", "@", "?", "$"])
    } else if (x.id === "turtle-xml-completion") {
      assert.doesNotMatch(text, /ofn/)
      assert.deepEqual(xml, [{ pattern: "**/*.{owl,rdf}" }, { pattern: "**/*.owx" }])
      assert.deepEqual(x.registerOptions.triggerCharacters, [":", "<", "/", "\"", "'", "&"])
    } else if (x.method === "textDocument/rename") {
      assert.match(text, /"language":"ofn"/)
      assert.deepEqual(xml, [{ pattern: "**/*.{owl,rdf}" }, { pattern: "**/*.owx" }])
    } else {
      assert.doesNotMatch(text, /ofn/, x.id)
      assert.deepEqual(xml, [], x.id)
    }
  }
  // A crash restarts the server, which registers again: the client accepted
  // them, so nothing is sent.
  c.send({ id: registrations()[0].id, result: null })
  c.open(A, A_TEXT)
  await c.handler.idle()
  crashNext = true
  assert.ok((await c.request("textDocument/hover", c.at(A, A_TEXT, "Thing ."))).error)
  assert.ok((await c.request("textDocument/hover", c.at(A, A_TEXT, "Thing ."))).result !== undefined)
  assert.equal(c.posted.filter((m) => m.method === "window/showMessage").length, 1)
  assert.equal(registrations().length, 1)
})

test("a registration the client rejected or has not answered is sent again when a restarted server registers", { skip }, async () => {
  const real = await createEngine(bytes)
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
  const c = await client({ engine })
  await c.request("initialize", {
    processId: null,
    rootUri: ROOT,
    workspaceFolders: [{ uri: ROOT, name: "mount" }],
    capabilities: DYNAMIC,
    initializationOptions: { [OPT_IN]: true },
  })
  await c.handler.idle()
  c.open(A, A_TEXT)
  await c.handler.idle()
  const registrations = () => c.posted.filter((m) => m.method === "client/registerCapability")
  const ids = (m) => m.params.registrations.map((x) => x.id).sort()
  const crash = async () => {
    crashNext = true
    assert.ok((await c.request("textDocument/hover", c.at(A, A_TEXT, "Thing ."))).error)
    assert.ok((await c.request("textDocument/hover", c.at(A, A_TEXT, "Thing ."))).result !== undefined)
  }
  assert.equal(registrations().length, 1)
  const first = registrations()[0]
  // Rejected: sent again, with the same ids.
  c.send({ id: first.id, error: { code: -32603, message: "rejected" } })
  await crash()
  assert.equal(registrations().length, 2)
  const second = registrations()[1]
  assert.notEqual(second.id, first.id)
  assert.deepEqual(ids(second), ids(first))
  // Not answered: sent again.
  await crash()
  assert.equal(registrations().length, 3)
  assert.deepEqual(ids(registrations()[2]), ids(first))
  // Accepted (the late answer to the first of the two counts too): not sent again.
  c.send({ id: second.id, result: null })
  await crash()
  assert.equal(registrations().length, 3)
  // A new session starts with nothing accepted.
  assert.ok((await c.request("shutdown", null)).result === null)
  c.notify("exit")
  await c.request("initialize", {
    processId: null,
    rootUri: ROOT,
    workspaceFolders: [{ uri: ROOT, name: "mount" }],
    capabilities: DYNAMIC,
    initializationOptions: { [OPT_IN]: true },
  })
  await c.handler.idle()
  assert.equal(registrations().length, 4)
})

test("a request before initialize is refused", { skip }, async () => {
  const c = await client()
  const r = await c.request("textDocument/hover", c.at(A, A_TEXT, "ex:Thing"))
  assert.equal(r.error.code, -32002)
})

test("an opened document gets its diagnostics, under the client's URI", { skip }, async () => {
  const c = await client()
  await initialize(c)
  c.open(A, BROKEN)
  await c.handler.idle()
  const list = c.diagnostics(A)
  assert.ok(list?.some((d) => /nope/.test(d.message)), JSON.stringify(list))
  assert.ok(!c.posted.some((m) => JSON.stringify(m).includes("file:///workspace")), "no server URI reaches the client")
})

// turtle-lsp.json's bytes, as the extension sends them.
const fileBytes = (text) => ({ bytes: [...new TextEncoder().encode(text)] })

test("turtle-lsp.json's bytes are the settings file of the server, and of the next one", { skip }, async () => {
  const c = await client()
  await initialize(c)
  const text = `${PREFIX}@prefix un: <http://example.org/unused#> .\nex:x a ex:Thing .\n`
  const codes = () => [...new Set((c.diagnostics(A) ?? []).map((d) => d.code))].sort()
  c.open(A, text)
  await c.handler.idle()
  assert.deepEqual(codes(), ["unused-prefix"])
  c.notify(SETTINGS_FILE_TEXT, fileBytes('{"lint": {"ignore": ["unused-prefix"]}, "turtle.lint.ignore": ["undescribed-term"]}'))
  await c.handler.idle()
  assert.deepEqual(codes(), [])
  // A new session (the client's restart) reads the same file.
  await c.request("shutdown")
  c.notify("exit")
  await initialize(c)
  c.open(A, text)
  await c.handler.idle()
  assert.deepEqual(codes(), [])
  c.notify(SETTINGS_FILE_TEXT, { bytes: null })
  await c.handler.idle()
  assert.deepEqual(codes(), ["unused-prefix"])
})

test("turtle-lsp.json that is not UTF-8 is ignored with the warning of the server on the desktop", { skip }, async () => {
  const c = await client()
  await initialize(c)
  const text = `${PREFIX}@prefix un: <http://example.org/unused#> .\nex:x a ex:Thing .\n`
  const codes = () => [...new Set((c.diagnostics(A) ?? []).map((d) => d.code))].sort()
  c.open(A, text)
  c.notify(SETTINGS_FILE_TEXT, fileBytes('{"lint": {"ignore": ["unused-prefix"]}}'))
  await c.handler.idle()
  assert.deepEqual(codes(), [])
  // The same file with a byte no UTF-8 text holds, in a string.
  const invalid = fileBytes('{"lint": {"ignore": ["unused-prefix"]}, "x": "?"}')
  invalid.bytes[invalid.bytes.lastIndexOf(0x3f)] = 0xff
  c.notify(SETTINGS_FILE_TEXT, invalid)
  await c.handler.idle()
  assert.deepEqual(codes(), ["unused-prefix"], "the file layer is cleared")
  const warnings = c.posted.filter((m) => m.method === "window/showMessage").map((m) => m.params.message)
  assert.deepEqual(warnings, ["turtle-lsp: turtle-lsp.json: not valid UTF-8; its settings are ignored"])
})

test("hover", { skip }, async () => {
  const c = await client()
  await initialize(c)
  c.open(DEFS, DEFS_TEXT)
  const r = await c.request("textDocument/hover", c.at(DEFS, DEFS_TEXT, "Thing a"))
  assert.match(JSON.stringify(r.result.contents), /Thing/)
})

test("a request cancelled while queued is answered as cancelled and not run", { skip }, async () => {
  const c = await client()
  await initialize(c)
  c.open(DEFS, DEFS_TEXT)
  // Both arrive before the worker's next turn, so they are one batch.
  c.send({ id: 41, method: "textDocument/hover", params: c.at(DEFS, DEFS_TEXT, "Thing a") })
  c.send({ method: "$/cancelRequest", params: { id: 41 } })
  c.send({ id: 42, method: "textDocument/hover", params: c.at(DEFS, DEFS_TEXT, "Thing a") })
  const r = await c.answer(41)
  assert.equal(r.error.code, -32800)
  assert.equal(c.posted.filter((m) => m.id === 41).length, 1)
  assert.ok((await c.answer(42)).result)
})

test("a definition in a file only on disk, and closing a file keeps it found", { skip }, async () => {
  const c = await client()
  await initialize(c)
  c.notify("turtle/web/files", { changed: [{ uri: DEFS, text: DEFS_TEXT }], deleted: [] })
  c.open(A, A_TEXT)
  const where = c.at(A, A_TEXT, "Thing .")
  const def = await c.request("textDocument/definition", where)
  const uris = (r) => [r.result].flat().map((l) => l.uri ?? l.targetUri)
  assert.deepEqual(uris(def), [DEFS], JSON.stringify(def))
  // The disk file opened and edited in the editor, then closed: the disk text is back, still found.
  c.open(DEFS, `${PREFIX}\nex:Other a rdfs:Class .\n`)
  const edited = await c.request("textDocument/definition", where)
  assert.ok(!uris(edited).includes(DEFS), `the editor's text wins: ${JSON.stringify(edited)}`)
  c.notify("textDocument/didClose", { textDocument: { uri: DEFS } })
  assert.deepEqual(uris(await c.request("textDocument/definition", where)), [DEFS])
  const refs = await c.request("textDocument/references", { ...c.at(DEFS, DEFS_TEXT, "Thing a"), context: { includeDeclaration: true } })
  assert.deepEqual([...new Set(refs.result.map((l) => l.uri))].sort(), [A, DEFS])
  // A file deleted from disk is gone.
  c.notify("turtle/web/files", { changed: [], deleted: [DEFS] })
  const gone = await c.request("textDocument/definition", where)
  assert.ok(!JSON.stringify(gone.result ?? null).includes(DEFS), JSON.stringify(gone))
})

for (const queued of [false, true]) {
  test(`closing a file edited in the editor goes back to its disk text, and sends nothing when an edit made it that, ${queued ? "all in one batch" : "message by message"}`, { skip }, async () => {
    const real = await createEngine(bytes)
    const sent = []
    const engine = {
      call(op, payload) {
        if (op === "lsp") sent.push(...payload.messages)
        return real.call(op, payload)
      },
    }
    const c = await client({ engine })
    await initialize(c)
    c.notify("turtle/web/files", { changed: [{ uri: DEFS, text: DEFS_TEXT }], deleted: [] })
    c.open(A, A_TEXT)
    const definitions = async () => [(await c.request("textDocument/definition", c.at(A, A_TEXT, "Thing ."))).result ?? []].flat().map((l) => l.uri ?? l.targetUri)
    assert.deepEqual(await definitions(), [DEFS])
    // `from`, the word at line 3, column 3 of the file, becomes `to`, as typing sends it.
    const edit = async (version, from, to) => {
      const contentChanges = [{ range: { start: { line: 3, character: 3 }, end: { line: 3, character: 3 + from.length } }, text: to }]
      c.notify("textDocument/didChange", { textDocument: { uri: DEFS, version }, contentChanges })
      if (!queued) await c.handler.idle()
    }
    const close = () => c.notify("textDocument/didClose", { textDocument: { uri: DEFS } })
    c.open(DEFS, DEFS_TEXT)
    await edit(2, "Thing", "Other")
    if (!queued) assert.deepEqual(await definitions(), [])
    close()
    assert.deepEqual(await definitions(), [DEFS])
    // Opened with changes not on disk, and edited back to the disk text: the
    // last the server is told is that edit.
    c.open(DEFS, DEFS_TEXT.replace("Thing", "Other"))
    await edit(2, "Other", "Thing")
    close()
    assert.deepEqual(await definitions(), [DEFS])
    const last = sent.filter((m) => m.method === "textDocument/didChange").at(-1).params.contentChanges.at(-1)
    assert.equal(last.text, "Thing", JSON.stringify(last))
  })
}

test("a file opened, edited and closed while there is no server is its disk text to the next one", { skip }, async () => {
  const c = await client()
  c.notify("turtle/web/files", { workspaceFolders: [ROOT], changed: [{ uri: DEFS, text: DEFS_TEXT }], deleted: [] })
  c.open(DEFS, DEFS_TEXT)
  c.notify("textDocument/didChange", { textDocument: { uri: DEFS, version: 2 }, contentChanges: [{ text: "" }] })
  c.notify("textDocument/didClose", { textDocument: { uri: DEFS } })
  await initialize(c)
  c.open(A, A_TEXT)
  const def = await c.request("textDocument/definition", c.at(A, A_TEXT, "Thing ."))
  assert.deepEqual([def.result].flat().map((l) => l.uri ?? l.targetUri), [DEFS], JSON.stringify(def))
})

test("a rename that edits a file open in the editor and a file only on disk: the open one gets the client's version, the closed one none", { skip }, async () => {
  const c = await client()
  const ONTO = `${ROOT}/onto.owl`
  const ONTO_TEXT = `<?xml version="1.0"?>\n<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#">\n  <rdfs:Class rdf:about="http://example.org/Thing"/>\n</rdf:RDF>\n`
  await c.request("initialize", {
    processId: null,
    rootUri: ROOT,
    workspaceFolders: [{ uri: ROOT, name: "mount" }],
    capabilities: { workspace: { workspaceEdit: { documentChanges: true, changeAnnotationSupport: {} } } },
  })
  c.notify("turtle/web/files", { changed: [{ uri: ONTO, text: ONTO_TEXT }], deleted: [] })
  c.open(A, A_TEXT, 7)
  const r = await c.request("textDocument/rename", { ...c.at(A, A_TEXT, "Thing ."), newName: "ex:Item" })
  assert.equal(r.error, undefined, JSON.stringify(r))
  const versions = Object.fromEntries(r.result.documentChanges.map((d) => [d.textDocument.uri, d.textDocument.version]))
  assert.deepEqual(versions, { [A]: 7, [ONTO]: null })
  // The file on disk changes: the next rename is computed for its new text, and goes through.
  c.notify("turtle/web/files", { changed: [{ uri: ONTO, text: ONTO_TEXT.replace("<rdfs:Class", " <rdfs:Class") }], deleted: [] })
  const again = await c.request("textDocument/rename", { ...c.at(A, A_TEXT, "Thing ."), newName: "ex:Item" })
  assert.deepEqual(Object.fromEntries(again.result.documentChanges.map((d) => [d.textDocument.uri, d.textDocument.version])), { [A]: 7, [ONTO]: null })
})

test("turtle/query over the workspace's files, with the prefixes of the root's prefixes.ttl", { skip }, async () => {
  const c = await client()
  await initialize(c)
  c.notify("turtle/web/files", {
    changed: [
      { uri: `${ROOT}/prefixes.ttl`, text: "@prefix ex: <http://example.org/> .\n" },
      { uri: `${ROOT}/data.ttl`, text: "ex:p1 ex:feeds ex:v1 .\n" },
      { uri: `${ROOT}/more.nt`, text: "<http://example.org/p2> <http://example.org/feeds> <http://example.org/v2> .\n" },
    ],
    deleted: [],
  })
  const subjects = (r) => (r.error ? r.error.message : r.result.results.bindings.map((b) => b.s.value))
  const FEEDS = "SELECT ?s WHERE { ?s ex:feeds ?o } ORDER BY ?s"
  // files omitted: the query is looked up as a query file at the root, which
  // the browser build knows only by its URI.
  assert.deepEqual(subjects(await c.request("turtle/query", { query: FEEDS })), ["http://example.org/p1", "http://example.org/p2"])
  assert.deepEqual(subjects(await c.request("turtle/query", { query: FEEDS, files: [`${ROOT}/more.nt`] })), ["http://example.org/p2"])
  // ASK both ways, CONSTRUCT cut by maxRows, and a bad query as InvalidParams.
  assert.equal((await c.request("turtle/query", { query: "ASK { ex:p2 ex:feeds ex:v2 }" })).result.boolean, true)
  assert.equal((await c.request("turtle/query", { query: "ASK { ex:v2 ex:feeds ex:p2 }" })).result.boolean, false)
  const built = (await c.request("turtle/query", { query: "CONSTRUCT WHERE { ?s ex:feeds ?o }", maxRows: 1 })).result
  assert.deepEqual([built.kind, built.triples.length, built.omitted], ["construct", 1, 1])
  assert.equal(built.triples[0].predicate.value, "http://example.org/feeds")
  const bad = await c.request("turtle/query", { query: "SELEKT nothing" })
  assert.equal(bad.error?.code, -32602, JSON.stringify(bad))
})

test("turtle/web/files never reaches the server, and a malformed one is ignored", { skip }, async () => {
  const real = await createEngine(bytes)
  const sent = []
  const engine = {
    call(op, payload) {
      if (op === "lsp") sent.push(...payload.messages.map((m) => m.method))
      return real.call(op, payload)
    },
  }
  const c = await client({ engine })
  await initialize(c)
  c.notify("turtle/web/files", { changed: [{ uri: DEFS, text: DEFS_TEXT }, { uri: 3 }], deleted: [null] })
  c.notify("turtle/web/files", "nonsense")
  await c.handler.idle()
  assert.ok(!sent.includes("turtle/web/files"))
  assert.equal(sent.filter((m) => m === "textDocument/didOpen").length, 1)
})

test("a configuration request is forwarded, and the client's answer reaches the server", { skip }, async () => {
  const c = await client()
  await initialize(c)
  c.open(A, BROKEN)
  await c.handler.idle()
  const code = c.diagnostics(A).find((d) => /nope/.test(d.message)).code
  // A client that only says "something changed" is asked for the section.
  c.notify("workspace/didChangeConfiguration", { settings: null })
  await c.handler.idle()
  const asked = c.posted.find((m) => m.method === "workspace/configuration")
  assert.ok(asked, "the server's request was forwarded")
  assert.equal(typeof asked.id, "string")
  c.send({ id: asked.id, result: [{ lint: { ignore: [code] } }] })
  await c.handler.idle()
  assert.ok(!c.diagnostics(A).some((d) => d.code === code), JSON.stringify(c.diagnostics(A)))
})

test("an engine crash restarts the server with the union and tells the client", { skip }, async () => {
  const real = await createEngine(bytes)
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
  const c = await client({ engine })
  await initialize(c)
  c.notify("turtle/web/files", { changed: [{ uri: DEFS, text: DEFS_TEXT }], deleted: [] })
  c.open(A, A_TEXT)
  await c.handler.idle()
  crashNext = true
  const where = c.at(A, A_TEXT, "Thing .")
  const crashed = await c.request("textDocument/definition", where)
  assert.ok(crashed.error, JSON.stringify(crashed))
  const shown = c.posted.filter((m) => m.method === "window/showMessage")
  assert.equal(shown.length, 1)
  assert.match(shown[0].params.message, /crashed and was restarted/)
  // The fresh server has the disk file and the editor's document.
  assert.deepEqual([(await c.request("textDocument/definition", where)).result].flat().map((l) => l.uri ?? l.targetUri), [DEFS])
})

test("shutdown, exit and a new session: the disk files are back, the editor's documents are not", { skip }, async () => {
  const c = await client()
  await initialize(c)
  c.notify("turtle/web/files", { changed: [{ uri: DEFS, text: DEFS_TEXT }], deleted: [] })
  c.open(A, A_TEXT)
  assert.equal((await c.request("shutdown", null)).result, null)
  c.notify("exit", null)
  await c.handler.idle()
  const from = c.posted.length
  await initialize(c)
  await c.handler.idle()
  const published = c.posted.slice(from).filter((m) => m.method === "textDocument/publishDiagnostics").map((m) => m.params.uri)
  assert.ok(published.includes(DEFS) && !published.includes(A), JSON.stringify(published))
  c.open(A, A_TEXT)
  const where = c.at(A, A_TEXT, "Thing .")
  assert.deepEqual([(await c.request("textDocument/definition", where)).result].flat().map((l) => l.uri ?? l.targetUri), [DEFS])
})

test("turtle/query answers: a literal holding a server URI stays as stored, a relative IRI is the workspace's", { skip }, async () => {
  const c = await client()
  await initialize(c)
  const text = `${PREFIX}\n<#x> ex:note "see file:///workspace/0/a.ttl" .\n`
  c.notify("turtle/web/files", { changed: [{ uri: `${ROOT}/notes.ttl`, text }], deleted: [] })
  const r = await c.request("turtle/query", { query: "SELECT ?s ?note WHERE { ?s <http://example.org/note> ?note }" })
  assert.deepEqual(r.result?.results.bindings, [{ s: { type: "uri", value: `${ROOT}/notes.ttl#x` }, note: { type: "literal", value: "see file:///workspace/0/a.ttl" } }], JSON.stringify(r))
  const built = await c.request("turtle/query", { query: "CONSTRUCT WHERE { ?s <http://example.org/note> ?note }" })
  assert.deepEqual(built.result?.triples.map((t) => [t.subject.value, t.object.value]), [[`${ROOT}/notes.ttl#x`, "see file:///workspace/0/a.ttl"]], JSON.stringify(built))
  // An error's message names the file by the client's URI.
  const missing = await c.request("turtle/query", { query: "ASK {}", files: [`${ROOT}/missing.ttl`] })
  assert.match(missing.error?.message ?? "", /not a workspace document: vscode-test-web:\/\/mount\/missing\.ttl/, JSON.stringify(missing))
})

test("a file opened before prefixes.ttl arrives is checked again with its prefixes", { skip }, async () => {
  const c = await client()
  await initialize(c)
  const a = `${ROOT}/a.ttl`
  const text = "ex:x a ex:Thing .\n"
  c.open(a, text)
  await c.handler.idle()
  const undeclared = () => (c.diagnostics(a) ?? []).filter((d) => d.code === "undeclared-prefix")
  assert.ok(undeclared().length > 0, "without prefixes.ttl, ex: is undeclared")
  c.notify("turtle/web/files", { workspaceFolders: [ROOT], changed: [{ uri: `${ROOT}/prefixes.ttl`, text: "@prefix ex: <http://example.org/> .\n" }], deleted: [] })
  await c.handler.idle()
  assert.deepEqual(undeclared(), [], JSON.stringify(c.diagnostics(a)))
})
