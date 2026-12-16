// The stand-in for `vscode` (test/host.mjs): the extension's own files load
// against it, the test fires the editor's events and settles held promises,
// and an API it does not model fails the test instead of reading undefined.
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { test } from "node:test"
import assert from "node:assert/strict"
import { createHost, settle } from "./host.mjs"

// The desktop entry runs the configured binary: any file that exists.
const settings = { "turtle.server.path": process.execPath }

test("the extension activates against the stand-in and starts one client for an open Turtle document", async () => {
  const h = createHost({ folders: ["file:///work"], documents: [["file:///work/a.ttl", "turtle"]], settings })
  const api = await h.activate("extension.ts")
  await api.idle()
  assert.equal(h.clients.length, 1)
  assert.equal(h.clients[0].started, 1)
  assert.equal(api.client(), h.clients[0])
  assert.ok(api.client().isRunning())
  assert.ok(h.commands.has("turtle.restartServer"))
  await h.deactivate()
  assert.equal(h.clients[0].isRunning(), false)
})

test("an event the stand-in fires reaches the listener the extension installed, and a held promise settles when the test says", async () => {
  const h = createHost({ folders: ["file:///work"], settings })
  // No RDF document and no RDF file: the extension waits for one to open.
  const api = await h.activate("extension.ts")
  assert.equal(h.clients.length, 0)
  assert.equal(h.listening("workspace.onDidOpenTextDocument") > 0, true)

  h.hold("start")
  const opening = h.open("untitled:Untitled-1", "turtle")
  await settle()
  assert.deepEqual(
    h.held.map((x) => x.name),
    ["start"],
  )
  assert.equal(api.client()?.isRunning(), false)
  h.held[0].resolve()
  await opening
  await api.idle()
  assert.equal(api.client()?.isRunning(), true)
  assert.equal(h.held.length, 0)
  await h.deactivate()
})

test("the stand-in fails loudly on an API it does not model", () => {
  const h = createHost()
  assert.throws(() => h.vscode.notModelled, /does not model vscode\.notModelled/)
  assert.throws(() => h.vscode.workspace.notModelled, /does not model workspace\.notModelled/)
  // Through a file bundled as the extension's files are, with a namespace import of `vscode`.
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "turtle-host-"))
  try {
    const file = path.join(dir, "reader.ts")
    fs.writeFileSync(file, 'import * as vscode from "vscode"\nexport const top = () => (vscode as any).notModelled\nexport const nested = () => (vscode.window as any).createTreeView\n')
    const reader = h.load(file)
    assert.throws(reader.top, /does not model vscode\.notModelled/)
    assert.throws(reader.nested, /does not model window\.createTreeView/)
  } finally {
    fs.rmSync(dir, { recursive: true, force: true })
  }
})

test("a command the editor does not have is an error, as in VS Code", async () => {
  const h = createHost()
  await assert.rejects(h.vscode.commands.executeCommand("no.such.command"), /not found/)
  await h.vscode.commands.executeCommand("setContext", "k", true)
  assert.deepEqual(h.executed.at(-1), { command: "setContext", args: ["k", true] })
})
