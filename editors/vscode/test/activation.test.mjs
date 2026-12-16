// When activation starts the server (src/activate.ts), against the stand-in
// for `vscode`: activated by a JSON file, it starts once a document it serves
// is open or the workspace has an RDF file, whenever the document opens.
import { test } from "node:test"
import assert from "node:assert/strict"
import { createHost, settle } from "./host.mjs"

// The desktop entry runs the configured binary: any file that exists.
const settings = { "turtle.server.path": process.execPath }
const JSON_DOC = ["file:///work/package.json", "json"]

/** A window activated by a JSON file, with `files` in its folder. */
function window(files = {}, documents = [JSON_DOC]) {
  return createHost({ folders: ["file:///work"], documents, files, settings })
}

test("a Turtle document opened while activation searches the workspace starts the server", async () => {
  const h = window()
  h.hold("findFiles")
  const activating = h.activate("extension.ts")
  await settle()
  const [search] = h.held
  assert.equal(search?.name, "findFiles")
  await h.open("untitled:Untitled-1", "turtle")
  search.resolve()
  const api = await activating
  await api.idle()
  assert.equal(h.clients.length, 1, `client started: ${h.clients.length > 0}`)
  assert.ok(api.client().isRunning())
  await h.deactivate()
})

test("a document opened before activation, during the search or after it starts exactly one client", async () => {
  const before = window({}, [JSON_DOC, ["untitled:Untitled-1", "turtle"]])
  const api = await before.activate("extension.ts")
  await before.open("untitled:Untitled-2", "turtle")
  await api.idle()
  assert.equal(before.clients.length, 1, "opened before")
  await before.deactivate()

  // During a search that also finds an RDF file.
  const during = window({ "file:///work/a.ttl": "" })
  during.hold("findFiles")
  const activating = during.activate("extension.ts")
  await settle()
  await during.open("untitled:Untitled-1", "turtle")
  during.held[0].resolve()
  await (await activating).idle()
  assert.equal(during.clients.length, 1, "opened during the search")
  await during.deactivate()

  const after = window()
  const later = await after.activate("extension.ts")
  await after.open("untitled:Untitled-1", "turtle")
  await after.open("untitled:Untitled-2", "turtle")
  await later.idle()
  assert.equal(after.clients.length, 1, "opened after")
  await after.deactivate()
})

test("with no RDF document and no RDF file no client starts, and the extension still listens", async () => {
  const h = window({ "file:///work/notes.json": "{}" })
  const api = await h.activate("extension.ts")
  await h.open("file:///work/other.json", "json")
  await api.idle()
  await settle()
  assert.equal(h.clients.length, 0)
  await h.open("file:///work/a.ttl", "turtle")
  await api.idle()
  assert.equal(h.clients.length, 1)
  await h.deactivate()
})
