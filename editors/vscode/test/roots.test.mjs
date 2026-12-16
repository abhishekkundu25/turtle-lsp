// The workspace folders a client serves (src/extension.ts, src/web/extension.ts,
// src/activate.ts) against the stand-in for `vscode`: a client started after
// the folders changed serves the folders the window has then.
import { test } from "node:test"
import assert from "node:assert/strict"
import { createHost, settle } from "./host.mjs"

// The desktop entry runs the configured binary: any file that exists.
const settings = { "turtle.server.path": process.execPath }

test("a client started after a folder with a new scheme was added serves that scheme", async () => {
  const vfs = "vscode-vfs://github/owner/one"
  const h = createHost({ folders: [vfs], documents: [[`${vfs}/a.ttl`, "turtle"]] })
  const api = await h.activate("web/extension.ts")
  await api.idle()
  await h.setFolders([vfs, "memfs://folder"])
  await h.commands.get("turtle.restartServer")()
  await api.idle()
  const client = api.client()
  const schemes = new Set(client.clientOptions.documentSelector.map((f) => f.scheme))
  assert.ok(schemes.has("memfs"), `serves memfs: false (${[...schemes]})`)
  // The server's registrations are put in the client's schemes.
  await client.register([{ id: "f", method: "textDocument/formatting", registerOptions: { documentSelector: [{ language: "turtle" }] } }])
  assert.ok(
    client.registrations[0].registerOptions.documentSelector.some((f) => f.scheme === "memfs"),
    "the registration leaves memfs out",
  )
  // The graph refreshes on an edit to a memfs document.
  await h.commands.get("turtle.showGraph")()
  const [graph] = h.panels
  await h.fire("workspace.onDidChangeTextDocument", { document: h.document("memfs://folder/b.ttl", "turtle") })
  await h.advance(500)
  assert.deepEqual(
    graph.posted.filter((m) => m.type === "refresh"),
    [{ type: "refresh" }],
  )
  await h.deactivate()
})

test("a local folder added to the window restarts the desktop server, which then reads it", async () => {
  const h = createHost({ folders: ["file:///work/one"], documents: [["file:///work/one/a.ttl", "turtle"]], settings })
  const api = await h.activate("extension.ts")
  await api.idle()
  await h.setFolders(["file:///work/one", "file:///work/two"])
  await api.idle()
  assert.equal(h.clients.length, 2, `client starts: ${h.clients.length}`)
  assert.equal(h.clients[0].isRunning(), false)
  assert.equal(api.client(), h.clients[1])
  assert.ok(api.client().isRunning())
  // Removing a folder that is not the first one restarts it too; a virtual folder does not.
  await h.setFolders(["file:///work/one"])
  await api.idle()
  assert.equal(h.clients.length, 3)
  await h.setFolders(["file:///work/one", "vscode-vfs://github/owner/repo"])
  await api.idle()
  assert.equal(h.clients.length, 3)
  await h.deactivate()
})

test("three folder events in one tick restart the server once", async () => {
  const h = createHost({ folders: ["file:///work/one"], documents: [["file:///work/one/a.ttl", "turtle"]], settings })
  const api = await h.activate("extension.ts")
  await api.idle()
  await Promise.all([
    h.setFolders(["file:///work/one", "file:///work/two"]),
    h.setFolders(["file:///work/one", "file:///work/two", "file:///work/three"]),
    h.setFolders(["file:///work/one", "file:///work/three"]),
  ])
  await api.idle()
  await settle()
  assert.equal(h.clients.length, 2, `client starts: ${h.clients.length}`)
  await h.deactivate()
})

test("a folder change in a window that never started the server starts none", async () => {
  // Activated by a JSON file; no RDF document, no RDF file.
  const h = createHost({ folders: ["file:///work/one"], documents: [["file:///work/one/package.json", "json"]], settings })
  const api = await h.activate("extension.ts")
  await h.setFolders(["file:///work/one", "file:///work/two"])
  await api.idle()
  await settle()
  assert.equal(h.clients.length, 0)
  await h.deactivate()
})
