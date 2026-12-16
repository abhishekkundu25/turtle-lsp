// The browser entry's file sync (src/web/files.ts) and what listens to it,
// against the stand-in for `vscode`: the server holds the files the last scan
// found, a file dropped past the caps is named, and the graph hears of new files.
import { test } from "node:test"
import assert from "node:assert/strict"
import { createHost, settle } from "./host.mjs"

const TEXT = "<urn:a> <urn:b> <urn:c> .\n"
const FILES = "turtle/web/files"

/** The files `client`'s server holds, from the file notifications it was sent. */
function held(client) {
  const files = new Set()
  for (const { method, params } of client.notifications) {
    if (method !== FILES) continue
    for (const { uri } of params.changed) files.add(uri)
    for (const uri of params.deleted) files.delete(uri)
  }
  return [...files]
}

/** Lets every held read of the settings file through: each server start reads it before it sends the files. */
async function passSettings(h) {
  for (;;) {
    await settle()
    const settings = h.held.find((x) => x.uri.endsWith("/turtle-lsp.json"))
    if (!settings) break
    settings.resolve()
  }
}

/** Activates the browser entry with workspace reads held; the settings file read is let through. */
async function activateHolding(h) {
  h.hold("readFile")
  const activating = h.activate("web/extension.ts")
  await passSettings(h)
  const api = await activating
  await api.idle()
  await settle()
  return api
}

test("a scan that no longer finds a file tells the server it is gone", async () => {
  const h = createHost({
    folders: ["memfs://main", "memfs://ws"],
    documents: [["memfs://main/open.ttl", "turtle"]],
    files: { "memfs://ws/a.ttl": TEXT },
  })
  const api = await activateHolding(h)
  const [read] = h.held
  assert.equal(read?.uri, "memfs://ws/a.ttl")
  // The folder goes while its file is read, and the server restarts.
  await h.setFolders(["memfs://main"])
  await h.commands.get("turtle.restartServer")()
  await passSettings(h)
  await api.idle()
  read.resolve()
  h.release("readFile")
  await settle()
  const fresh = api.client()
  assert.equal(h.clients.length, 2)
  assert.ok(
    fresh.notifications.some((n) => n.method === FILES && n.params.deleted.includes("memfs://ws/a.ttl")),
    "the new worker was not told a.ttl is gone",
  )
  assert.deepEqual(held(fresh), [])
  await h.deactivate()
})

test("a watched file that outgrows the limit is named in a message, once", async () => {
  const uri = "memfs://ws/big.ttl"
  const h = createHost({ folders: ["memfs://ws"], documents: [["memfs://ws/open.ttl", "turtle"]], files: { [uri]: TEXT } })
  const api = await h.activate("web/extension.ts")
  await api.idle()
  await settle()
  assert.deepEqual(held(api.client()), [uri])
  h.files.set(uri, new Uint8Array(51 * 1024 * 1024))
  h.fileEvent("change", uri)
  await settle()
  assert.deepEqual(held(api.client()), [])
  const notices = () => h.shown.filter((m) => m.level === "information")
  assert.equal(notices().length, 1, `notices: ${notices().length}`)
  assert.match(notices()[0].message, /big\.ttl/)
  assert.match(notices()[0].message, /50 MB/)
  h.fileEvent("change", uri)
  await settle()
  assert.equal(notices().length, 1, "a second message for the same file")
  await h.deactivate()
})

test("a graph opened during the first read shows the files once they are sent", async () => {
  // 201 files: two batches of the read.
  const files = Object.fromEntries(Array.from({ length: 201 }, (_, i) => [`memfs://ws/f${i}.ttl`, TEXT]))
  const h = createHost({ folders: ["memfs://ws"], documents: [["memfs://ws/f0.ttl", "turtle"]], files })
  await activateHolding(h)
  await h.commands.get("turtle.showGraph")()
  const [graph] = h.panels
  const refreshes = () => graph.posted.filter((m) => m.type === "refresh").length
  h.release("readFile")
  for (const read of [...h.held]) read.resolve()
  await settle()
  await h.advance(500)
  assert.equal(refreshes(), 1, `refresh messages: ${refreshes()}`)
  await h.deactivate()
})
