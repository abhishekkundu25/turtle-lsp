// Every diagnostic code has an entry in data/codes/examples.json (the format:
// data/codes/README.md), and the entry is true: `turtle-lsp check`, run on a
// copy of its input in a temp folder, reports the code and nothing else (but
// the codes its entry lists in `also`), and on its fixed input reports
// nothing. A code page shows this example, so the pages cannot drift from the
// checker.
import { test, after } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import path from "node:path"
import { spawnSync } from "node:child_process"
import { fileURLToPath } from "node:url"
import { serverPath, serverEnv, tempDir } from "./lsp-client.mjs"

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..")
const examples = JSON.parse(fs.readFileSync(path.join(root, "data", "codes", "examples.json"), "utf8"))

// The codes no local input can trigger, each with the reason in its entry.
const NO_EXAMPLE = ["internal-error"]

const work = tempDir("turtle-code-examples-")
after(() => fs.rmSync(work, { recursive: true, force: true }))

function run(args, cwd) {
  const r = spawnSync(serverPath, args, { cwd, encoding: "utf8", timeout: 60_000, env: { ...serverEnv(), NO_COLOR: "1" } })
  if (r.error) throw r.error
  return r
}

const codes = (() => {
  const r = run(["codes", "--format", "json"], work)
  assert.equal(r.status, 0, r.stderr)
  return JSON.parse(r.stdout).codes.map((c) => c.code)
})()

// Writes `files` (path: lines, or {latin1: lines}, or {bytes: n}) under a new folder.
function materialize(files, name) {
  const dir = path.join(work, name)
  for (const [rel, body] of Object.entries(files)) {
    const file = path.join(dir, rel)
    fs.mkdirSync(path.dirname(file), { recursive: true })
    if (Array.isArray(body)) fs.writeFileSync(file, body.map((l) => `${l}\n`).join(""))
    else if (Array.isArray(body.latin1)) fs.writeFileSync(file, Buffer.from(body.latin1.map((l) => `${l}\n`).join(""), "latin1"))
    else if (Number.isInteger(body.bytes)) {
      fs.writeFileSync(file, "")
      fs.truncateSync(file, body.bytes)
    } else throw new Error(`${name}/${rel}: a file is a list of lines, {latin1: lines} or {bytes: n}`)
  }
  return dir
}

// `check` on the files: the codes of what it reports, and how many files it checked.
function check(files, paths, name) {
  const dir = materialize(files, name)
  const r = run(["check", "--root", dir, "--format", "json", ...paths], dir)
  let report
  try {
    report = JSON.parse(r.stdout)
  } catch {
    assert.fail(`${name}: check printed no report (exit ${r.status}): ${r.stderr}`)
  }
  assert.ok(report.files && report.summary, `${name}: ${r.stdout} ${r.stderr}`)
  const found = report.files.flatMap((f) => f.diagnostics.map((d) => `${f.path}: ${d.code}: ${d.message}`))
  return { codes: new Set(report.files.flatMap((f) => f.diagnostics.map((d) => d.code))), found, checked: report.summary.filesChecked }
}

test("every code has an entry, and every entry is a code", () => {
  assert.equal(examples.version, 1)
  assert.deepEqual(Object.keys(examples.codes).sort(), [...codes].sort())
  for (const [code, e] of Object.entries(examples.codes)) {
    assert.ok(typeof e.explanation === "string" && e.explanation.length > 0, `${code}: explanation`)
    assert.ok(typeof e.off === "string" && e.off.length > 0, `${code}: off`)
  }
  const without = Object.entries(examples.codes).filter(([, e]) => e.noExample).map(([c]) => c)
  assert.deepEqual(without.sort(), [...NO_EXAMPLE].sort(), "a code without an example needs a reason here and in its entry")
})

for (const code of codes) {
  const e = examples.codes[code]
  if (!e || NO_EXAMPLE.includes(code)) continue
  test(`${code}: its input reports it, and its fixed input reports nothing`, { timeout: 60_000 }, () => {
    assert.ok(e.input && e.fixed, `${code}: an entry has an input and a fixed input`)
    const paths = e.paths ?? []
    const bad = check(e.input, paths, `${code}/input`)
    assert.ok(bad.codes.has(code), `${code} not reported on its input:\n${bad.found.join("\n")}`)
    const want = [code, ...(e.also ?? [])].sort()
    assert.deepEqual([...bad.codes].sort(), want, `its input reports other codes than ${want}:\n${bad.found.join("\n")}`)
    const good = check(e.fixed, paths, `${code}/fixed`)
    assert.ok(good.checked > 0, `${code}: no file of its fixed input was checked`)
    assert.deepEqual(good.found, [], `its fixed input is not clean`)
  })
}
