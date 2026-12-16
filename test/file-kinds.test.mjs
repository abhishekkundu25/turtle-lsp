// The file-kind table (data/file-kinds.json, held equal to
// src/workspace/kinds.rs by a Rust test) against the JetBrains plugin, which
// cannot read it: every document the server reads is mapped to the server,
// with the table's language id.
import { test } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"

const read = (file) => fs.readFileSync(new URL(`../${file}`, import.meta.url), "utf8")
const rows = JSON.parse(read("data/file-kinds.json"))
const served = rows.filter((row) => row.kind.startsWith("rdf/") || row.kind === "ontology" || row.kind === "sparql")

test("the JetBrains plugin maps every row of the file-kind table", () => {
  const xml = read("editors/jetbrains/src/main/resources/META-INF/plugin.xml")
  const mappings = [...xml.matchAll(/<fileNamePatternMapping patterns="([^"]*)" serverId="turtleLsp" languageId="([^"]*)"\/>/g)].map(
    ([, patterns, languageId]) => ({ patterns: patterns.split(";"), languageId }),
  )
  assert.ok(served.length > 0 && mappings.length > 0)
  for (const { pattern, languageId } of served) {
    const mapping = mappings.find((m) => m.patterns.includes(`*.${pattern}`))
    assert.ok(mapping, `*.${pattern} is not mapped: ${JSON.stringify(mappings)}`)
    assert.equal(mapping.languageId, languageId, `*.${pattern}`)
  }
})
