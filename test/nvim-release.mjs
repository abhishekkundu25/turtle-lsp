// What the Neovim test files share: whether nvim is installed, and the
// release archive build.lua downloads on this machine, made from the built
// server as the release workflow makes it.
import { spawnSync, execFileSync } from "node:child_process"
import fs from "node:fs"
import path from "node:path"
import { fileURLToPath } from "node:url"

export const hasNvim = spawnSync("nvim", ["--version"]).status === 0
// In CI a missing nvim is a broken install step, not a reason to skip.
if (!hasNvim && process.env.CI === "true") {
  throw new Error(
    'nvim not found on PATH with CI=true: the workflow step "Install Neovim (for the editor checks)" did not install it. The Neovim tests fail in CI instead of skipping.',
  )
}

const windows = process.platform === "win32"
// The server's file name in the archive and in the plugin's bin/.
export const EXE = windows ? "turtle-lsp.exe" : "turtle-lsp"

// The archives a release publishes (test/release-targets.test.mjs holds the
// installers and release.yml to them).
export const releaseTargets = JSON.parse(
  fs.readFileSync(path.join(path.dirname(fileURLToPath(import.meta.url)), "fixtures", "release-targets.json"), "utf8"),
)

// The release asset build.lua asks for on this machine.
export const ASSET = releaseTargets.archives.find((t) => t.os === process.platform && t.arch === process.arch)?.archive

// Windows' own tar (bsdtar), which build.lua extracts the zip with. It writes
// a zip for a .zip name (-a); the GNU tar of Git for Windows, which can come
// first on PATH, cannot.
export const windowsTar = path.join(process.env.SystemRoot ?? "C:\\Windows", "System32", "tar.exe")

/** Packs `stage`/EXE into `archive`: a .tar.gz, or on Windows a .zip. */
export function pack(stage, archive) {
  if (windows) execFileSync(windowsTar, ["-a", "-cf", archive, "-C", stage, EXE])
  else execFileSync("tar", ["-czf", archive, "-C", stage, EXE])
}
