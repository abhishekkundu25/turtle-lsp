// Runs inside VS Code's extension host, in a window of several folders
// (test/fixtures/roots.code-workspace, beside a copy of test/fixtures): a
// local folder added to the window reaches the server's workspace queries.
// A window of one folder is not tested: VS Code turns it into a workspace of
// several folders and no folder change reaches the running extension.
const assert = require("node:assert/strict")
const fs = require("node:fs")
const path = require("node:path")
const vscode = require("vscode")

const fixtures = process.env.TURTLE_FIXTURES
const ASK = "ASK { <urn:b> <urn:p> <urn:c> }"
const sleep = (ms) => new Promise((r) => setTimeout(r, ms))

async function until(what, ok, ms = 15000) {
  for (const end = Date.now() + ms; !(await ok()); await sleep(100)) if (Date.now() > end) assert.fail(`timed out waiting for ${what}`)
}

/** The workspace query's answer, or undefined while the server restarts. */
async function ask(api) {
  try {
    return (await api.client()?.sendRequest("turtle/query", { query: ASK }))?.boolean
  } catch {
    return undefined
  }
}

const checks = []
const check = (name, fn) => checks.push({ name, fn })

check("a local folder added to a window of several folders is in workspace queries", async () => {
  const doc = await vscode.workspace.openTextDocument(vscode.Uri.file(path.join(fixtures, "workspace", "people.ttl")))
  await vscode.window.showTextDocument(doc)
  const api = await vscode.extensions.getExtension("abhishekkundu25.turtle-language-server").activate()
  await until("the server", async () => (await api.idle(), api.client()?.isRunning() === true))
  assert.equal(await ask(api), false, "b.ttl is in no folder yet")
  const extra = path.join(fixtures, "roots-extra")
  fs.mkdirSync(extra, { recursive: true })
  fs.writeFileSync(path.join(extra, "b.ttl"), "<urn:b> <urn:p> <urn:c> .\n")
  const changed = new Promise((resolve) => {
    const once = vscode.workspace.onDidChangeWorkspaceFolders(() => (once.dispose(), resolve()))
  })
  const folders = vscode.workspace.workspaceFolders ?? []
  assert.ok(vscode.workspace.updateWorkspaceFolders(folders.length, 0, { uri: vscode.Uri.file(extra) }), "updateWorkspaceFolders refused")
  await changed
  let answer
  await until("ASK true over the added folder", async () => (answer = await ask(api)) === true, 10000).catch((err) => {
    throw new Error(`${err.message} (last answer: ${answer})`)
  })
})

exports.run = async function run() {
  let failed = 0
  for (const { name, fn } of checks) {
    try {
      await fn()
      console.log(`ok - ${name}`)
    } catch (err) {
      failed++
      console.log(`not ok - ${name}: ${String(err?.message ?? err).split("\n").join(" | ")}`)
    }
  }
  console.log(`${checks.length - failed}/${checks.length} VS Code checks passed in a window of several folders`)
  if (failed) throw new Error(`${failed} VS Code check(s) failed`)
}
