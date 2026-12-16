// install.sh (macOS, Linux) and install.ps1 (Windows) install the server from
// a release: here a local copy of the built server, served as this machine's
// release archive with its SHA256SUMS. A download whose checksum is wrong, or
// that is missing, installs nothing; an update replaces the installed binary;
// the last line on stdout is the installed binary's path. No test reaches the
// internet.
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import { spawn, spawnSync } from "node:child_process"
import crypto from "node:crypto"
import fs from "node:fs"
import http from "node:http"
import os from "node:os"
import path from "node:path"
import { fileURLToPath } from "node:url"
import { serverPath } from "./lsp-client.mjs"
import { ASSET, EXE, pack } from "./nvim-release.mjs"

const repo = path.join(path.dirname(fileURLToPath(import.meta.url)), "..")
const windows = process.platform === "win32"
const skip = !ASSET ? "no release asset for this platform" : false

let home, release, server, base, sum
// SHA256SUMS bodies by release name, for the tests that write their own.
const sumsForms = new Map()
before(async () => {
  if (skip) return
  home = fs.mkdtempSync(path.join(os.tmpdir(), "turtle-install-"))
  release = path.join(home, "release")
  fs.mkdirSync(path.join(release, "stage"), { recursive: true })
  fs.copyFileSync(serverPath, path.join(release, "stage", EXE))
  pack(path.join(release, "stage"), path.join(release, ASSET))
  sum = crypto.createHash("sha256").update(fs.readFileSync(path.join(release, ASSET))).digest("hex")
  // Other names around this machine's, as a real SHA256SUMS lists them.
  fs.writeFileSync(
    path.join(release, "SHA256SUMS"),
    `${"1".repeat(64)}  turtle-lsp-x-${ASSET}\n${sum}  ${ASSET}\n${"2".repeat(64)}  ${ASSET}.vsix\n`,
  )
  fs.writeFileSync(path.join(release, "BAD"), `${"0".repeat(64)}  ${ASSET}\n`)
  fs.writeFileSync(path.join(release, "OTHER"), `${sum}  turtle-lsp-other.tar.gz\n`)
  server = http.createServer((req, res) => {
    // /good/<file> serves the release; /bad/ the same with a wrong checksum;
    // /other/ a SHA256SUMS without this machine's archive; /gone/ nothing.
    // Only these files: a path is never made from the request.
    const [, kind, name] = req.url.split("/")
    if (sumsForms.has(kind) && name === "SHA256SUMS") return res.writeHead(200).end(sumsForms.get(kind))
    const sums = { bad: "BAD", other: "OTHER" }[kind] ?? "SHA256SUMS"
    const files = { SHA256SUMS: path.join(release, sums), [ASSET]: path.join(release, ASSET) }
    const file = kind === "gone" ? undefined : files[name]
    if (!file) return res.writeHead(404).end()
    res.writeHead(200)
    fs.createReadStream(file).pipe(res)
  })
  await new Promise((r) => server.listen(0, "127.0.0.1", r))
  base = `http://127.0.0.1:${server.address().port}`
})
after(async () => {
  if (skip) return
  await new Promise((r) => server.close(r))
  fs.rmSync(home, { recursive: true, force: true })
})

// Runs this platform's install script with the release at `kind` into `dir`.
// Not spawnSync: the release is served from this process.
function install(kind, dir) {
  const env = {
    ...process.env,
    HOME: home,
    TURTLE_LSP_RELEASE_URL: `${base}/${kind}`,
    TURTLE_LSP_INSTALL_DIR: dir,
  }
  delete env.TURTLE_LSP_VERSION
  delete env.TURTLE_LSP_VERIFY
  const [cmd, args] = windows
    ? ["powershell.exe", ["-NoProfile", "-ExecutionPolicy", "Bypass", "-File", path.join(repo, "install.ps1")]]
    : ["sh", [path.join(repo, "install.sh")]]
  return new Promise((resolve) => {
    const p = spawn(cmd, args, { env, stdio: ["ignore", "pipe", "pipe"] })
    let out = ""
    let err = ""
    p.stdout.on("data", (d) => (out += d))
    p.stderr.on("data", (d) => (err += d))
    p.on("close", (code) => resolve({ code, out, err, last: out.trim().split(/\r?\n/).at(-1) }))
  })
}

const version = () => spawnSync(serverPath, ["--version"], { encoding: "utf8" }).stdout.trim()

test("installs the release's binary, checked against SHA256SUMS, and prints its path last", { skip }, async () => {
  const dir = path.join(home, "good")
  const r = await install("good", dir)
  assert.equal(r.code, 0, r.out + r.err)
  const exe = path.join(dir, EXE)
  assert.equal(path.resolve(r.last), path.resolve(exe), r.out)
  assert.equal(spawnSync(exe, ["--version"], { encoding: "utf8" }).stdout.trim(), version())
  assert.match(r.err, /installed turtle-lsp \d/)
  // Only the binary: no temporary file is left beside it.
  assert.deepEqual(fs.readdirSync(dir), [EXE])
})

// install.sh's own tests: install.ps1 (Windows) reads paths and SHA256SUMS
// with PowerShell, which neither cuts a path nor keeps a CR.
const shSkip = skip || (windows && "install.sh runs on macOS and Linux")
// Which shell `sh` is: dash (Ubuntu's) and macOS's sh read \c in echo's
// argument as "stop here"; bash does not.
const shell = () => (windows ? "" : fs.realpathSync(spawnSync("sh", ["-c", "command -v sh"], { encoding: "utf8" }).stdout.trim()))

test("the path printed last is the path installed to, whatever characters it has", { skip: shSkip }, async (t) => {
  t.diagnostic(`sh is ${shell()}`)
  const dir = path.join(home, "test\\copy")
  const r = await install("good", dir)
  assert.equal(r.code, 0, r.out + r.err)
  assert.equal(r.last, path.join(dir, EXE), r.out)
  assert.ok(fs.readFileSync(path.join(dir, EXE)).equals(fs.readFileSync(serverPath)))
})

test("a SHA256SUMS with CRLF line ends is read", { skip: shSkip }, async () => {
  sumsForms.set("crlf", `${"1".repeat(64)}  other.tar.gz\r\n${sum}  ${ASSET}\r\n`)
  const dir = path.join(home, "crlf")
  const r = await install("crlf", dir)
  assert.equal(r.code, 0, r.out + r.err)
  assert.ok(fs.readFileSync(path.join(dir, EXE)).equals(fs.readFileSync(serverPath)))
})

test("the installer's answer does not depend on how the checksum list or the path is written", { skip: shSkip }, async () => {
  const forms = {
    lf: (h) => `${"1".repeat(64)}  other.tar.gz\n${h}  ${ASSET}\n`,
    crlf: (h) => `${h}  ${ASSET}\r\n${"1".repeat(64)}  other.tar.gz\r\n`,
    "binary marker": (h) => `${h} *${ASSET}\n`,
    "extra entries": (h) => `${"1".repeat(64)}  ${ASSET}.sig\n${"2".repeat(64)}  x-${ASSET}\n${h}  ${ASSET}\n${"3".repeat(64)}  ${ASSET}.vsix\n`,
    "last, no final newline": (h) => `${"1".repeat(64)}  other.tar.gz\n${h}  ${ASSET}`,
  }
  const folders = ["with space", "back\\slash", "per%scent", "-n"]
  let n = 0
  for (const [form, body] of Object.entries(forms)) {
    for (const folder of folders) {
      const row = `${form}, ${folder}`
      sumsForms.set(`form${++n}`, body(sum))
      sumsForms.set(`wrong${n}`, body("0".repeat(64)))
      const dir = path.join(home, `form${n}`, folder)
      const r = await install(`form${n}`, dir)
      assert.equal(r.code, 0, `${row}: ${r.out}${r.err}`)
      assert.equal(r.last, path.join(dir, EXE), row)
      assert.ok(fs.readFileSync(path.join(dir, EXE)).equals(fs.readFileSync(serverPath)), row)
      const wrongDir = path.join(home, `wrong${n}`, folder)
      const w = await install(`wrong${n}`, wrongDir)
      assert.notEqual(w.code, 0, `${row}, wrong hash: ${w.out}${w.err}`)
      assert.match(w.err, /does not match SHA256SUMS/, row)
      assert.ok(!fs.existsSync(path.join(wrongDir, EXE)), `${row}: installed a wrong hash`)
    }
  }
})

test("running it again replaces an older binary with the release's", { skip }, async () => {
  const dir = path.join(home, "update")
  fs.mkdirSync(dir, { recursive: true })
  fs.writeFileSync(path.join(dir, EXE), "an older turtle-lsp\n")
  const r = await install("good", dir)
  assert.equal(r.code, 0, r.out + r.err)
  assert.ok(fs.readFileSync(path.join(dir, EXE)).equals(fs.readFileSync(serverPath)), "the binary was not replaced")
  assert.deepEqual(fs.readdirSync(dir), [EXE])
})

test("a folder where the binary goes is an error, not a success", { skip }, async () => {
  const dir = path.join(home, "folder")
  fs.mkdirSync(path.join(dir, EXE), { recursive: true })
  const r = await install("good", dir)
  assert.notEqual(r.code, 0, r.out + r.err)
  assert.match(r.err, /is a folder/)
  assert.ok(fs.statSync(path.join(dir, EXE)).isDirectory())
  assert.deepEqual(fs.readdirSync(path.join(dir, EXE)), [], "something was moved into the folder")
})

test("a link with an old temporary name is not written through", { skip: skip || (windows && "symbolic links need rights on Windows") }, async () => {
  const dir = path.join(home, "link")
  fs.mkdirSync(dir, { recursive: true })
  const victim = path.join(home, "victim.txt")
  fs.writeFileSync(victim, "keep me\n")
  fs.symlinkSync(victim, path.join(dir, ".turtle-lsp.new"))
  const r = await install("good", dir)
  assert.equal(r.code, 0, r.out + r.err)
  assert.equal(fs.readFileSync(victim, "utf8"), "keep me\n")
  assert.ok(fs.readFileSync(path.join(dir, EXE)).equals(fs.readFileSync(serverPath)))
  assert.ok(!fs.lstatSync(path.join(dir, EXE)).isSymbolicLink())
})

test("a wrong checksum, a missing download or a SHA256SUMS without the archive installs nothing", { skip }, async () => {
  for (const [kind, why] of [
    ["bad", /does not match SHA256SUMS/],
    ["gone", /could not download/],
    ["other", /has no line for/],
  ]) {
    const dir = path.join(home, kind)
    const r = await install(kind, dir)
    assert.notEqual(r.code, 0, `${kind}: ${r.out}${r.err}`)
    assert.match(r.err, why, kind)
    assert.ok(!fs.existsSync(path.join(dir, EXE)), `${kind}: installed anyway`)
  }
})

test("a folder not on PATH is named, with the way to run the binary", { skip }, async () => {
  const dir = path.join(home, "off-path")
  const r = await install("good", dir)
  assert.equal(r.code, 0, r.err)
  assert.match(r.err, /is not on PATH/)
})
