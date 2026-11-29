// The engine's `codes` operation, which the code pages are built from: every
// code of data/codes/examples.json (test/code-examples.test.mjs holds that
// file to `turtle-lsp codes`), each with its page and its example. And the
// editor's language server links a diagnostic to the same page. Run
// `node web/build.mjs` first.
import { test, before } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import path from "node:path"
import { fileURLToPath } from "node:url"
import { createEngine } from "../app/engine.js"
import { EmbeddedServer } from "../app/lsp-host.js"

const here = path.dirname(fileURLToPath(import.meta.url))
const examples = JSON.parse(fs.readFileSync(path.join(here, "..", "..", "data", "codes", "examples.json"), "utf8"))

let engine
before(async () => {
  engine = await createEngine(fs.readFileSync(path.join(here, "..", "app", "engine.wasm")))
})

test("codes: the site, and every code with its description, default, page and example", () => {
  const { site, codes } = engine.call("codes", {})
  assert.deepEqual(codes.map((c) => c.code).sort(), Object.keys(examples.codes).sort())
  assert.match(site, /^https:\/\/[^/]+\/(.*\/)?$/)
  for (const c of codes) {
    assert.deepEqual(Object.keys(c).sort(), ["code", "default", "description", "example", "href"], c.code)
    assert.equal(c.href, `${site}codes/${c.code}/`)
    assert.ok(c.description.length > 0, c.code)
    assert.ok(c.default === "on" || c.default === "off", c.code)
    assert.deepEqual(c.example, examples.codes[c.code], c.code)
  }
  assert.equal(codes.find((c) => c.code === "undeclared-prefix").default, "on")
  assert.equal(codes.find((c) => c.code === "missing-label").default, "off")
})

test("the editor's language server links a diagnostic to its code's page", async () => {
  const { codes } = engine.call("codes", {})
  const server = new EmbeddedServer(engine)
  await server.initialize({ processId: null, rootUri: null, capabilities: {} })
  const uri = "file:///work/people.ttl"
  server.notify("textDocument/didOpen", { textDocument: { uri, languageId: "turtle", version: 1, text: "ex:alice ex:knows ex:bob .\n" } })
  await server.settle()
  const diagnostics = server.diagnostics(uri)
  assert.ok(diagnostics.some((d) => d.code === "undeclared-prefix"), JSON.stringify(diagnostics))
  for (const d of diagnostics) {
    assert.equal(d.codeDescription?.href, codes.find((c) => c.code === d.code).href, JSON.stringify(d))
  }
})
