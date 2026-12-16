// What the extension sends the server when the settings change. The server
// reads the `turtle` section of `settings` (as a client that sends the whole
// configuration does), so the user's settings go inside that section.
import { test } from "node:test"
import assert from "node:assert/strict"
import { configurationChange, settingsFileReloads, settingsFrom } from "../src/client.ts"

test("a settings change goes to the server as the turtle section of settings", () => {
  const settings = { format: { lineWidth: 80 }, imports: { network: false } }
  assert.deepEqual(configurationChange(settings), { settings: { turtle: settings } })
})

test("no settings set is an empty turtle section, not a bare object", () => {
  // An empty section still replaces the settings the server started with.
  assert.deepEqual(configurationChange({}), { settings: { turtle: {} } })
})

// The browser reads turtle-lsp.json's bytes (the worker has no disk) and hands
// them to the engine, which reads them as the native server reads the file.
// Reloads run one at a time, in the order asked.

test("two quick saves of turtle-lsp.json leave the newer one in force, and a failed read clears the file", async () => {
  // The second save's read ends before the first's.
  const reads = [
    () => new Promise((r) => setTimeout(() => r('{"format.lineWidth": 100}'), 30)),
    () => Promise.resolve('{"format.lineWidth": 80}'),
    () => Promise.reject(new Error("the file system is gone")),
  ]
  const sent = []
  const reload = settingsFileReloads(() => reads.shift()(), (text) => void sent.push(text))
  await Promise.all([reload(), reload()])
  assert.deepEqual(sent, ['{"format.lineWidth": 100}', '{"format.lineWidth": 80}'], `sent: ${sent}`)
  await reload()
  assert.equal(sent.at(-1), null, "a failed read clears the file, as the server on the desktop does")
  // A reload after a failure runs.
  reads.push(() => Promise.resolve('{"format.lineWidth": 90}'))
  await reload()
  assert.equal(sent.at(-1), '{"format.lineWidth": 90}')
})

// JSON.parse keeps "__proto__" as an own key; none may reach a prototype.
const prototypeKeys = () => Object.getOwnPropertyNames(Object.prototype).sort()

test("prefixes merged across scopes from a workspace's settings skip __proto__", () => {
  // .vscode/settings.json comes with the repository too.
  const before = prototypeKeys()
  const settings = settingsFrom({
    properties: { "turtle.prefixes": {} },
    restricted: [],
    trusted: true,
    inspect: () => ({ globalValue: { ex: "http://example.org/" }, workspaceValue: JSON.parse('{"__proto__": {"polluted": true}, "my": "http://my/"}') }),
  })
  assert.deepEqual(settings, { prefixes: { ex: "http://example.org/", my: "http://my/" } })
  assert.equal(Object.getPrototypeOf(settings.prefixes), Object.prototype)
  assert.equal(settings.prefixes.polluted, undefined)
  assert.equal(({}).polluted, undefined)
  assert.deepEqual(prototypeKeys(), before)
})
