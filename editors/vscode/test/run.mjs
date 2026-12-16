// Downloads VS Code (cached in .vscode-test/) and runs test/suite.cjs inside it
// with this extension loaded and a temporary copy of test/fixtures as the
// workspace: the suite writes files into its workspace, and the Node tests
// and the chaos test read the real fixtures, which must stay as they are.
// Then test/suite-roots.cjs, in a window of two folders of that copy.
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { fileURLToPath } from "node:url"
import { runTests } from "@vscode/test-electron"
import { processesOf, leftRunning } from "../../../test/procs.mjs"

const here = path.dirname(fileURLToPath(import.meta.url))
const extensionDevelopmentPath = path.resolve(here, "..")
const sourceFixtures = path.resolve(here, "../../../test/fixtures")

// VS Code puts its IPC socket under the user data dir; a deep checkout path
// makes it longer than macOS allows (listen EINVAL). Use a short temp dir.
const userData = fs.mkdtempSync(path.join(os.tmpdir(), "tvsc-"))

// The copy, under its long name (a Windows temp path can be an 8.3 short
// name, which VS Code and the server spell differently). Not the private,
// gitignored fragments of test/fixtures/real, which the suite does not use.
const fixtures = fs.realpathSync.native(fs.mkdtempSync(path.join(os.tmpdir(), "tvsc-fixtures-")))
fs.cpSync(sourceFixtures, fixtures, {
  recursive: true,
  filter: (src) => path.relative(sourceFixtures, src).split(path.sep)[0] !== "real",
})

// The extension runs a private copy of the freshly built server (set through
// the user's turtle.server.path), so the test never picks up a stale bundled
// binary and the leak check below sees only the servers VS Code started.
const exe = process.platform === "win32" ? "turtle-lsp.exe" : "turtle-lsp"
const built = path.resolve(here, "../../../target/release", exe)
const server = path.join(userData, exe)
fs.copyFileSync(built, server)
fs.chmodSync(server, 0o755)
fs.mkdirSync(path.join(userData, "User"), { recursive: true })
// The built-in AI registers code-action providers as it starts, and VS Code
// cancels a code-action request when its providers change (VS Code 1.91
// ignores the key). The client traces messages only while its "Turtle"
// output channel is at log level trace (`--log` below); the channel is
// printed when a check fails.
const settings = { "turtle.server.path": server, "turtle.trace.server": "messages", "chat.disableAIFeatures": true }
fs.writeFileSync(path.join(userData, "User", "settings.json"), JSON.stringify(settings))

// VS Code writes each output channel to a file under the user data dir's logs.
function printTurtleOutput() {
  const logs = path.join(userData, "logs")
  if (!fs.existsSync(logs)) return
  for (const entry of fs.readdirSync(logs, { recursive: true })) {
    if (!/(^|[\\/])Turtle\.log$/.test(entry)) continue
    console.error(`--- output channel: ${entry}`)
    console.error(fs.readFileSync(path.join(logs, entry), "utf8"))
  }
}

/** Runs `suite` in VS Code with `workspace` (a folder or a .code-workspace file) open. */
async function launch(suite, workspace) {
  await runTests({
    version: process.env.VSCODE_VERSION ?? "stable",
    // VSCODE_EXECUTABLE runs the suite in another build of VS Code, such as
    // VSCodium or Cursor (the binary under the app's Contents/MacOS).
    vscodeExecutablePath: process.env.VSCODE_EXECUTABLE,
    extensionDevelopmentPath,
    extensionTestsPath: path.join(here, suite),
    launchArgs: [workspace, "--disable-extensions", "--disable-workspace-trust", "--skip-welcome", "--skip-release-notes", `--user-data-dir=${userData}`, "--log=abhishekkundu25.turtle-language-server:trace"],
    extensionTestsEnv: { TURTLE_FIXTURES: fixtures, TURTLE_LSP_CACHE_DIR: path.join(userData, "cache") },
  })
}

try {
  await launch("suite.cjs", fixtures)
  // A window of several folders, which gains one (test/suite-roots.cjs).
  fs.copyFileSync(path.join(here, "fixtures", "roots.code-workspace"), path.join(fixtures, "roots.code-workspace"))
  await launch("suite-roots.cjs", path.join(fixtures, "roots.code-workspace"))
  // Quitting VS Code must not leave a server behind.
  const alive = await leftRunning(server, processesOf(server))
  if (alive.length > 0) throw new Error(`turtle-lsp still running after VS Code quit: ${alive.join(", ")}`)
  console.log("ok - no turtle-lsp left running after VS Code quit")
} catch (err) {
  console.error(err)
  printTurtleOutput()
  process.exitCode = 1
} finally {
  fs.rmSync(userData, { recursive: true, force: true })
  fs.rmSync(fixtures, { recursive: true, force: true })
}
