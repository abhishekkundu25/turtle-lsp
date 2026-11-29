// Each diagnostic the language server publishes links to its code's page
// (`codeDescription.href`), so an editor shows the code as a link.
import { test } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import path from "node:path"
import { startServer, tempDir, uriOf } from "./lsp-client.mjs"

const TEXT = `@prefix foaf: <http://xmlns.com/foaf/0.1/> .

ex:alice ex:knows ex:bob .
`

test("a published diagnostic's codeDescription.href names its code's page", async () => {
  const dir = tempDir("turtle-code-description-")
  const file = path.join(dir, "people.ttl")
  fs.writeFileSync(file, TEXT)
  const s = await startServer({ cwd: dir })
  try {
    const uri = uriOf(file)
    s.open(uri, TEXT)
    const diags = await s.diagnosticsFor(uri)
    const codes = diags.map((d) => d.code).sort()
    assert.deepEqual([...new Set(codes)], ["undeclared-prefix", "unused-prefix"], JSON.stringify(diags))
    for (const d of diags) {
      const href = new URL(d.codeDescription?.href ?? "", "invalid:/")
      assert.equal(href.protocol, "https:", JSON.stringify(d))
      assert.ok(href.pathname.endsWith(`/codes/${d.code}/`), `${d.code}: ${href}`)
    }
  } finally {
    await s.stop()
    fs.rmSync(dir, { recursive: true, force: true })
  }
})
