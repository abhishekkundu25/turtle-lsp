// Renaming a prefix that a shared prefixes.ttl declares renames it in every
// file that takes it from there, wherever the rename starts; files that
// declare the prefix themselves are left alone.
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import { isDeepStrictEqual } from "node:util"
import path from "node:path"
import { fileURLToPath } from "node:url"
import { startServer, tempDir, uriOf, positionOf } from "./lsp-client.mjs"

const files = {
  "prefixes.ttl": "@prefix ex: <http://example.org/> .\n@prefix taken: <http://taken.org/> .\n",
  "data.ttl": "ex:a ex:p ex:b .\n",
  "sub/deep.ttl": "ex:c ex:p ex:d .\n",
  "own.ttl": "@prefix ex: <http://other.org/> .\nex:e ex:p ex:f .\n",
  "nested/prefixes.ttl": "@prefix ex: <http://nested.org/> .\n",
  "nested/inner.ttl": "ex:g ex:p ex:h .\n",
  "clash/uses.ttl": "@prefix zz: <http://zz.org/> .\nex:i ex:p zz:j .\n",
  // Takes ex: from prefixes.ttl, then declares its own.
  "b.ttl": "ex:s ex:p ex:o .\n@prefix ex: <urn:local:> .\nex:t ex:p ex:o .\n",
  "q.rq": "SELECT * WHERE { ?s ex:p ?o }\n",
}

let ws, s
const file = (name) => path.join(ws, name)
const uri = (name) => uriOf(file(name))
const text = (name) => fs.readFileSync(file(name), "utf8")
// A URI from the server as a workspace-relative name with forward slashes.
const nameOf = (u) => path.relative(ws, fileURLToPath(u)).split(path.sep).join("/")

before(async () => {
  ws = tempDir("turtle-prefix-rename-")
  for (const [name, body] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(file(name)), { recursive: true })
    fs.writeFileSync(file(name), body)
  }
  s = await startServer({ cwd: ws, initializationOptions: { prefixes: { fromsettings: "http://settings.org/" } } })
})
after(async () => {
  try {
    await s?.stop()
  } finally {
    fs.rmSync(ws, { recursive: true, force: true })
  }
})

async function rename(name, needle, newName, offset = 1) {
  const t = text(name)
  s.open(uri(name), t)
  try {
    return await s.request("textDocument/rename", {
      textDocument: { uri: uri(name) },
      position: positionOf(t, needle, offset),
      newName,
    })
  } finally {
    s.close(uri(name))
  }
}

// Edits per file, relative to the workspace, as "line:char text". An edit
// changes only what differs: renaming ex to eg writes the g after the e.
function edited(edit) {
  const out = {}
  for (const [u, edits] of Object.entries(edit.changes ?? {})) {
    const name = nameOf(u)
    out[name] = [...edits]
      .sort((a, b) => a.range.start.line - b.range.start.line || a.range.start.character - b.range.start.character)
      .map((e) => `${e.range.start.line}:${e.range.start.character} ${e.newText}`)
  }
  return out
}

function apply(t, edits) {
  const offset = (p) => t.split("\n").slice(0, p.line).join("\n").length + (p.line ? 1 : 0) + p.character
  for (const e of [...edits].sort((a, b) => offset(b.range.start) - offset(a.range.start))) {
    t = t.slice(0, offset(e.range.start)) + e.newText + t.slice(offset(e.range.end))
  }
  return t
}

const shared = {
  "prefixes.ttl": ["0:9 g"],
  "data.ttl": ["0:1 g", "0:6 g", "0:11 g"],
  "sub/deep.ttl": ["0:1 g", "0:6 g", "0:11 g"],
  "clash/uses.ttl": ["1:1 g", "1:6 g"],
  "b.ttl": ["0:1 g", "0:6 g", "0:11 g"],
  "q.rq": ["0:21 g"],
}

test("renaming a prefix in prefixes.ttl renames it in the files that take it from there", async () => {
  // own.ttl declares ex: itself, and nested/ has its own prefixes.ttl.
  const edit = await rename("prefixes.ttl", "ex:", "eg")
  assert.deepEqual(edited(edit), shared)
})

test("renaming a shared prefix from a file that uses it renames it everywhere too", async () => {
  assert.deepEqual(edited(await rename("data.ttl", "ex:a", "eg")), shared)
  assert.deepEqual(edited(await rename("sub/deep.ttl", "ex:c", "eg:")), shared)
  // A use before the file's own declaration takes ex: from prefixes.ttl.
  assert.deepEqual(edited(await rename("b.ttl", "ex:s", "eg")), shared)
})

test("a shared rename stops at a file's own declaration and reaches its queries", async () => {
  const edit = await rename("prefixes.ttl", "ex:", "eg")
  const edits = Object.fromEntries(Object.entries(edit.changes).map(([u, e]) => [nameOf(u), e]))
  const after = (name) => apply(text(name), edits[name])
  assert.equal(after("b.ttl"), "eg:s eg:p eg:o .\n@prefix ex: <urn:local:> .\nex:t ex:p ex:o .\n")
  assert.equal(after("q.rq"), "SELECT * WHERE { ?s eg:p ?o }\n")
})

test("after a shared rename no file has an undeclared prefix", async () => {
  const edit = await rename("prefixes.ttl", "ex:", "eg")
  const after = {}
  for (const [u, edits] of Object.entries(edit.changes)) {
    const name = nameOf(u)
    after[name] = apply(text(name), edits)
  }
  assert.equal(after["prefixes.ttl"], "@prefix eg: <http://example.org/> .\n@prefix taken: <http://taken.org/> .\n")
  assert.equal(after["data.ttl"], "eg:a eg:p eg:b .\n")
  // The edited buffers, open and unsaved, as the editor has them after the rename.
  s.open(uri("prefixes.ttl"), after["prefixes.ttl"])
  try {
    for (const name of ["data.ttl", "sub/deep.ttl", "clash/uses.ttl", "b.ttl", "q.rq"]) {
      s.open(uri(name), after[name])
      const undeclared = (await s.diagnosticsFor(uri(name))).filter((d) => d.code === "undeclared-prefix")
      s.close(uri(name))
      assert.deepEqual(undeclared, [], name)
    }
  } finally {
    s.close(uri("prefixes.ttl"))
  }
})

test("a prefix the file declares itself is renamed only in that file", async () => {
  assert.deepEqual(edited(await rename("own.ttl", "ex:e", "eg")), {
    "own.ttl": ["0:9 g", "1:1 g", "1:6 g", "1:11 g"],
  })
  // After its own declaration, b.ttl's ex: is its own.
  assert.deepEqual(edited(await rename("b.ttl", "ex:t", "eg")), {
    "b.ttl": ["1:9 g", "2:1 g", "2:6 g", "2:11 g"],
  })
})

test("a nested prefixes.ttl is its own scope", async () => {
  assert.deepEqual(edited(await rename("nested/inner.ttl", "ex:g", "eg")), {
    "nested/prefixes.ttl": ["0:9 g"],
    "nested/inner.ttl": ["0:1 g", "0:6 g", "0:11 g"],
  })
})

test("a shared rename to a name already declared is refused", async () => {
  // prefixes.ttl declares taken:, and clash/uses.ttl declares zz: itself.
  await assert.rejects(rename("prefixes.ttl", "ex:", "taken"), /taken:.*already declared/)
  await assert.rejects(rename("data.ttl", "ex:a", "zz"), /zz:.*already declared.*clash/)
})

test("a prefix from the turtle.prefixes setting cannot be renamed in a file", async () => {
  fs.writeFileSync(file("settings-use.ttl"), "fromsettings:a fromsettings:p fromsettings:b .\n")
  await assert.rejects(rename("settings-use.ttl", "fromsettings:a", "fs"), /turtle\.prefixes/)
})

test("a shared prefix can be renamed and then renamed back", async () => {
  // own.ttl declares ex: itself but never uses eg:, so renaming eg: back to
  // ex: does not touch it and must not be refused because of it.
  const saved = {}
  const save = async (edit) => {
    for (const [u, edits] of Object.entries(edit.changes)) {
      const name = nameOf(u)
      saved[name] ??= text(name)
      fs.writeFileSync(file(name), apply(text(name), edits))
    }
    s.notify("workspace/didChangeWatchedFiles", {
      changes: Object.keys(edit.changes).map((uri) => ({ uri, type: 2 })),
    })
  }
  try {
    await save(await rename("prefixes.ttl", "ex:", "eg"))
    const expected = Object.fromEntries(
      Object.entries(shared).map(([name, edits]) => [name, edits.map((e) => e.replace(/ g$/, " x"))]),
    )
    // The server reads the saved files after the watch notification, and a
    // slow runner (Windows) answers the rename before it has read them all:
    // ask again until it has, up to 5 s.
    let back = await rename("prefixes.ttl", "eg:", "ex")
    for (let i = 0; i < 100 && !isDeepStrictEqual(edited(back), expected); i++) {
      await new Promise((r) => setTimeout(r, 50))
      back = await rename("prefixes.ttl", "eg:", "ex")
    }
    assert.deepEqual(edited(back), expected)
    await save(back)
    for (const [name, original] of Object.entries(saved)) assert.equal(text(name), original, name)
  } finally {
    for (const [name, original] of Object.entries(saved)) fs.writeFileSync(file(name), original)
    s.notify("workspace/didChangeWatchedFiles", {
      changes: Object.keys(saved).map((name) => ({ uri: uri(name), type: 2 })),
    })
  }
})

// A1/S9/S9-8: after a save of prefixes.ttl the closed files below it are
// parsed again on a thread. A rename that the server reads together with
// the save waits for that parse, so no file that uses the term is left out.
test("a rename sent with the save of prefixes.ttl edits every file that uses the term", { timeout: 60_000 }, async () => {
  const dir = tempDir("turtle-prefix-rename-save-")
  const at = (name) => uriOf(path.join(dir, name))
  const OLD = "@prefix ex: <http://example.org/old#> .\n@prefix f: <http://example.org/filler#> .\n"
  const NEW = "@prefix ex: <http://example.org/new#> .\n@prefix f: <http://example.org/filler2#> .\n"
  fs.writeFileSync(path.join(dir, "prefixes.ttl"), OLD)
  // A closed file that uses the project prefix.
  fs.writeFileSync(path.join(dir, "a.ttl"), "ex:Thing a ex:Class .\n")
  for (let i = 0; i < 200; i++) {
    let t = ""
    for (let j = 0; j < 200; j++) t += `f:s${i}_${j} f:p f:o${j} .\n`
    fs.writeFileSync(path.join(dir, `filler${i}.ttl`), t)
  }
  const server = await startServer({ cwd: dir })
  try {
    const text = "<http://example.org/x> a <http://example.org/new#Thing> .\n"
    server.open(at("b.ttl"), text)
    server.open(at("prefixes.ttl"), OLD)
    // Past the initial index.
    await server.request("workspace/symbol", { query: "" })
    server.change(at("prefixes.ttl"), NEW)
    fs.writeFileSync(path.join(dir, "prefixes.ttl"), NEW)
    // The change is written before the raw messages: an answer says so.
    await server.request("textDocument/foldingRange", { textDocument: { uri: at("b.ttl") } })
    server.sendRaw([
      { method: "textDocument/didSave", params: { textDocument: { uri: at("prefixes.ttl") } } },
      {
        id: "raw-rename-with-save",
        method: "textDocument/rename",
        params: {
          textDocument: { uri: at("b.ttl") },
          position: positionOf(text, "<http://example.org/new#Thing>", 3),
          newName: "http://example.org/new#Renamed",
        },
      },
    ])
    const answer = await server.rawResponse("raw-rename-with-save", 30000)
    const files = Object.keys(answer.result?.changes ?? {}).map((u) => path.basename(fileURLToPath(u)))
    assert.deepEqual(files.sort(), ["a.ttl", "b.ttl"], JSON.stringify(answer).slice(0, 400))
  } finally {
    await server.stop()
    fs.rmSync(dir, { recursive: true, force: true })
  }
})

test("a prefix is renamed only to a valid prefix name", async () => {
  // PN_PREFIX: starts with a letter, no trailing dot, no colon or space.
  for (const bad of ["1x", "a.", "-a", "_a", "a b", "a:b", "é!"]) {
    await assert.rejects(rename("data.ttl", "ex:a", bad), /not a valid prefix name/, bad)
  }
  for (const ok of ["a.b", "a-1", "é"]) {
    const edit = await rename("data.ttl", "ex:a", ok)
    assert.ok(edited(edit)["data.ttl"].every((e) => e.endsWith(` ${ok}`)), ok)
  }
})

// A1/A4/A4-06: y.ttl writes b: from the settings and no a:. Renaming the
// shared a: to b would make its names read prefixes.ttl's namespace: the
// rename is refused, naming y.ttl, and no file changes.
test("a shared prefix is not renamed to a name another served file already uses", async () => {
  const dir = tempDir("turtle-prefix-rename-taken-")
  const files = {
    "prefixes.ttl": "@prefix a: <http://a.example/> .\n",
    "x.ttl": "a:s a:p a:o .\n",
    "y.ttl": "b:s b:p b:o .\n",
  }
  for (const [name, body] of Object.entries(files)) fs.writeFileSync(path.join(dir, name), body)
  const server = await startServer({ cwd: dir, initializationOptions: { prefixes: { b: "http://settings.example/" } } })
  try {
    await server.request("workspace/symbol", { query: "" })
    const u = uriOf(path.join(dir, "prefixes.ttl"))
    server.open(u, files["prefixes.ttl"])
    const rename = server.request("textDocument/rename", {
      textDocument: { uri: u },
      position: positionOf(files["prefixes.ttl"], "a:", 1),
      newName: "b",
    })
    await assert.rejects(rename, /prefix 'b:' is already used in .*y\.ttl/)
  } finally {
    await server.stop()
    fs.rmSync(dir, { recursive: true, force: true })
  }
})

// B2/T1/b2-T1-5: a prefix is found by its binding. The ex: of prefixes.ttl
// is used in every file it serves (b.ttl before its own declaration); the
// ex: b.ttl declares is used in b.ttl after it, and only there.
const where = (locs) => locs.map((l) => `${nameOf(l.uri)}@${l.range.start.line}:${l.range.start.character}`).sort()
const sharedUses = [
  "prefixes.ttl@0:8",
  "data.ttl@0:0",
  "data.ttl@0:5",
  "data.ttl@0:10",
  "sub/deep.ttl@0:0",
  "sub/deep.ttl@0:5",
  "sub/deep.ttl@0:10",
  "clash/uses.ttl@1:0",
  "clash/uses.ttl@1:5",
  "b.ttl@0:0",
  "b.ttl@0:5",
  "b.ttl@0:10",
  "q.rq@0:20",
].sort()

async function references(name, needle, offset = 1) {
  s.open(uri(name), text(name))
  try {
    await s.request("workspace/symbol", { query: "" })
    return await s.request("textDocument/references", {
      textDocument: { uri: uri(name) },
      position: positionOf(text(name), needle, offset),
      context: { includeDeclaration: true },
    })
  } finally {
    s.close(uri(name))
  }
}

test("references of a shared prefix list the files it serves; of a local one, this file", async () => {
  assert.deepEqual(where(await references("prefixes.ttl", "ex:")), sharedUses)
  assert.deepEqual(where(await references("b.ttl", "ex:s")), sharedUses)
  assert.deepEqual(where(await references("q.rq", "ex:p")), sharedUses)
  assert.deepEqual(where(await references("b.ttl", "ex:t")), ["b.ttl@1:8", "b.ttl@2:0", "b.ttl@2:10", "b.ttl@2:5"])
})

test("highlights of a prefix are the uses of its binding", async () => {
  const highlights = async (needle) => {
    s.open(uri("b.ttl"), text("b.ttl"))
    try {
      const h = await s.request("textDocument/documentHighlight", {
        textDocument: { uri: uri("b.ttl") },
        position: positionOf(text("b.ttl"), needle, 1),
      })
      return h.map((x) => `${x.range.start.line}:${x.range.start.character}`).sort()
    } finally {
      s.close(uri("b.ttl"))
    }
  }
  assert.deepEqual(await highlights("ex:s"), ["0:0", "0:10", "0:5"])
  assert.deepEqual(await highlights("ex:t"), ["1:8", "2:0", "2:10", "2:5"])
})
