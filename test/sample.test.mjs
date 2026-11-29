// The sample workspace, samples/workspace: the one source of the RDF Editor's
// sample and the Toolbox's sample sets, and a folder to open in VS Code or
// Neovim. `turtle-lsp check` on a copy of it reports exactly the problems its
// problems.tsv promises, it has a file of every kind the server reads, and
// web/build.mjs carries it to the pages file for file.
import { test } from "node:test"
import assert from "node:assert/strict"
import { spawnSync } from "node:child_process"
import fs from "node:fs"
import path from "node:path"
import { fileURLToPath, pathToFileURL } from "node:url"
import { serverPath, tempDir } from "./lsp-client.mjs"
import { sampleModule } from "../web/build.mjs"

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")
const SAMPLE = path.join(root, "samples", "workspace")
const PROMISED = "problems.tsv"

// Every file under `dir`, as sorted "/"-separated paths; hidden ones are not
// part of the sample.
function walk(dir, sub = "") {
  return fs
    .readdirSync(path.join(dir, sub), { withFileTypes: true })
    .filter((e) => !e.name.startsWith("."))
    .flatMap((e) => (e.isDirectory() ? walk(dir, `${sub}${e.name}/`) : [`${sub}${e.name}`]))
    .sort()
}

// problems.tsv: rows of path, code and count, tab-separated; `#` starts a
// comment line. As { path: { code: count } }.
function promised() {
  const out = {}
  for (const line of fs.readFileSync(path.join(SAMPLE, PROMISED), "utf8").split("\n")) {
    if (!line.trim() || line.startsWith("#")) continue
    const [file, code, count, ...rest] = line.split("\t")
    assert.ok(file && code && /^[1-9]\d*$/.test(count) && rest.length === 0, `${PROMISED}: not a row of path, code and count: ${JSON.stringify(line)}`)
    assert.ok(fs.existsSync(path.join(SAMPLE, file)), `${PROMISED}: no file ${file}`)
    out[file] ??= {}
    assert.equal(out[file][code], undefined, `${PROMISED}: ${file} ${code} twice`)
    out[file][code] = Number(count)
  }
  return out
}

// What the server reads, from the file-kinds table: every extension, and the
// file names (the catalog's, and the settings file's).
function kinds() {
  const src = (p) => fs.readFileSync(path.join(root, "src", p), "utf8")
  const extensions = [...src("workspace/kinds.rs").matchAll(/\bext\("(\w+)"/g)].map((m) => m[1])
  assert.ok(extensions.length >= 10 && extensions.includes("ttl"), `the extensions read from src/workspace/kinds.rs: ${extensions}`)
  assert.match(src("workspace/kinds.rs"), /Pattern::Name\(CATALOG_FILE\)/)
  const catalog = src("imports/mod.rs").match(/const CATALOG_FILE: &str = "([^"]+)"/)[1]
  const settings = src("settings.rs").match(/const SETTINGS_FILE: &str = "([^"]+)"/)[1]
  return { extensions, names: [catalog, settings] }
}

// A folder of its own outside the repository, removed after the test.
function scratch(t, prefix) {
  const dir = tempDir(prefix)
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }))
  return dir
}

test("check on a copy of the sample reports exactly the problems it promises, file by file", (t) => {
  // A copy, never the folder itself: nothing a run does can touch the sample.
  const dir = scratch(t, "turtle-sample-")
  fs.cpSync(SAMPLE, dir, { recursive: true })
  const r = spawnSync(serverPath, ["check", "--root", dir, "--format", "json", dir], {
    encoding: "utf8",
    timeout: 60_000,
    env: { ...process.env, TURTLE_LSP_CACHE_DIR: scratch(t, "turtle-sample-cache-"), NO_COLOR: "1" },
  })
  assert.equal(r.status, 1, `check exits 1 on the deliberate errors\n${r.stderr}`)
  const report = JSON.parse(r.stdout)
  assert.equal(report.summary.notShown, 0)
  const got = {}
  for (const f of report.files) {
    const file = path.relative(dir, f.path).split(path.sep).join("/")
    for (const d of f.diagnostics) {
      got[file] ??= {}
      got[file][d.code] = (got[file][d.code] ?? 0) + 1
    }
  }
  assert.deepEqual(got, promised())
})

test("the sample has a file of every extension in the file-kinds table, a settings file and a catalog", () => {
  const files = walk(SAMPLE)
  const { extensions, names } = kinds()
  for (const ext of extensions) assert.ok(files.some((f) => f.endsWith(`.${ext}`)), `no .${ext} file in samples/workspace`)
  for (const name of names) assert.ok(files.includes(name), `no ${name} at the top of samples/workspace`)
})

test("the pages' sample is the folder, file for file, and every set names files in it", async (t) => {
  const module = sampleModule(SAMPLE)
  // web/app/samples.js beside the generated module, as the web build leaves them.
  const dir = scratch(t, "turtle-sample-module-")
  fs.writeFileSync(path.join(dir, "sample-files.js"), module)
  for (const f of ["samples.js", "files.js"]) fs.copyFileSync(path.join(root, "web", "app", f), path.join(dir, f))
  const { FILES } = await import(pathToFileURL(path.join(dir, "sample-files.js")).href)
  const { SETS, WORKSPACE } = await import(pathToFileURL(path.join(dir, "samples.js")).href)
  const { taken } = await import(pathToFileURL(path.join(dir, "files.js")).href)

  const folder = walk(SAMPLE).filter((p) => p !== PROMISED)
  assert.deepEqual(Object.keys(FILES), folder)
  for (const p of folder) assert.equal(FILES[p], fs.readFileSync(path.join(SAMPLE, p), "utf8"), p)

  // The Editor opens what importing the folder takes, the settings file too.
  assert.deepEqual(
    WORKSPACE.map((f) => f.path),
    folder.filter((p) => taken(path.basename(p))),
  )
  assert.ok(WORKSPACE.some((f) => f.path === "turtle-lsp.json"))
  assert.ok(WORKSPACE.every((f) => f.text === FILES[f.path]))

  // The Toolbox has no folders: a set's names are distinct. "All formats"
  // has every RDF and SPARQL extension of the file-kinds table.
  for (const [key, set] of Object.entries(SETS)) {
    const names = set.files.map((f) => f.name)
    assert.equal(new Set(names).size, names.length, `${key}: ${names}`)
    assert.ok(set.files.every((f) => Object.values(FILES).includes(f.text)), key)
  }
  for (const ext of kinds().extensions.filter((e) => e !== "json")) {
    assert.ok(
      SETS.all.files.some((f) => f.name.endsWith(`.${ext}`)),
      `no .${ext} file in the "All formats" set`,
    )
  }

  // Once built, the pages' copy is this one.
  const built = path.join(root, "web", "app", "sample-files.js")
  if (fs.existsSync(built)) assert.equal(fs.readFileSync(built, "utf8"), module, "web/app/sample-files.js is out of date: run node web/build.mjs")
})
