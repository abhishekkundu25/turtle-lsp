// One list of release targets (test/fixtures/release-targets.json), and every
// place that chooses an archive by operating system and architecture held to
// it: the release workflow, build.lua, install.sh and install.ps1. (The
// JetBrains ServerLocator reads the same file in ServerLocatorTest; the
// Neovim tests' ASSET is read from it.) A target added to the fixture alone
// fails each selector that lacks it.
import { test } from "node:test"
import assert from "node:assert/strict"
import { spawnSync } from "node:child_process"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { fileURLToPath } from "node:url"
import { hasNvim, releaseTargets } from "./nvim-release.mjs"

const repo = path.join(path.dirname(fileURLToPath(import.meta.url)), "..")
const { archives, vsixOnly, architectures } = releaseTargets
// Names that mean no architecture or system a release builds for.
const UNKNOWN_ARCH = ["riscv64", "i686", "X86"]

/** Every (target, architecture name) pair, and the archive it must give. */
function cases(selector) {
  const out = []
  for (const t of archives) {
    for (const machine of architectures[t.arch]) out.push({ ...t, machine, want: t.archive })
    for (const machine of UNKNOWN_ARCH) out.push({ ...t, machine, want: null })
  }
  return out.filter((c) => selector.serves(c.os) && (selector.names ?? (() => true))(c.machine))
}

function compare(selector, got) {
  const all = cases(selector)
  assert.ok(all.length > 0)
  const wrong = all
    .map((c, i) => ({ c, got: got[i] ?? null }))
    .filter(({ c, got }) => got !== c.want)
    .map(({ c, got }) => `${c.os} on ${c.machine}: ${got ?? "refused"}, expected ${c.want ?? "a refusal"}`)
  assert.deepEqual(wrong, [], `${selector.name} disagrees with release-targets.json`)
}

const scratch = () => fs.mkdtempSync(path.join(os.tmpdir(), "turtle-release-targets-"))

test("the fixture's archive targets are the release workflow's archive rows", () => {
  const yml = fs.readFileSync(path.join(repo, ".github", "workflows", "release.yml"), "utf8")
  const build = yml.slice(yml.indexOf("\n  build:"), yml.indexOf("\n  web:"))
  const rows = [...build.matchAll(/- \{ os: ([\w.-]+), vsce: ([\w-]+), cargo: [\w-]+ \}/g)].map(([, runner, vsce]) => ({ runner, vsce }))
  assert.ok(rows.length >= 6, "no matrix rows found in release.yml's build job")
  // The archive step and its upload skip the targets their `if` names.
  const step = build.slice(build.indexOf("name: Server archive"))
  const skipped = [...new Set([...step.matchAll(/if: matrix\.vsce != '([\w-]+)'/g)].map((m) => m[1]))]
  assert.deepEqual(skipped.sort(), [...vsixOnly].sort(), "vsixOnly is not what the archive step skips")
  const expected = rows
    .filter((r) => !skipped.includes(r.vsce))
    .map((r) => {
      const win = r.runner.startsWith("windows")
      return { target: r.vsce, archive: `turtle-lsp-${r.vsce}${win ? ".zip" : ".tar.gz"}`, binary: win ? "turtle-lsp.exe" : "turtle-lsp" }
    })
  const listed = archives.map(({ target, archive, binary }) => ({ target, archive, binary }))
  const byTarget = (a, b) => a.target.localeCompare(b.target)
  assert.deepEqual(listed.sort(byTarget), expected.sort(byTarget))
  for (const t of archives) assert.equal(t.target, `${t.os}-${t.arch}`)
})

// build.lua: one Neovim runs it once per case, with the machine reported as
// the case says, no cargo, and every command answered as a 404 download: the
// archive it asks for is the last part of the URL curl is given.
const buildLua = {
  name: "build.lua",
  serves: () => true,
  sysname: { darwin: "Darwin", linux: "Linux", win32: "Windows_NT" },
}
test("build.lua asks for the fixture's archive, for every target and every name of its architecture", { skip: !hasNvim && "nvim not found on PATH" }, () => {
  const dir = scratch()
  try {
    // A copy, as a plugin manager checks it out: its bin/ is the copy's.
    for (const f of ["build.lua", "Cargo.toml"]) fs.copyFileSync(path.join(repo, f), path.join(dir, f))
    const all = cases(buildLua).map((c) => ({ sysname: buildLua.sysname[c.os], machine: c.machine, windows: c.os === "win32" }))
    all.push({ sysname: "FreeBSD", machine: "amd64", windows: false })
    fs.writeFileSync(
      path.join(dir, "driver.lua"),
      `local has, executable = vim.fn.has, vim.fn.executable
local asked = {}
for i, c in ipairs(vim.json.decode(os.getenv("CASES"))) do
  vim.uv.os_uname = function() return { sysname = c.sysname, machine = c.machine } end
  vim.fn.has = function(f) if f == "win32" then return c.windows and 1 or 0 end return has(f) end
  vim.fn.executable = function(x) if x == "cargo" then return 0 end return executable(x) end
  vim.system = function(cmd)
    if cmd[1] == "curl" and not asked[i] then asked[i] = cmd[#cmd]:match("[^/]+$") end
    return { wait = function() return { code = 0, signal = 0, stdout = "404", stderr = "" } end }
  end
  pcall(dofile, os.getenv("BUILD_LUA"))
  asked[i] = asked[i] or vim.NIL
end
io.stdout:write("RESULT " .. vim.json.encode(asked) .. "\\n")`,
    )
    const r = spawnSync("nvim", ["--headless", "--clean", "-l", path.join(dir, "driver.lua")], {
      env: { ...process.env, CASES: JSON.stringify(all), BUILD_LUA: path.join(dir, "build.lua"), TURTLE_LSP_RELEASE_URL: "http://release.invalid", XDG_CONFIG_HOME: dir, XDG_DATA_HOME: dir, XDG_STATE_HOME: dir },
      encoding: "utf8",
      timeout: 60_000,
    })
    const line = `${r.stdout}`.split("\n").find((l) => l.startsWith("RESULT "))
    assert.ok(line, `${r.stdout}${r.stderr}`)
    const got = JSON.parse(line.slice(7)).map((x) => (x === null ? null : x))
    assert.equal(got.pop(), null, "FreeBSD is refused")
    compare(buildLua, got)
  } finally {
    fs.rmSync(dir, { recursive: true, force: true })
  }
})

// install.sh: run under sh with a uname that reports the case, from a release
// folder with nothing in it; the archive it asks for is in the download error.
// `uname -m` spells the architecture in lower case.
const installSh = {
  name: "install.sh",
  serves: (o) => o === "darwin" || o === "linux",
  names: (machine) => machine === machine.toLowerCase(),
  uname: { darwin: "Darwin", linux: "Linux" },
}
test("install.sh asks for the fixture's archive, for every target and every name of its architecture", { skip: process.platform === "win32" && "install.sh is for macOS and Linux" }, () => {
  const dir = scratch()
  try {
    const bin = path.join(dir, "bin")
    fs.mkdirSync(bin)
    fs.mkdirSync(path.join(dir, "release"))
    fs.writeFileSync(path.join(bin, "uname"), `#!/bin/sh\ncase "$1" in -s) printf '%s\\n' "$FAKE_OS" ;; -m) printf '%s\\n' "$FAKE_ARCH" ;; esac\n`, { mode: 0o755 })
    const run = (osName, machine) => {
      const r = spawnSync("sh", [path.join(repo, "install.sh")], {
        env: {
          ...process.env,
          PATH: `${bin}${path.delimiter}${process.env.PATH}`,
          FAKE_OS: osName,
          FAKE_ARCH: machine,
          HOME: dir,
          TURTLE_LSP_RELEASE_URL: `file://${path.join(dir, "release")}`,
          TURTLE_LSP_INSTALL_DIR: path.join(dir, "installed"),
        },
        encoding: "utf8",
        timeout: 30_000,
      })
      assert.notEqual(r.status, 0, r.stderr)
      const m = /could not download \S+\/([^/\s]+)$/m.exec(r.stderr)
      assert.ok(m || /no release build/.test(r.stderr), r.stderr)
      return m ? m[1] : null
    }
    compare(installSh, cases(installSh).map((c) => run(installSh.uname[c.os], c.machine)))
    assert.equal(run("MINGW64_NT-10.0-26100", "x86_64"), null, "Windows is refused")
    assert.equal(run("FreeBSD", "amd64"), null, "FreeBSD is refused")
  } finally {
    fs.rmSync(dir, { recursive: true, force: true })
  }
})

// The JetBrains build (editors/jetbrains/build.gradle.kts) names the host's
// folder (hostPlatform) and the server's file name (hostExe) for the test
// sandbox. Read from the file: the os.name prefixes, the os.arch names it
// takes for arm64 (any other is x64, so it refuses none; the JVM spells them
// in lower case), and the Windows file name.
const gradle = {
  name: "build.gradle.kts",
  serves: () => true,
  names: (machine) => machine === machine.toLowerCase() && Object.values(architectures).flat().includes(machine),
  osName: { darwin: "Mac OS X", linux: "Linux", win32: "Windows 11" },
}
test("the JetBrains build names the host's folder and server as the fixture does", () => {
  const text = fs.readFileSync(path.join(repo, "editors", "jetbrains", "build.gradle.kts"), "utf8")
  const block = text.slice(text.indexOf("val hostPlatform"), text.indexOf("val testServer"))
  const prefixes = [...block.matchAll(/os\.startsWith\("(\w+)"\) -> "(\w+)"/g)].map(([, p, o]) => [p, o])
  const fallback = /else -> "(\w+)"/.exec(block)?.[1]
  const arm = [...(/if \(([^)]*)\) "arm64" else "x64"/.exec(block)?.[1] ?? "").matchAll(/arch == "(\w+)"/g)].map((m) => m[1])
  const exe = /val hostExe = if \(hostPlatform\.startsWith\("(\w+)"\)\) "([\w.-]+)" else "([\w.-]+)"/.exec(block)
  assert.ok(prefixes.length && fallback && arm.length && exe, "hostPlatform or hostExe changed shape: update this test")
  const got = cases(gradle).map((c) => {
    const os = gradle.osName[c.os].toLowerCase()
    const platform = `${prefixes.find(([p]) => os.startsWith(p))?.[1] ?? fallback}-${arm.includes(c.machine) ? "arm64" : "x64"}`
    const name = platform.startsWith(exe[1]) ? exe[2] : exe[3]
    return platform === c.target && name === c.binary ? c.archive : `${platform} ${name}`
  })
  compare(gradle, got)
})

// install.ps1 reads PROCESSOR_ARCHITECTURE, which Windows spells in upper case
// (AMD64, ARM64), and PowerShell's switch compares without case. Its mapping
// is read from the file: the first archive it asks for on each architecture.
const installPs1 = {
  name: "install.ps1",
  serves: (o) => o === "win32",
  names: (machine) => machine === machine.toUpperCase(),
}
test("install.ps1 asks for the fixture's archive, for every Windows target", () => {
  const text = fs.readFileSync(path.join(repo, "install.ps1"), "utf8")
  const block = text.slice(text.indexOf("switch ($arch) {"), text.indexOf("default {", text.indexOf("switch ($arch) {")))
  const map = Object.fromEntries([...block.matchAll(/'([\w-]+)' \{ \$names = @\('([^']+)'/g)].map(([, k, v]) => [k.toUpperCase(), v]))
  assert.ok(Object.keys(map).length > 0, "no architectures found in install.ps1")
  compare(installPs1, cases(installPs1).map((c) => map[c.machine.toUpperCase()] ?? null))
})
