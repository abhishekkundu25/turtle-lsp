// The examples in `turtle-lsp --help` run as written: each is read from the
// help text and run in a small workspace, so an example that stops working
// fails here instead of misleading the agent that copies it.
import { test } from "node:test"
import assert from "node:assert/strict"
import { spawnSync } from "node:child_process"
import fs from "node:fs"
import path from "node:path"
import { serverPath, tempDir } from "./lsp-client.mjs"

const PREFIXES = "@prefix ex: <http://example.org/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n"
const FILES = {
  ".git/HEAD": "",
  "prefixes.ttl": PREFIXES,
  "data/people.ttl": 'ex:Person a rdfs:Class ; rdfs:label "Person" .\nex:ann a ex:Person ; rdfs:label "Ann" .\n',
  "new.ttl": 'ex:bob   a ex:Person;rdfs:label "Bob".\n',
}

function examples() {
  const help = spawnSync(serverPath, ["--help"], { encoding: "utf8" }).stdout
  const at = help.indexOf("\nExamples:\n")
  assert.ok(at >= 0, "the help has an Examples section")
  // A command is indented two spaces; its description four more.
  return help
    .slice(at)
    .split("\n")
    .filter((l) => /^  \S/.test(l))
    .map((l) => l.trim())
}

test("the help has examples, and each runs as written", (t) => {
  const ws = tempDir("turtle-cli-examples-")
  t.after(() => fs.rmSync(ws, { recursive: true, force: true }))
  for (const [name, text] of Object.entries(FILES)) {
    fs.mkdirSync(path.dirname(path.join(ws, name)), { recursive: true })
    fs.writeFileSync(path.join(ws, name), text)
  }
  fs.mkdirSync(path.join(ws, ".cache"))
  const list = examples()
  assert.ok(list.length >= 5, list.join("\n"))
  for (const line of list) {
    // `turtle-lsp` is the binary under test, wherever it is.
    const command = line.replaceAll(/\bturtle-lsp\b/g, `'${serverPath}'`)
    const r = spawnSync("sh", ["-c", command], {
      cwd: ws,
      encoding: "utf8",
      timeout: 60000,
      env: { ...process.env, TURTLE_LSP_CACHE_DIR: path.join(ws, ".cache") },
    })
    // 0 or 1 (problems found): never 2, the tool failing.
    assert.ok(r.status === 0 || r.status === 1, `${line}\nexit ${r.status}\n${r.stdout}${r.stderr}`)
    if (line.includes("--format json")) assert.doesNotThrow(() => JSON.parse(r.stdout), line)
    if (/format -|explain|query/.test(line)) assert.ok(r.stdout.trim().length > 0, `${line}: no output`)
  }
  assert.equal(fs.existsSync(path.join(ws, "data", "new.ttl")), false, "checking standard input wrote no file")
})

// Each cause of an exit code the help of `check` and `format` lists, with
// the code it states.
test("each exit-code cause the help of check and format lists gives that code", (t) => {
  const PREFIXES_ONLY = { ".git/HEAD": "", "prefixes.ttl": PREFIXES }
  const clean = 'ex:ann a ex:Person ; rdfs:label "Ann" .\n'
  const big = (ws) => fs.truncateSync(path.join(ws, "big.ttl"), 50 * 1024 * 1024 + 1)
  const rows = [
    ["check: clean", { "a.ttl": clean }, ["check"], 0],
    ["check: errors", { "a.ttl": "ex:a ex:b\n" }, ["check"], 1],
    ["check: too many warnings", { "a.ttl": 'ex:a rdfs:lable "x" .\n' }, ["check", "--max-warnings", "0"], 1],
    ["check: a file cannot be read (not UTF-8)", { "a.ttl": Buffer.from([0x65, 0x78, 0x3a, 0xff, 0x0a]) }, ["check"], 2],
    ["check: a named file was skipped", { "a.ttl": clean, "notes.txt": "x\n" }, ["check", "notes.txt"], 2],
    ["check: a file over 50 MB was skipped", { "a.ttl": clean, "big.ttl": "" }, ["check"], 2, big],
    ["check: the scan stopped at its limit", { "a.ttl": clean, "b.ttl": clean }, ["check"], 2, null, { TURTLE_LSP_MAX_FILES: "1" }],
    ["check: a path that does not exist", { "a.ttl": clean }, ["check", "nope.ttl"], 2],
    ["format: done", { "a.ttl": clean }, ["format"], 0],
    ["format --check: a file would change", { "a.ttl": "ex:a   ex:b ex:c.\n" }, ["format", "--check"], 1],
    ["format: a file could not be formatted", { "a.ttl": "ex:a ex:b\n" }, ["format", "a.ttl"], 2],
    ["format: a named file was left out", { "a.ttl": clean, "notes.txt": "x\n" }, ["format", "notes.txt"], 2],
    ["format: a file over 50 MB was left out", { "a.ttl": clean, "big.ttl": "" }, ["format"], 2, big],
  ]
  for (const [name, files, args, code, prepare, env = {}] of rows) {
    const ws = tempDir("turtle-cli-exit-")
    t.after(() => fs.rmSync(ws, { recursive: true, force: true }))
    for (const [f, text] of Object.entries({ ...PREFIXES_ONLY, ...files })) {
      fs.mkdirSync(path.dirname(path.join(ws, f)), { recursive: true })
      fs.writeFileSync(path.join(ws, f), text)
    }
    prepare?.(ws)
    const r = spawnSync(serverPath, args, {
      cwd: ws,
      encoding: "utf8",
      timeout: 60000,
      env: { ...process.env, TURTLE_LSP_CACHE_DIR: path.join(ws, ".cache"), ...env },
    })
    assert.equal(r.status, code, `${name}\n${r.stdout}${r.stderr}`)
  }
})
