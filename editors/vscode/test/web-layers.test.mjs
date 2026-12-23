// The server worker's disk and editor layers (src/web/layers.ts): what the
// server is sent for each event, so that it sees the union of the files on
// disk and the editor's documents, the editor's text winning.
import { test } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import { Layers } from "../src/web/layers.ts"

const A = "vscode-test-web://mount/a.ttl"
const DISK = "@prefix ex: <http://example.org/> .\nex:a ex:p ex:b .\n"
const EDITED = "@prefix ex: <http://example.org/> .\nex:a ex:p ex:c .\n"

const opened = (uri, version, text, languageId = "") => ({ method: "textDocument/didOpen", params: { textDocument: { uri, languageId, version, text } } })
const whole = (uri, version, text) => ({ method: "textDocument/didChange", params: { textDocument: { uri, version }, contentChanges: [{ text }] } })
const closed = (uri) => ({ method: "textDocument/didClose", params: { textDocument: { uri } } })
const editorOpen = (l, text = EDITED, version = 1) => l.didOpen({ uri: A, languageId: "turtle", version, text })

test("a disk file not in the editor is opened, by its file name's language", () => {
  const l = new Layers()
  assert.deepEqual(l.diskChanged(A, DISK), [opened(A, 1, DISK)])
})

test("an .owl or .rdf file read from disk is opened with no language, so the server decides its syntax", () => {
  const l = new Layers()
  const xml = '<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"/>\n'
  for (const uri of ["vscode-test-web://mount/onto.owl", "vscode-test-web://mount/data.rdf"]) {
    assert.deepEqual(l.diskChanged(uri, xml), [opened(uri, 1, xml)])
  }
})

test("a context file (a .json name, in any case) is opened as JSON-LD", () => {
  const l = new Layers()
  const ctx = "vscode-test-web://mount/ctx.json"
  const text = '{ "@context": { "label": "urn:p" } }'
  assert.deepEqual(l.diskChanged(ctx, text), [opened(ctx, 1, text, "jsonld")])
  assert.deepEqual(l.replay(), [opened(ctx, 2, text, "jsonld")])
  const upper = "vscode-test-web://mount/CTX.JSON"
  assert.deepEqual(l.diskChanged(upper, text), [opened(upper, 1, text, "jsonld")])
  // Any other file read from disk still goes by its name.
  const doc = "vscode-test-web://mount/a.jsonld"
  assert.deepEqual(l.diskChanged(doc, text), [opened(doc, 1, text)])
})

test("a document only the editor has is opened with its language", () => {
  const l = new Layers()
  assert.deepEqual(editorOpen(l), [opened(A, 1, EDITED, "turtle")])
})

test("opening a file known from disk is a full-text change, not a second open", () => {
  const l = new Layers()
  l.diskChanged(A, DISK)
  assert.deepEqual(editorOpen(l), [whole(A, 2, EDITED)])
})

test("an edit goes through as the client sent it, under the server's next version", () => {
  const l = new Layers()
  l.diskChanged(A, DISK)
  editorOpen(l, DISK, 7)
  const changes = [{ range: { start: { line: 1, character: 13 }, end: { line: 1, character: 14 } }, text: "c" }]
  assert.deepEqual(l.didChange(A, 8, changes), [{ method: "textDocument/didChange", params: { textDocument: { uri: A, version: 3 }, contentChanges: changes } }])
  // The server's text is EDITED now: closing puts the disk text back.
  assert.deepEqual(l.didClose(A, EDITED), [whole(A, 4, DISK)])
})

test("a change to a document the editor does not have is ignored", () => {
  assert.deepEqual(new Layers().didChange(A, 2, [{ text: "x" }]), [])
})

test("closing a file with disk text changes it back to the disk text instead of closing it", () => {
  const l = new Layers()
  l.diskChanged(A, DISK)
  editorOpen(l)
  assert.deepEqual(l.didClose(A, EDITED), [whole(A, 3, DISK)])
})

test("closing a file whose text is the disk text sends nothing", () => {
  const l = new Layers()
  l.diskChanged(A, DISK)
  editorOpen(l, DISK)
  assert.deepEqual(l.didClose(A, DISK), [])
})

test("closing a file the server has no text for (a crash dropped it) sends its disk text", () => {
  const l = new Layers()
  l.diskChanged(A, DISK)
  editorOpen(l)
  assert.deepEqual(l.didClose(A, undefined), [whole(A, 3, DISK)])
})

test("closing a document with no disk text closes it", () => {
  const l = new Layers()
  editorOpen(l)
  assert.deepEqual(l.didClose(A, EDITED), [closed(A)])
  assert.deepEqual(l.didClose(A, undefined), [], "a second close sends nothing")
})

test("a disk change while the editor has the file changes nothing until it closes", () => {
  const l = new Layers()
  l.diskChanged(A, DISK)
  editorOpen(l)
  assert.deepEqual(l.diskChanged(A, "# saved elsewhere\n"), [])
  assert.deepEqual(l.didClose(A, EDITED), [whole(A, 3, "# saved elsewhere\n")])
})

test("a disk change to a closed file is a full-text change; the same text again is nothing", () => {
  const l = new Layers()
  l.diskChanged(A, DISK)
  assert.deepEqual(l.diskChanged(A, EDITED), [whole(A, 2, EDITED)])
  assert.deepEqual(l.diskChanged(A, EDITED), [])
})

test("a file deleted while the editor has it stays; closing it later closes it", () => {
  const l = new Layers()
  l.diskChanged(A, DISK)
  editorOpen(l)
  assert.deepEqual(l.diskDeleted(A), [])
  assert.deepEqual(l.didClose(A, EDITED), [closed(A)])
})

test("a file deleted while closed is closed; deleting it again sends nothing", () => {
  const l = new Layers()
  l.diskChanged(A, DISK)
  assert.deepEqual(l.diskDeleted(A), [closed(A)])
  assert.deepEqual(l.diskDeleted(A), [])
})

test("versions rise per URI across closes and reopens", () => {
  const l = new Layers()
  assert.deepEqual(editorOpen(l), [opened(A, 1, EDITED, "turtle")])
  l.didClose(A, EDITED)
  assert.deepEqual(editorOpen(l), [opened(A, 2, EDITED, "turtle")])
  assert.deepEqual(l.diskChanged("vscode-test-web://mount/b.ttl", DISK), [opened("vscode-test-web://mount/b.ttl", 1, DISK)])
})

test("a new client session forgets the editor's documents: the replay is the disk", () => {
  const l = new Layers()
  const B = "vscode-test-web://mount/b.ttl"
  l.diskChanged(A, DISK)
  l.diskChanged(B, DISK)
  editorOpen(l)
  l.didOpen({ uri: "untitled:Untitled-1", languageId: "turtle", version: 1, text: "ex:u ex:p ex:o ." })
  l.forgetEditor()
  assert.deepEqual(l.replay(), [opened(A, 3, DISK), opened(B, 2, DISK)])
  // Replaying again converges on the same documents.
  assert.deepEqual(l.replay(), [opened(A, 4, DISK), opened(B, 3, DISK)])
  // The client opens it again: over disk, a change.
  assert.deepEqual(editorOpen(l), [whole(A, 5, EDITED)])
})

test("an answer's list of numbers (semantic tokens) is passed on as it is", () => {
  const answer = { resultId: "1", data: [0, 0, 7, 2, 0] }
  const out = new Layers().forClient(answer)
  assert.deepEqual(out, answer)
  assert.equal(out.data, answer.data)
})

test("an edit computed by the server carries the client's version for the server version it was computed for", () => {
  const l = new Layers()
  l.diskChanged(A, DISK) // server v1
  editorOpen(l, EDITED, 5) // server v2, client v5
  l.didChange(A, 6, [{ text: DISK }]) // server v3, client v6
  const edit = (version) => ({ documentChanges: [{ textDocument: { uri: A, version }, edits: [] }, { kind: "create", uri: "vscode-test-web://mount/c.ttl" }] })
  assert.deepEqual(l.forClient({ edit: edit(3) }), { edit: edit(6) })
  // `changes` has no versions and is left as it is.
  const changes = { changes: { [A]: [] } }
  assert.deepEqual(l.forClient(changes), changes)
})

test("an edit computed for an older text, or for a file that changed or went since, is refused with ContentModified; a closed file still as computed gets a null version", () => {
  const l = new Layers()
  const B = "vscode-test-web://mount/b.ttl"
  l.diskChanged(A, DISK)
  l.diskChanged(B, DISK) // server v1
  editorOpen(l, EDITED, 5) // server v2, client v5
  l.didChange(A, 6, [{ text: DISK }]) // server v3, client v6
  const edit = (uri, version) => ({ documentChanges: [{ textDocument: { uri, version }, edits: [] }] })
  const stale = { code: -32801, name: "StaleEdit" }
  assert.throws(() => l.forClient(edit(A, 2)), stale) // computed for client v5
  assert.throws(() => l.forClient(edit(A, 1)), stale) // computed for the disk text
  // B is not open in the editor: the edit is for its disk text, which the client edits as a closed file.
  assert.deepEqual(l.forClient(edit(B, 1)), edit(B, null))
  l.diskChanged(B, EDITED) // server v2
  assert.throws(() => l.forClient(edit(B, 1)), stale) // computed for the old disk text
  assert.deepEqual(l.forClient(edit(B, 2)), edit(B, null))
  l.diskDeleted(B)
  assert.throws(() => l.forClient(edit(B, 2)), stale) // the file is gone
  // The client closes A: the texts are equal, so nothing is sent and the server's v3 is the disk text.
  l.didClose(A, DISK)
  assert.deepEqual(l.forClient(edit(A, 3)), edit(A, null))
  assert.throws(() => l.forClient(edit(A, 4)), stale)
})

// With the real engine (web/app/engine.wasm, `node web/build.mjs`), through
// the worker's handler: what the client is told about a context file.
const WASM = new URL("../../../web/app/engine.wasm", import.meta.url)
const engineSkip = fs.existsSync(WASM) ? false : `${WASM.pathname} is missing: build it with \`node web/build.mjs\``

test("a context file's diagnostics stay in the worker, and the document that names it has its terms", { skip: engineSkip }, async () => {
  const { createEngine } = await import("../../../web/app/engine.js")
  const { createHandler } = await import("../src/web/handler.ts")
  const posted = []
  const handler = createHandler(await createEngine(fs.readFileSync(WASM)), (m) => posted.push(m))
  const root = "vscode-test-web://mount"
  const send = (m) => handler.receive({ jsonrpc: "2.0", ...m })
  send({ id: 1, method: "initialize", params: { processId: null, rootUri: root, workspaceFolders: [{ uri: root, name: "mount" }], capabilities: {} } })
  // The context has a term of its own that no context defines: a warning the server publishes for it.
  const changed = [
    { uri: `${root}/a.jsonld`, text: '{ "@context": "ctx.json", "@id": "urn:a", "label": "A" }' },
    { uri: `${root}/ctx.json`, text: '{ "@context": { "label": "urn:p" }, "@id": "urn:c", "nope": 1 }' },
  ]
  send({ method: "turtle/web/files", params: { workspaceFolders: [root], changed, deleted: [] } })
  await handler.idle()
  const published = posted.filter((m) => m.method === "textDocument/publishDiagnostics").map((m) => m.params)
  const codes = (uri) => published.filter((p) => p.uri === uri).at(-1)?.diagnostics.map((d) => d.code)
  assert.deepEqual(codes(`${root}/a.jsonld`), [])
  assert.equal(codes(`${root}/ctx.json`), undefined, JSON.stringify(published))
})

test("a context whose name VS Code escapes, or in upper case, is the one the document names, and its change reaches the document", { skip: engineSkip }, async () => {
  const { createEngine } = await import("../../../web/app/engine.js")
  const { createHandler } = await import("../src/web/handler.ts")
  const posted = []
  const handler = createHandler(await createEngine(fs.readFileSync(WASM)), (m) => posted.push(m))
  const root = "vscode-test-web://mount"
  const send = (m) => handler.receive({ jsonrpc: "2.0", ...m })
  send({ id: 1, method: "initialize", params: { processId: null, rootUri: root, workspaceFolders: [{ uri: root, name: "mount" }], capabilities: {} } })
  // The names as the document writes them, and the URIs VS Code sends the files under.
  const names = [
    ["a@b.json", "a%40b.json"],
    ["a+b.json", "a%2Bb.json"],
    ["a[1].json", "a%5B1%5D.json"],
    ["a!b.json", "a%21b.json"],
    ["CTX.JSON", "CTX.JSON"],
  ]
  const doc = {
    "@context": names.map(([name]) => name),
    "@id": "urn:a",
    ...Object.fromEntries(names.map((_, i) => [`t${i}`, "x"])),
  }
  const context = (i, term = `t${i}`) => ({ uri: `${root}/${names[i][1]}`, text: JSON.stringify({ "@context": { [term]: `urn:t${i}` } }) })
  const changed = [{ uri: `${root}/a.jsonld`, text: JSON.stringify(doc) }, ...names.map((_, i) => context(i))]
  send({ method: "turtle/web/files", params: { workspaceFolders: [root], changed, deleted: [] } })
  await handler.idle()
  const diagnostics = () => posted.filter((m) => m.method === "textDocument/publishDiagnostics" && m.params.uri === `${root}/a.jsonld`).at(-1)?.params.diagnostics ?? []
  assert.deepEqual(diagnostics().map((d) => d.message), [])
  // Each context changes: the document reads the new one.
  for (const i of names.keys()) {
    send({ method: "turtle/web/files", params: { changed: [context(i, "other")], deleted: [] } })
    await handler.idle()
    assert.ok(diagnostics().some((d) => d.code === "jsonld-undefined-term" && d.message.includes(`'t${i}'`)), `${names[i][0]}: ${JSON.stringify(diagnostics())}`)
    send({ method: "turtle/web/files", params: { changed: [context(i)], deleted: [] } })
    await handler.idle()
    assert.deepEqual(diagnostics().map((d) => d.message), [], names[i][0])
  }
})
