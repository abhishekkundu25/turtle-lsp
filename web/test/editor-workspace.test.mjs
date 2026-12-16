// How the editor keeps its workspace in the browser: one record per file
// with a revision, a connection that lets go when another tab upgrades the
// database, writes only for changes to files and layout, the `data-saved`
// signal, the move from the first storage layout, and two tabs on one
// workspace (the second reads, the first writes). Run `npm run web:build` first.
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import { chromium } from "playwright-core"
import { listen } from "./static-server.mjs"
import { WORKSPACE } from "../app/samples.js"

let server, origin, browser
before(async () => {
  server = await listen()
  origin = server.origin
  browser = await chromium.launch({ channel: "chrome", headless: true })
})
after(async () => {
  await browser?.close()
  await server?.close()
})

async function open(context) {
  const page = await context.newPage()
  page.setDefaultTimeout(8000)
  await page.addInitScript(() => localStorage.setItem("rdf-editor-intro-seen", "1"))
  const errors = []
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()))
  page.on("pageerror", (e) => errors.push(String(e)))
  await page.goto(origin + "/index.html")
  await page.locator("body[data-ready='true']").waitFor({ timeout: 20_000 })
  return { page, errors }
}
const newContext = () => browser.newContext({ viewport: { width: 1440, height: 900 } })
const saved = (page) => page.locator("body[data-saved='true']").waitFor({ timeout: 10_000 })
const text = (page, p) => page.evaluate((p) => window.monaco.editor.getModel(window.monaco.Uri.parse(`file:///work/${p}`))?.getValue(), p)
const item = (page, p) => page.locator(`[role=treeitem][data-path="${p}"]`)
const openFile = async (page, p) => {
  await item(page, p).click()
  await page.getByRole("tab", { name: p.split("/").pop() }).waitFor()
}
// Put the cursor on `needle` in the active editor.
const at = (page, needle) =>
  page.evaluate((needle) => {
    const ed = window.monaco.editor.getEditors()[0]
    const m = ed.getModel()
    ed.setPosition(m.getPositionAt(m.getValue().indexOf(needle)))
    ed.focus()
  }, needle)
// The kept records, read straight from IndexedDB.
const records = (page) =>
  page.evaluate(
    () =>
      new Promise((resolve, reject) => {
        const req = indexedDB.open("rdf-toolbox-editor")
        req.onerror = () => reject(req.error)
        req.onsuccess = () => {
          const db = req.result
          const tx = db.transaction(["files", "meta"])
          const out = {}
          tx.objectStore("files").getAll().onsuccess = (e) => (out.files = e.target.result)
          tx.objectStore("meta").get("layout").onsuccess = (e) => (out.layout = e.target.result)
          tx.oncomplete = () => (db.close(), resolve(out))
        }
      })
  )

test("the workspace is kept as one record per file, each with a revision, and the layout apart", async () => {
  const ctx = await newContext()
  try {
    const { page, errors } = await open(ctx)
    await saved(page)
    const kept = await records(page)
    assert.equal(kept.files.length, WORKSPACE.length)
    assert.ok(kept.files.every((f) => f.rev === 1 && typeof f.text === "string"))
    assert.deepEqual(Object.keys(kept.layout).sort(), ["expanded", "focused", "folders", "groups", "roots", "settings"])
    assert.equal(kept.layout.groups[0].active, "start-here.ttl")
    assert.deepEqual(errors, [])
  } finally {
    await ctx.close()
  }
})

test("only what changed is written: an edit writes its file with the next revision; a cursor move and a diagnostics publish write nothing", async () => {
  const ctx = await newContext()
  try {
    const { page } = await open(ctx)
    await saved(page)
    // Count every record put into IndexedDB from here on.
    await page.evaluate(() => {
      window.__puts = []
      const put = IDBObjectStore.prototype.put
      IDBObjectStore.prototype.put = function (value, key) {
        window.__puts.push(this.name + ":" + (key ?? value?.path ?? "?"))
        return put.call(this, value, key)
      }
    })
    // Cursor moves, and the diagnostics the server publishes meanwhile: no write is even asked for.
    await page.evaluate(() => window.monaco.editor.getEditors()[0].focus())
    for (let i = 0; i < 5; i++) await page.keyboard.press("ArrowDown")
    await page.waitForFunction(() => document.body.dataset.busy === "false")
    assert.equal(await page.evaluate(() => document.body.dataset.saved), "true", "nothing is waiting to be written")
    // An edit: its file only, one revision on.
    await openFile(page, "data/people.ttl")
    await saved(page)
    await page.evaluate(() => (window.__puts.length = 0))
    await at(page, "id:bob")
    await page.keyboard.type("# kept\n")
    assert.equal(await page.evaluate(() => document.body.dataset.saved), "false", "a change is waiting to be written")
    await saved(page)
    assert.deepEqual(await page.evaluate(() => window.__puts), ["files:data/people.ttl"])
    const kept = await records(page)
    assert.equal(kept.files.find((f) => f.path === "data/people.ttl").rev, 2)
    assert.match(kept.files.find((f) => f.path === "data/people.ttl").text, /# kept\nid:bob/)
    assert.ok(kept.files.filter((f) => f.path !== "data/people.ttl").every((f) => f.rev === 1), "the other files were not rewritten")
    // A structure change: the layout (and the new file).
    await page.evaluate(() => (window.__puts.length = 0))
    await page.getByRole("button", { name: "New File" }).click()
    await page.locator(".tree-input").fill("new.ttl")
    await page.locator(".tree-input").press("Enter")
    await item(page, "data/new.ttl").waitFor()
    await saved(page)
    assert.deepEqual((await page.evaluate(() => window.__puts)).sort(), ["files:data/new.ttl", "meta:layout"])
    // Deleting a file removes its record.
    await page.evaluate(() => (window.__puts.length = 0))
    await item(page, "data/new.ttl").click({ button: "right" })
    await page.getByRole("menuitem", { name: "Delete" }).click()
    await saved(page)
    assert.equal((await records(page)).files.some((f) => f.path === "data/new.ttl"), false)
  } finally {
    await ctx.close()
  }
})

test("the database connection is kept, and lets go when another tab upgrades the database", async () => {
  const ctx = await newContext()
  try {
    const { page } = await open(ctx)
    const result = await page.evaluate(async () => {
      const store = await import(location.origin + "/store.js")
      const name = "versionchange-test"
      const first = await store.open(name, 2)
      const again = await store.open(name, 2)
      const kept = first === again
      // Another tab asks for a newer version: a connection that stays open would block it.
      const upgraded = await new Promise((resolve) => {
        const req = indexedDB.open(name, 3)
        let blocked = false
        req.onblocked = () => (blocked = true)
        req.onsuccess = () => (req.result.close(), resolve({ blocked }))
        req.onerror = () => resolve({ error: String(req.error) })
        setTimeout(() => resolve({ timeout: true, blocked }), 4000)
      })
      indexedDB.deleteDatabase(name)
      return { kept, upgraded }
    })
    assert.equal(result.kept, true, "one connection")
    assert.deepEqual(result.upgraded, { blocked: false }, "the upgrade was not held up by this tab")
  } finally {
    await ctx.close()
  }
})

test("a file whose stored revision is not the one a tab saw is not overwritten", async () => {
  const ctx = await newContext()
  try {
    const { page } = await open(ctx)
    const out = await page.evaluate(async () => {
      const store = await import(location.origin + "/store.js")
      const name = "revision-test"
      const first = await store.write({ put: [{ path: "a.ttl", text: "one", rev: 0 }] }, name, 2)
      const stale = await store.write({ put: [{ path: "a.ttl", text: "two", rev: 0 }] }, name, 2)
      const second = await store.write({ put: [{ path: "a.ttl", text: "three", rev: 1 }], del: [] }, name, 2)
      const kept = await store.readAll(name, 2)
      const removed = await store.write({ del: [{ path: "a.ttl", rev: 2 }], layout: { folders: [] } }, name, 2)
      const after = await store.readAll(name, 2)
      indexedDB.deleteDatabase(name)
      return { first: [first.ok, [...first.revs], first.conflicts], stale: [stale.ok, stale.conflicts], second: [second.ok, [...second.revs]], kept, removed: removed.ok, after }
    })
    assert.deepEqual(out.first, [true, [["a.ttl", 1]], []])
    assert.deepEqual(out.stale, [true, ["a.ttl"]])
    assert.deepEqual(out.second, [true, [["a.ttl", 2]]])
    assert.equal(out.kept, null, "no layout yet: nothing kept as a workspace")
    assert.equal(out.removed, true)
    assert.deepEqual(out.after, { files: [], layout: { folders: [] } })
  } finally {
    await ctx.close()
  }
})

test("a workspace kept by the first storage layout (one record) is carried over", async () => {
  const ctx = await newContext()
  try {
    // Make the old database where the page will look, before the page runs.
    const seed = await ctx.newPage()
    await seed.goto(origin + "/dom.js")
    await seed.evaluate(
      () =>
        new Promise((resolve, reject) => {
          const req = indexedDB.open("rdf-toolbox-editor", 1)
          req.onupgradeneeded = () => req.result.createObjectStore("workspace")
          req.onsuccess = () => {
            const tx = req.result.transaction("workspace", "readwrite")
            tx.objectStore("workspace").put(
              {
                files: [
                  { path: "old/a.ttl", text: "# from before\n", disk: undefined },
                  { path: "b.ttl", text: "# also\n" },
                ],
                folders: ["empty"],
                expanded: ["old"],
                roots: [],
                groups: [{ tabs: ["old/a.ttl"], active: "old/a.ttl" }],
                focused: 0,
                settings: { "editor.minimap.enabled": false },
              },
              "current"
            )
            tx.oncomplete = () => (req.result.close(), resolve())
            tx.onerror = () => reject(tx.error)
          }
        })
    )
    await seed.close()
    const { page, errors } = await open(ctx)
    await item(page, "old/a.ttl").waitFor()
    await item(page, "empty").waitFor()
    assert.equal(await text(page, "old/a.ttl"), "# from before\n")
    assert.equal(await text(page, "b.ttl"), "# also\n")
    await page.getByRole("tab", { name: "a.ttl" }).waitFor()
    const kept = await records(page)
    assert.deepEqual(kept.files.map((f) => [f.path, f.rev]).sort(), [["b.ttl", 1], ["old/a.ttl", 1]])
    assert.deepEqual(kept.layout.settings, { "editor.minimap.enabled": false })
    assert.equal(await page.evaluate(() => indexedDB.databases().then((l) => l.find((d) => d.name === "rdf-toolbox-editor").version)), 2)
    assert.deepEqual(errors, [])
  } finally {
    await ctx.close()
  }
})

test("two tabs: the second shows the workspace read-only with a notice, writes nothing, and takes over when the first closes", async () => {
  const ctx = await newContext()
  try {
    const first = await open(ctx)
    await saved(first.page)
    await openFile(first.page, "data/people.ttl")
    await at(first.page, "id:bob")
    await first.page.keyboard.type("# from the first tab\n")
    await saved(first.page)

    const second = await open(ctx)
    assert.equal(await second.page.evaluate(() => document.body.dataset.saved), "readonly")
    const notice = second.page.getByRole("dialog", { name: "Open in another tab" })
    await notice.waitFor()
    // It carries the same credit line as the first-visit note.
    assert.deepEqual(await notice.locator(".intro-foot a").allTextContents(), ["turtle-lsp", "GitHub", "Get it for VS Code"])
    await notice.getByRole("button", { name: "Read only" }).click()
    await notice.waitFor({ state: "hidden" })
    assert.match(await second.page.locator("#status-storage").textContent(), /Read-only/)
    // It shows what the first tab kept.
    assert.match(await text(second.page, "data/people.ttl"), /# from the first tab\nid:bob/)
    // Typing is refused: the editors are read-only.
    assert.equal(await second.page.evaluate(() => window.monaco.editor.getEditors().every((e) => e.getOption(window.monaco.editor.EditorOption.readOnly))), true)
    // Its errors are still drawn in the text, not only listed in Problems.
    await second.page.waitForFunction(() => document.querySelectorAll(".view-overlays .squiggly-error").length > 0, null, { timeout: 10_000 })
    // Typing there says why it is refused, in the notice, not Monaco's bubble.
    await second.page.locator(".view-lines").first().click()
    await second.page.keyboard.type("x")
    await notice.waitFor()
    assert.equal(await second.page.locator(".monaco-editor-overlaymessage:visible").count(), 0)
    await second.page.keyboard.press("Escape")
    await notice.waitFor({ state: "hidden" })
    // So are changes to the files and folders, with the reason.
    await second.page.getByRole("button", { name: "New File" }).click()
    await notice.waitFor()
    await notice.getByRole("button", { name: "Read only" }).click()
    assert.equal(await second.page.locator(".tree-input").count(), 0)
    await second.page.evaluate(() => window.monaco.editor.getEditors()[0].trigger("test", "rdf.fixAll", {}))
    // Even a change made in code is not written.
    await second.page.evaluate(() => window.monaco.editor.getModel(window.monaco.Uri.parse("file:///work/data/people.ttl")).setValue("# overwritten by the second tab\n"))
    await second.page.evaluate(() => new Promise((r) => setTimeout(r, 700)))
    assert.equal(await second.page.evaluate(() => document.body.dataset.saved), "readonly")

    // The first tab goes on and still owns the workspace.
    await first.page.keyboard.type("# more\n")
    await saved(first.page)
    const kept = await records(first.page)
    assert.match(kept.files.find((f) => f.path === "data/people.ttl").text, /# from the first tab\n/)
    assert.doesNotMatch(kept.files.find((f) => f.path === "data/people.ttl").text, /overwritten/)

    // The first tab closes: the second owns the workspace, with what the first kept.
    await first.page.close()
    await second.page.locator("body[data-saved='true']").waitFor({ timeout: 10_000 })
    await second.page.locator("#toast", { hasText: "You can edit here now" }).waitFor()
    assert.match(await text(second.page, "data/people.ttl"), /# from the first tab\n# more\nid:bob/)
    assert.equal(await second.page.evaluate(() => window.monaco.editor.getEditors().some((e) => e.getOption(window.monaco.editor.EditorOption.readOnly))), false)
    await openFile(second.page, "data/people.ttl")
    await at(second.page, "id:bob")
    await second.page.keyboard.type("# from the second tab\n")
    await saved(second.page)
    assert.match((await records(second.page)).files.find((f) => f.path === "data/people.ttl").text, /# from the second tab\n/)
    assert.deepEqual(second.errors, [])
  } finally {
    await ctx.close()
  }
})

test("two tabs: Edit here moves the workspace to the second tab, with what the first had not written yet, and the first becomes read-only", async () => {
  const ctx = await newContext()
  try {
    const first = await open(ctx)
    await saved(first.page)
    const second = await open(ctx)
    const notice = second.page.getByRole("dialog", { name: "Open in another tab" })
    await notice.waitFor()

    // The first tab types; the hand-over writes it before the second tab reads.
    await openFile(first.page, "data/people.ttl")
    await at(first.page, "id:bob")
    await first.page.keyboard.type("# typed just before\n")
    await notice.getByRole("button", { name: "Edit here" }).click()
    await second.page.locator("body[data-saved='true']").waitFor({ timeout: 10_000 })
    await second.page.locator("#toast", { hasText: "You can edit here now" }).waitFor()
    assert.match(await text(second.page, "data/people.ttl"), /# typed just before\nid:bob/)

    // The first tab is read-only now, and says why.
    await first.page.getByRole("dialog", { name: "Editing moved to another tab" }).waitFor()
    assert.equal(await first.page.evaluate(() => document.body.dataset.saved), "readonly")
    assert.equal(await first.page.evaluate(() => window.monaco.editor.getEditors().every((e) => e.getOption(window.monaco.editor.EditorOption.readOnly))), true)

    // The second tab writes; the first tab can take it back the same way.
    await openFile(second.page, "data/people.ttl")
    await at(second.page, "id:bob")
    await second.page.keyboard.type("# from the second tab\n")
    await saved(second.page)
    await first.page.getByRole("dialog", { name: "Editing moved to another tab" }).getByRole("button", { name: "Edit here" }).click()
    await first.page.locator("body[data-saved='true']").waitFor({ timeout: 10_000 })
    assert.match(await text(first.page, "data/people.ttl"), /# from the second tab\n/)
    await second.page.getByRole("dialog", { name: "Editing moved to another tab" }).waitFor()
    assert.deepEqual(first.errors, [])
    assert.deepEqual(second.errors, [])
  } finally {
    await ctx.close()
  }
})

test("a tab that takes over the workspace takes the settings the other tab kept, and writes them back as they are", async () => {
  const ctx = await newContext()
  try {
    const first = await open(ctx)
    await saved(first.page)
    const second = await open(ctx)
    assert.equal(await second.page.evaluate(() => document.body.dataset.saved), "readonly")

    // The first tab changes a setting after the second one started.
    await first.page.locator(".group .monaco-editor textarea").first().focus()
    await first.page.keyboard.press("ControlOrMeta+Comma")
    const settings = first.page.getByRole("region", { name: "Settings" })
    await settings.getByLabel("Minimap: Enabled", { exact: true }).uncheck()
    await first.page.keyboard.press("Escape")
    await saved(first.page)
    assert.deepEqual((await records(first.page)).layout.settings, { "editor.minimap.enabled": false })

    await first.page.close()
    await second.page.locator("body[data-saved='true']").waitFor({ timeout: 10_000 })
    await second.page.locator("#toast", { hasText: "You can edit here now" }).waitFor()
    const minimap = () => second.page.evaluate(() => window.monaco.editor.getEditors().map((e) => e.getOption(window.monaco.editor.EditorOption.minimap).enabled))
    assert.ok((await minimap()).every((on) => on === false), String(await minimap()))
    // A change to the layout writes it with the settings the first tab kept.
    await openFile(second.page, "data/graphs.trig")
    await saved(second.page)
    const kept = await records(second.page)
    assert.ok(kept.layout.groups.some((g) => g.tabs.includes("data/graphs.trig")))
    assert.deepEqual(kept.layout.settings, { "editor.minimap.enabled": false })
    assert.deepEqual(second.errors, [])
  } finally {
    await ctx.close()
  }
})

// A context whose folder picker answers with the folder "proj" of the
// browser's private file system (OPFS), seeded with `files`.
async function inPlaceContext(files) {
  const context = await newContext()
  await context.addInitScript(() => {
    window.showDirectoryPicker = async () => (await navigator.storage.getDirectory()).getDirectoryHandle("proj", { create: true })
  })
  const seed = await context.newPage()
  await seed.goto(origin + "/index.html")
  await seed.evaluate(async (files) => {
    const root = await (await navigator.storage.getDirectory()).getDirectoryHandle("proj", { create: true })
    for (const [p, text] of Object.entries(files)) {
      const w = await (await root.getFileHandle(p, { create: true })).createWritable()
      await w.write(text)
      await w.close()
    }
  }, files)
  await seed.close()
  return context
}
const disk = (page, p) => page.evaluate(async (p) => (await (await (await (await navigator.storage.getDirectory()).getDirectoryHandle("proj")).getFileHandle(p)).getFile()).text(), p)
const A = "@prefix ex: <https://e.org/> .\n\nex:a ex:b ex:c .\n"

test("a read-only tab writes nothing: Ctrl+S, Replace and Compare with Saved leave the disk with the owner's text", async () => {
  const ctx = await inPlaceContext({ "a.ttl": A })
  try {
    const first = await open(ctx)
    await first.page.getByRole("button", { name: "Open Folder in Place" }).click()
    await openFile(first.page, "proj/a.ttl")
    await saved(first.page)

    const second = await open(ctx)
    const notice = second.page.getByRole("dialog", { name: "Open in another tab" })
    await notice.getByRole("button", { name: "Read only" }).click()
    await openFile(second.page, "proj/a.ttl")
    assert.equal(await text(second.page, "proj/a.ttl"), A)

    // The owner saves a change to disk.
    await at(first.page, "ex:a")
    await first.page.keyboard.type("# from the owner\n")
    await first.page.keyboard.press("ControlOrMeta+s")
    await first.page.locator("#toast", { hasText: "Saved proj/a.ttl to disk" }).waitFor()
    const owned = await disk(first.page, "a.ttl")
    assert.match(owned, /# from the owner\n/)

    // Ctrl+S in the read-only tab: refused, with the reason.
    await second.page.evaluate(() => window.monaco.editor.getEditors()[0].focus())
    await second.page.keyboard.press("ControlOrMeta+s")
    await notice.waitFor()
    await notice.getByRole("button", { name: "Read only" }).click()
    await second.page.evaluate(() => new Promise((r) => setTimeout(r, 300)))
    assert.equal(await disk(second.page, "a.ttl"), owned)

    // Replace All in the read-only tab: refused, the text stays.
    await second.page.locator("#act-search").click()
    await second.page.getByRole("textbox", { name: "Search", exact: true }).fill("ex:c")
    await second.page.getByRole("textbox", { name: "Search", exact: true }).press("Enter")
    await second.page.locator("#view-search .sx-file").first().waitFor()
    await second.page.getByRole("button", { name: "Toggle Replace" }).click()
    await second.page.getByRole("textbox", { name: "Replace", exact: true }).fill("ex:z")
    await second.page.getByRole("button", { name: "Replace All", exact: true }).click()
    await notice.waitFor()
    await notice.getByRole("button", { name: "Read only" }).click()
    assert.equal(await text(second.page, "proj/a.ttl"), A)

    // Compare with Saved in the read-only tab: the file side cannot be edited.
    await second.page.evaluate(() => window.monaco.editor.getEditors()[0].trigger("test", "file.compareSaved", {}))
    await second.page.getByRole("region", { name: "Diff" }).waitFor()
    assert.equal(await second.page.evaluate(() => window.monaco.editor.getDiffEditors()[0].getModifiedEditor().getOption(window.monaco.editor.EditorOption.readOnly)), true)
    await second.page.evaluate(() => window.monaco.editor.getDiffEditors()[0].getModifiedEditor().trigger("keyboard", "type", { text: "x" }))
    assert.equal(await text(second.page, "proj/a.ttl"), A)
    assert.equal(await disk(second.page, "a.ttl"), owned)
  } finally {
    await ctx.close()
  }
})

const refuseWrites = (page) => page.evaluate(() => {
  const transaction = IDBDatabase.prototype.transaction
  IDBDatabase.prototype.transaction = function (stores, mode) {
    if (mode === "readwrite") throw new DOMException("over quota", "QuotaExceededError")
    return transaction.call(this, stores, mode)
  }
})

test("a browser save that fails is said, and leaving asks", async () => {
  const ctx = await newContext()
  try {
    const { page } = await open(ctx)
    await saved(page)
    await refuseWrites(page)
    await openFile(page, "data/people.ttl")
    await at(page, "id:bob")
    await page.keyboard.type("# not kept\n")
    await page.locator("body[data-saved=error]").waitFor()
    await page.evaluate(() => window.monaco.editor.getEditors()[0].getAction("file.saveAll").run())
    const message = await page.locator("#toast").innerText()
    const dialogs = []
    page.on("dialog", (d) => (dialogs.push(d.type()), d.accept()))
    await page.reload()
    assert.deepEqual({ message, dialogs }, {
      message: "Not kept: this browser refuses storage. Download or export the files to keep a copy.",
      dialogs: ["beforeunload"],
    })
  } finally {
    await ctx.close()
  }
})

test("a reload right after typing keeps the text or asks first", async () => {
  const ctx = await newContext()
  try {
    const { page } = await open(ctx)
    await openFile(page, "data/people.ttl")
    await saved(page)
    await at(page, "id:bob")
    await page.keyboard.type("# kept\n")
    assert.equal(await page.locator("body").getAttribute("data-saved"), "false")
    const leaving = Promise.race([page.waitForEvent("dialog"), page.waitForEvent("load").then(() => null)])
    await page.evaluate(() => setTimeout(() => location.reload(), 0))
    const prompt = await leaving
    if (prompt) {
      assert.equal(prompt.type(), "beforeunload")
      await prompt.dismiss()
    } else await page.locator("body[data-ready=true]").waitFor()
    assert.match(await text(page, "data/people.ttl"), /# kept\nid:bob/)
  } finally {
    await ctx.close()
  }
})

// The page hears `pagehide` and stays (kept in the back-forward cache, or an
// unload that did not happen). Returns `data-saved` just before.
const hideAndStay = (page) =>
  page.evaluate(() => {
    const state = document.body.dataset.saved
    dispatchEvent(new PageTransitionEvent("pagehide"))
    return state
  })
// What a settled write left: "true", "error", "conflict" or "readonly".
const settledState = (page) =>
  page.waitForFunction(() => document.body.dataset.saved !== "false", null, { timeout: 10_000 }).then((h) => h.evaluate(() => document.body.dataset.saved))

test("a page that stays after pagehide keeps writing, and a reload shows its latest text", async () => {
  const ctx = await newContext()
  try {
    const { page } = await open(ctx)
    await openFile(page, "data/people.ttl")
    await saved(page)
    const dialogs = []
    page.on("dialog", (d) => (dialogs.push(d.type()), d.accept()))
    await at(page, "id:bob")
    await page.keyboard.type("# first\n")
    assert.equal(await hideAndStay(page), "false")
    await page.keyboard.type("# second\n")
    await saved(page)
    await page.reload()
    await page.locator("body[data-ready=true]").waitFor()
    const latest = /# first\n# second\nid:bob/.test(await text(page, "data/people.ttl"))
    await openFile(page, "data/people.ttl")
    await at(page, "id:bob")
    await page.keyboard.type("# third\n")
    assert.deepEqual({ latest, next: await settledState(page), dialogs }, { latest: true, next: "true", dialogs: [] })
  } finally {
    await ctx.close()
  }
})

test("a newer write from another tab is not hidden by a reload", async () => {
  const ctx = await newContext()
  try {
    const first = await open(ctx)
    await openFile(first.page, "data/people.ttl")
    await saved(first.page)
    await at(first.page, "id:bob")
    await first.page.keyboard.type("# from the first tab\n")
    assert.equal(await hideAndStay(first.page), "false")

    const second = await open(ctx)
    const notice = second.page.getByRole("dialog", { name: "Open in another tab" })
    await notice.getByRole("button", { name: "Edit here" }).click()
    await second.page.locator("#toast", { hasText: "You can edit here now" }).waitFor()
    await openFile(second.page, "data/people.ttl")
    await at(second.page, "id:bob")
    await second.page.keyboard.type("# from the second tab\n")
    const written = await settledState(second.page)
    await first.page.close()
    second.page.on("dialog", (d) => d.accept())
    await second.page.reload()
    await second.page.locator("body[data-ready=true]").waitFor()
    const latest = /# from the first tab\n# from the second tab\nid:bob/.test(await text(second.page, "data/people.ttl"))
    assert.deepEqual({ written, latest, next: await settledState(second.page) }, { written: "true", latest: true, next: "true" })
  } finally {
    await ctx.close()
  }
})

test("a read-only tab does not ask before leaving when it changed nothing", async () => {
  const ctx = await newContext()
  try {
    const first = await open(ctx)
    await openFile(first.page, "data/people.ttl")
    await saved(first.page)
    await at(first.page, "id:bob")
    await first.page.keyboard.type("# from the first tab\n")
    assert.equal(await hideAndStay(first.page), "false")

    const second = await open(ctx)
    const notice = second.page.getByRole("dialog", { name: "Open in another tab" })
    // A click: Chrome asks before leaving only a page the user acted on.
    await notice.getByRole("button", { name: "Read only" }).click()
    const dialogs = []
    second.page.on("dialog", (d) => (dialogs.push(d.type()), d.accept()))
    await second.page.reload()
    await second.page.locator("body[data-ready=true]").waitFor()
    assert.deepEqual(dialogs, [])
  } finally {
    await ctx.close()
  }
})

test("a hand-over that cannot write keeps the workspace in the first tab, with its text, and says why", async () => {
  const ctx = await newContext()
  try {
    const first = await open(ctx)
    await saved(first.page)
    const second = await open(ctx)
    const notice = second.page.getByRole("dialog", { name: "Open in another tab" })
    await notice.waitFor()

    // From here on this browser refuses to write the first tab's workspace.
    await refuseWrites(first.page)
    await openFile(first.page, "data/people.ttl")
    await at(first.page, "id:bob")
    await first.page.keyboard.type("# not kept\n")
    await notice.getByRole("button", { name: "Edit here" }).click()

    // The first tab keeps the workspace and its text, and says why.
    const kept = first.page.getByRole("dialog").filter({ hasText: "could not be kept" })
    await kept.waitFor({ timeout: 10_000 })
    assert.match(await kept.textContent(), /refuses storage/)
    assert.match(await text(first.page, "data/people.ttl"), /# not kept\nid:bob/)
    assert.equal(await first.page.evaluate(() => window.monaco.editor.getEditors().some((e) => e.getOption(window.monaco.editor.EditorOption.readOnly))), false)
    assert.equal(await first.page.evaluate(() => document.body.dataset.saved), "error")
    // The second tab stays read-only, and says why.
    await second.page.locator("#toast", { hasText: "could not keep" }).waitFor()
    await second.page.evaluate(() => new Promise((r) => setTimeout(r, 3500)))
    assert.equal(await second.page.evaluate(() => document.body.dataset.saved), "readonly")
    assert.doesNotMatch(await text(second.page, "data/people.ttl"), /# not kept/)
  } finally {
    await ctx.close()
  }
})

// From here on a write to database `name` in `page` takes `ms` and then fails,
// writing nothing: its transaction's stores do nothing, and it aborts.
const slowFailingWrites = (page, name, ms) =>
  page.evaluate(
    ({ name, ms }) => {
      const transaction = IDBDatabase.prototype.transaction
      IDBDatabase.prototype.transaction = function (stores, mode) {
        if (mode !== "readwrite" || this.name !== name) return transaction.call(this, stores, mode)
        const request = () => ({})
        const tx = { objectStore: () => ({ get: request, put: request, delete: request }), abort() {} }
        setTimeout(() => tx.onabort?.(), ms)
        return tx
      }
    },
    { name, ms }
  )

test("a hand-over whose write outlasts the wait: the other tab takes the workspace, and when the write then fails this tab says which files were not kept", async () => {
  const ctx = await newContext()
  try {
    const first = await open(ctx)
    await saved(first.page)
    const second = await open(ctx)
    const notice = second.page.getByRole("dialog", { name: "Open in another tab" })
    await notice.waitFor()

    await slowFailingWrites(first.page, "rdf-toolbox-editor", 4500)
    await openFile(first.page, "data/people.ttl")
    await at(first.page, "id:bob")
    await first.page.keyboard.type("# not kept\n")
    await notice.getByRole("button", { name: "Edit here" }).click()

    // The first tab does not answer in time: the second takes the workspace.
    await second.page.locator("#toast", { hasText: "You can edit here now" }).waitFor({ timeout: 10_000 })
    await first.page.getByRole("dialog", { name: "Editing moved to another tab" }).waitFor()
    // The write fails after that: the first tab names the file it did not keep, and does not claim the workspace.
    await first.page.locator("#toast", { hasText: "Not kept in this browser: data/people.ttl" }).waitFor({ timeout: 10_000 })
    assert.equal(await first.page.getByRole("dialog").filter({ hasText: "could not be kept" }).count(), 0)
    assert.equal(await first.page.evaluate(() => document.body.dataset.saved), "readonly")
    // Leaving the page asks first: the file is kept nowhere.
    const leaving = first.page.waitForEvent("dialog")
    await first.page.close({ runBeforeUnload: true })
    const dialog = await leaving
    assert.equal(dialog.type(), "beforeunload")
    await dialog.dismiss()
  } finally {
    await ctx.close()
  }
})

test("deletes carry the revision they saw, and a move that hits a conflict changes nothing", async () => {
  const ctx = await newContext()
  try {
    const { page } = await open(ctx)
    const out = await page.evaluate(async () => {
      const store = await import(location.origin + "/store.js")
      const name = "move-test"
      await store.write({ put: [{ path: "a.ttl", text: "a", rev: 0 }, { path: "b.ttl", text: "b", rev: 0 }], layout: {} }, name, 2)
      // Another tab wrote a.ttl again: a delete of revision 1 is stale.
      await store.write({ put: [{ path: "a.ttl", text: "a2", rev: 1 }] }, name, 2)
      const staleDelete = await store.write({ del: [{ path: "a.ttl", rev: 1 }] }, name, 2)
      // a.ttl moved to b.ttl by a tab that thought b.ttl did not exist.
      const move = await store.write({ put: [{ path: "b.ttl", text: "a2", rev: 0 }], del: [{ path: "a.ttl", rev: 2 }] }, name, 2)
      const kept = (await store.readAll(name, 2)).files.map((f) => [f.path, f.text, f.rev]).sort()
      const del = await store.write({ del: [{ path: "a.ttl", rev: 2 }] }, name, 2)
      const after = (await store.readAll(name, 2)).files.map((f) => f.path)
      // A file another tab deleted already: deleting it again is no conflict.
      const again = await store.write({ del: [{ path: "a.ttl", rev: 2 }] }, name, 2)
      indexedDB.deleteDatabase(name)
      return { staleDelete: [staleDelete.ok, staleDelete.conflicts], move: [move.ok, move.conflicts, [...move.revs]], kept, del: [del.ok, del.conflicts], after, again: [again.ok, again.conflicts] }
    })
    assert.deepEqual(out.staleDelete, [true, ["a.ttl"]])
    assert.deepEqual(out.move, [true, ["b.ttl"], []])
    assert.deepEqual(out.kept, [["a.ttl", "a2", 2], ["b.ttl", "b", 1]], "both records stay")
    assert.deepEqual(out.del, [true, []])
    assert.deepEqual(out.after, ["b.ttl"])
    assert.deepEqual(out.again, [true, []])
  } finally {
    await ctx.close()
  }
})

test("the workspace store: a conflict is kept until the workspace is read again; release writes what comes in while it writes, then nothing", async () => {
  const ctx = await newContext()
  try {
    const { page } = await open(ctx)
    const out = await page.evaluate(async () => {
      const { createWorkspaceStore } = await import(location.origin + "/workspace-store.js")
      const db = await import(location.origin + "/store.js")
      const name = "store-test"
      const texts = new Map([["a.ttl", "a"], ["b.ttl", "b"]])
      const make = (onState = () => {}) => createWorkspaceStore({ name, version: 2, delay: 10_000, source: { file: (p) => (texts.has(p) ? { text: texts.get(p) } : null), layout: () => ({}) }, onState })
      const one = make()
      one.touch("a.ttl")
      one.touchLayout()
      const firstFlush = await one.flush()
      await one.load()
      const two = make()
      await two.load()
      // Both saw revision 1; the first writes revision 2, the second conflicts.
      texts.set("a.ttl", "a from one")
      one.touch("a.ttl")
      await one.flush()
      texts.set("a.ttl", "a from two")
      two.touch("a.ttl")
      const conflicted = await two.flush()
      const afterConflict = [two.state, [...two.conflicts], two.atRisk]
      two.touch("a.ttl")
      const again = await two.flush()
      const still = [two.state, [...two.conflicts]]
      await two.load()
      const reloaded = [two.state, [...two.conflicts]]
      // Release: a change made while the write is under way is written too.
      let late = true
      const three = make((s) => {
        if (s === "saving" && late) ((late = false), texts.set("b.ttl", "b late"), three.touch("b.ttl"))
      })
      await three.load()
      texts.set("a.ttl", "a from three")
      three.touch("a.ttl")
      const released = await three.release()
      const kept = (await db.readAll(name, 2)).files.map((f) => [f.path, f.text]).sort()
      indexedDB.deleteDatabase(name)
      return { firstFlush, conflicted, afterConflict, again, still, reloaded, released, after: [three.ownership, three.state, await three.flush()], kept }
    })
    assert.equal(out.firstFlush, true)
    assert.equal(out.conflicted, false, "a conflicting write is not a kept one")
    assert.deepEqual(out.afterConflict, ["conflict", ["a.ttl"], true])
    assert.equal(out.again, false)
    assert.deepEqual(out.still, ["conflict", ["a.ttl"]], "the conflict stays: no clean status without a write")
    assert.deepEqual(out.reloaded, ["clean", []])
    assert.equal(out.released, true)
    assert.deepEqual(out.after, ["reader", "readonly", false], "released, the store writes nothing more")
    assert.deepEqual(out.kept, [["a.ttl", "a from three"], ["b.ttl", "b late"]])
  } finally {
    await ctx.close()
  }
})

test("the workspace store: a refused write puts text at risk until a retry succeeds", async () => {
  const ctx = await newContext()
  try {
    const { page } = await open(ctx)
    const out = await page.evaluate(async () => {
      const { createWorkspaceStore } = await import(location.origin + "/workspace-store.js")
      const { open } = await import(location.origin + "/store.js")
      const name = "retry-test"
      const db = await open(name)
      const store = createWorkspaceStore({ name, source: { file: () => ({ text: "a" }) } })
      store.touch("a.ttl")
      const waiting = store.atRisk
      db.transaction = () => { throw new DOMException("over quota", "QuotaExceededError") }
      const writing = store.flush()
      const during = store.atRisk
      await writing
      const refused = store.atRisk
      delete db.transaction
      await store.flush()
      indexedDB.deleteDatabase(name)
      return { waiting, during, refused, retried: store.atRisk }
    })
    assert.deepEqual(out, { waiting: true, during: true, refused: true, retried: false })
  } finally {
    await ctx.close()
  }
})

test("the workspace store: the files of a write under way are listed as not kept until it settles, and a failed write lists them again", async () => {
  const ctx = await newContext()
  try {
    const { page } = await open(ctx)
    await slowFailingWrites(page, "in-flight-test", 300)
    const out = await page.evaluate(async () => {
      const { createWorkspaceStore } = await import(location.origin + "/workspace-store.js")
      const store = createWorkspaceStore({ name: "in-flight-test", version: 2, delay: 10_000, source: { file: () => ({ text: "a" }), layout: () => ({}) } })
      store.touch("a.ttl")
      const writing = store.flush()
      const during = store.unsaved
      // Another tab takes the workspace while the write is under way.
      store.setReadOnly(true)
      const readerAtRisk = store.atRisk
      const kept = await writing
      indexedDB.deleteDatabase("in-flight-test")
      return { during, readerAtRisk, kept, after: [store.ownership, store.unsaved] }
    })
    assert.deepEqual(out.during, ["a.ttl"])
    assert.equal(out.readerAtRisk, true)
    assert.equal(out.kept, false)
    assert.deepEqual(out.after, ["reader", ["a.ttl"]])
  } finally {
    await ctx.close()
  }
})
