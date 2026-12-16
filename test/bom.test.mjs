// A leading UTF-8 byte order mark is no character of a file: every reader of
// a disk file drops it. One table, a row per way a file reaches the server or
// the command line from disk: the answer with the mark is the answer without
// it. A new reader gets a row.
import { test } from "node:test"
import assert from "node:assert/strict"
import { spawnSync } from "node:child_process"
import fs from "node:fs"
import path from "node:path"
import { serverPath, startServer, tempDir, uriOf } from "./lsp-client.mjs"

const BOM = "﻿"
const DATA = `@prefix ex: <http://example.org/> .\nex:alice ex:name "Alice" .\n`
const QUERY = `PREFIX ex: <http://example.org/>\nSELECT ?name WHERE { ?s ex:name ?name }\n`
// A file with a prefix it does not use, and the setting that says not to report it.
const UNUSED = `@prefix ex: <http://example.org/> .\n@prefix un: <http://example.org/unused#> .\nex:a ex:p ex:b .\n`
const SETTINGS = JSON.stringify({ lint: { ignore: ["unused-prefix"] } })

// A folder with `files` ({relative path: text}); removed after the test.
function folder(t, files) {
  const dir = tempDir("turtle-bom-")
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }))
  for (const [name, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(dir, name)), { recursive: true })
    fs.writeFileSync(path.join(dir, name), text)
  }
  return dir
}

// `turtle-lsp check --root . <args>` in `cwd`: what it prints and its exit code.
function check(cwd, args = []) {
  const r = spawnSync(serverPath, ["check", "--root", ".", ...args], {
    cwd,
    encoding: "utf8",
    timeout: 60000,
    env: { ...process.env, TURTLE_LSP_CACHE_DIR: path.join(cwd, ".cache"), NO_COLOR: "1" },
  })
  return { code: r.status, out: r.stdout, err: r.stderr }
}

// A server on `dir`, stopped after `use`.
async function withServer(dir, use, capabilities = {}) {
  const s = await startServer({ cwd: dir, capabilities })
  try {
    return await use(s)
  } finally {
    await s.stop()
  }
}

// Run query on `names.rq` of `dir`, which is not open: the answer a client
// with `turtle/queryResults` gets.
const runQuery = (dir) =>
  withServer(
    dir,
    async (s) => (await s.request("workspace/executeCommand", { command: "turtle.runQuery", arguments: [uriOf(path.join(dir, "names.rq"))] })).answer,
    { experimental: { "turtle/queryResults": true } },
  )
const oneName = (answer) => assert.deepEqual(answer.results?.bindings, [{ name: { type: "literal", value: "Alice" } }], JSON.stringify(answer))

// Each row: `answer(t, mark)` builds its files with `mark` at the start of
// the file under test and gives the answer; `holds(answer)` says the answer
// is the one of a file that was read.
const ROWS = [
  {
    name: "a closed Turtle file in the index",
    answer: (t, mark) => runQuery(folder(t, { "people.ttl": mark + DATA, "names.rq": QUERY })),
    holds: oneName,
  },
  {
    name: "a closed query file for Run query",
    answer: (t, mark) => runQuery(folder(t, { "people.ttl": DATA, "names.rq": mark + QUERY })),
    holds: oneName,
  },
  {
    name: "turtle-lsp.json for the server",
    answer: (t, mark) => {
      const dir = folder(t, { "turtle-lsp.json": mark + SETTINGS })
      return withServer(dir, async (s) => {
        const uri = uriOf(path.join(dir, "a.ttl"))
        s.open(uri, UNUSED)
        const codes = (await s.diagnosticsFor(uri)).map((d) => d.code)
        return { codes, messages: s.messages.map((m) => m.message.replaceAll(dir, "")) }
      })
    },
    holds: (a) => assert.deepEqual(a, { codes: [], messages: [] }),
  },
  {
    name: "turtle-lsp.json for check",
    answer: (t, mark) => check(folder(t, { "turtle-lsp.json": mark + SETTINGS, "a.ttl": UNUSED })),
    holds: (a) => assert.deepEqual(a, { code: 0, out: "", err: "" }),
  },
  {
    // In a folder the index does not look into, so only the import reads it.
    name: "a file: import",
    answer: (t, mark) => {
      const lib = `${mark}@prefix ex: <http://example.org/> .\n@prefix owl: <http://www.w3.org/2002/07/owl#> .\nex:Person a owl:Class .\n`
      const dir = folder(t, { "node_modules/lib/lib.ttl": lib })
      const iri = uriOf(path.join(dir, "node_modules", "lib", "lib.ttl"))
      const app = `@prefix ex: <http://example.org/> .\n@prefix owl: <http://www.w3.org/2002/07/owl#> .\n<http://example.org/app> a owl:Ontology ; owl:imports <${iri}> .\nex:alice a ex:Person .\n`
      fs.writeFileSync(path.join(dir, "app.ttl"), app)
      const r = check(dir)
      return { ...r, out: r.out.replaceAll(iri, "<lib>") }
    },
    holds: (a) => assert.deepEqual(a, { code: 0, out: "", err: "" }),
  },
  {
    name: "a JSON-LD context file",
    answer: (t, mark) =>
      check(
        folder(t, {
          "context.jsonld": `${mark}{"@context": {"name": "http://example.org/name"}}\n`,
          "doc.jsonld": `{"@context": "context.jsonld", "@id": "http://example.org/alice", "name": "Alice"}\n`,
        }),
        ["doc.jsonld"],
      ),
    holds: (a) => assert.deepEqual(a, { code: 0, out: "", err: "" }),
  },
  {
    name: "an .ofn file opened with the mark in its text",
    answer: (t, mark) => {
      const dir = folder(t, {})
      return withServer(dir, async (s) => {
        const uri = uriOf(path.join(dir, "onto.ofn"))
        s.open(uri, `${mark}Ont`, "ofn")
        await s.diagnosticsFor(uri)
        const res = await s.request("textDocument/completion", { textDocument: { uri }, position: { line: 0, character: mark.length + 3 } })
        // The item and how many characters before the cursor its edit starts.
        return (res?.items ?? res ?? []).map((i) => [i.label, mark.length + 3 - i.textEdit.range.start.character])
      })
    },
    holds: (a) => assert.deepEqual(a, [["Ontology", 3]]),
  },
]

for (const row of ROWS) {
  test(`${row.name}: the answer with a byte order mark is the answer without it`, async (t) => {
    const plain = await row.answer(t, "")
    row.holds(plain)
    assert.deepEqual(await row.answer(t, BOM), plain)
  })
}

test("Run query on a closed query file that starts with a byte order mark answers its rows", async (t) => {
  oneName(await runQuery(folder(t, { "people.ttl": DATA, "names.rq": BOM + QUERY })))
})

test("check: a turtle-lsp.json that starts with a byte order mark is read, without a warning", (t) => {
  const r = check(folder(t, { "turtle-lsp.json": BOM + SETTINGS, "a.ttl": UNUSED }))
  assert.doesNotMatch(r.err, /using the default settings/)
  assert.deepEqual(r, { code: 0, out: "", err: "" })
})
