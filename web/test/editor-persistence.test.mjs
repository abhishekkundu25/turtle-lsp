// An edit must reach its disk file, survive a reload, or stay visible with
// a warning and a chance to cancel leaving. Each row has a fresh workspace.
import { after, before, describe, test } from "node:test"
import assert from "node:assert/strict"
import { chromium } from "playwright-core"
import { listen } from "./static-server.mjs"

let browser, server
before(async () => {
  server = await listen()
  browser = await chromium.launch({ channel: "chrome", headless: true })
})
after(async () => {
  await browser?.close()
  await server?.close()
})

const ready = (page) => page.locator("body[data-ready=true]").waitFor()
const saved = (page, state) => page.locator(`body[data-saved="${state}"]`).waitFor()
const item = (page, path) => page.locator(`[role=treeitem][data-path="${path}"]`)
const marker = "# my edit"
const text = (page, path) => page.evaluate((p) => monaco.editor.getModel(monaco.Uri.parse("file:///work/" + p))?.getValue(), path)

async function open(context) {
  const page = await context.newPage()
  await page.goto(server.origin + "/index.html")
  await ready(page)
  return page
}

async function link(page, name) {
  await page.evaluate(async (name) => {
    const dir = await (await navigator.storage.getDirectory()).getDirectoryHandle(name, { create: true })
    const file = await dir.getFileHandle("a.ttl", { create: true })
    const writer = await file.createWritable()
    await writer.write("# original")
    await writer.close()
    window.showDirectoryPicker = async () => dir
  }, name)
  await page.locator("#open-in-place").click()
  await item(page, name + "/a.ttl").waitFor()
}

async function changeDisk(page, fault) {
  await page.evaluate(async (fault) => {
    const dir = await navigator.storage.getDirectory()
    const folder = await dir.getDirectoryHandle("inner")
    if (fault === "deleted") return folder.removeEntry("a.ttl")
    const writer = await (await folder.getFileHandle("a.ttl")).createWritable()
    await writer.write("# another program")
    await writer.close()
  }, fault)
}

async function check(context, { linked, action, fault, outcome }) {
  const page = await open(context)
  const refused = fault === "refused"
  const external = fault === "deleted" || fault === "changed"
  let path = linked ? "inner/a.ttl" : "start-here.ttl"
  if (action === "move") await link(page, "outer")
  if (linked) await link(page, "inner")
  await item(page, path).click()
  await saved(page, "true")
  if (refused) await page.evaluate(() => {
    const transaction = IDBDatabase.prototype.transaction
    IDBDatabase.prototype.transaction = function (stores, mode) {
      if (mode === "readwrite") throw new DOMException("over quota", "QuotaExceededError")
      return transaction.call(this, stores, mode)
    }
  })
  await page.evaluate(() => monaco.editor.getEditors()[0].focus())
  await page.keyboard.type(marker)
  await saved(page, refused ? "error" : "true")
  assert.ok((await text(page, path)).includes(marker))
  if (external) await changeDisk(page, fault)

  const dialog = page.getByRole("dialog")
  const toast = page.locator("#toast")
  if (action === "reopen") {
    await page.locator("#open-in-place").click()
    await toast.filter({ hasText: "0 files imported" }).waitFor()
  } else if (action === "close") {
    await page.locator(`[data-close="${path}"]`).click()
    if (linked) await dialog.getByRole("button", { name: "Cancel" }).click()
    else await page.locator(`.tab[data-path="${path}"]`).waitFor({ state: "detached" })
  } else if (action === "hand over") {
    const second = await open(context)
    await second.getByRole("button", { name: "Edit here" }).click()
    if (refused) await dialog.filter({ hasText: "could not be kept" }).waitFor()
    else {
      await second.locator("#toast", { hasText: "You can edit here now" }).waitFor()
      assert.ok((await text(second, path)).includes(marker))
      await second.close()
      await page.locator("#toast", { hasText: "You can edit here now" }).waitFor()
    }
  } else if (action !== "reload") {
    if (action === "move") {
      await item(page, "inner").dragTo(item(page, "outer"))
      path = "outer/" + path
      await item(page, path).click()
    }
    if (action === "Save All") await page.evaluate(() => monaco.editor.getEditors()[0].trigger("test", "file.saveAll", {}))
    else await page.keyboard.press("ControlOrMeta+s")
    if (external) await dialog.getByRole("button", { name: "Cancel" }).click()
    else {
      await toast.filter({ hasText: /Saved |[Kk]ept|No unsaved changes/ }).or(dialog).waitFor()
      assert.deepEqual(await dialog.allInnerTexts(), [])
      if (!linked && refused) assert.match(await toast.innerText(), /Not kept/)
    }
  }

  if (outcome === "disk") {
    const disk = await page.evaluate(async () => {
      const dir = await (await navigator.storage.getDirectory()).getDirectoryHandle("inner")
      return (await (await dir.getFileHandle("a.ttl")).getFile()).text()
    })
    assert.ok(disk.includes(marker), disk)
  } else if (outcome === "reload") {
    await saved(page, "true")
    page.once("dialog", (d) => d.accept())
    await page.reload()
    await ready(page)
    assert.ok((await text(page, path))?.includes(marker), "edit missing after reload")
  } else {
    await saved(page, "error")
    const leaving = Promise.race([page.waitForEvent("dialog"), page.waitForEvent("load").then(() => null)])
    await page.evaluate(() => setTimeout(() => location.reload(), 0))
    const prompt = await leaving
    assert.equal(prompt?.type(), "beforeunload")
    await prompt.dismiss()
    assert.ok((await text(page, path))?.includes(marker), "edit missing after cancelling reload")
  }
}

describe("keeping a typed edit", { concurrency: 4 }, () => {
  for (const linked of [true, false]) {
    const actions = ["Ctrl+S", "Save All", "reload", "close", "hand over"]
    const faults = ["none", "refused"]
    if (linked) {
      actions.push("reopen", "move")
      faults.push("changed", "deleted")
    }
    for (const action of actions) {
      for (const fault of faults) {
        const writes = linked && ["Ctrl+S", "Save All", "move"].includes(action) && ["none", "refused"].includes(fault)
        const outcome = writes ? "disk" : fault === "refused" ? "warning" : "reload"
        test(`${linked ? "linked" : "browser"} / ${action} / ${fault} → ${outcome}`, async () => {
          const context = await browser.newContext({ viewport: { width: 1440, height: 900 } })
          try {
            await context.addInitScript(() => localStorage.setItem("rdf-editor-intro-seen", "1"))
            await check(context, { linked, action, fault, outcome })
          } finally {
            await context.close()
          }
        })
      }
    }
  }
})
