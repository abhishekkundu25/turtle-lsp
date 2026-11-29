// How the editor keeps its workspace in the browser: one record per file
// with a revision, a connection that lets go when another tab upgrades the
// database, writes only for changes to files and layout, the `data-saved`
// signal, the move from the first storage layout, two tabs on one workspace
// (the second reads, the first writes), and the sample files: their origin,
// removing them, replacing them, and the confirmation before the user's
// files go. Run `npm run web:build` first.
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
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

// `intro`: the first visit, with its note; `address`: the page's address.
async function open(context, { intro = false, address = "/index.html" } = {}) {
  const page = await context.newPage()
  page.setDefaultTimeout(8000)
  if (!intro) await page.addInitScript(() => localStorage.setItem("rdf-editor-intro-seen", "1"))
  const errors = []
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()))
  page.on("pageerror", (e) => errors.push(String(e)))
  await page.goto(origin + address)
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
      const removed = await store.write({ del: ["a.ttl"], layout: { folders: [] } }, name, 2)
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

// ---- the sample files ---------------------------------------------------------------------

const SAMPLE = WORKSPACE.map((f) => f.path).sort()
const paths = (page) => page.evaluate(() => [...document.querySelectorAll("[role=treeitem]")].map((r) => r.dataset.path))
// The files of the workspace, from the language side (every model), sorted.
const files = (page) => page.evaluate(() => window.monaco.editor.getModels().map((m) => m.uri.path.replace(/^\/work\//, "")).sort())
const run = (page, id) =>
  page.evaluate((id) => {
    const ed = window.monaco.editor.getEditors()[0]
    ed.focus()
    ed.trigger("test", id, {})
  }, id)
const pick = (page, named) => page.locator("#files-input").setInputFiles(Object.entries(named).map(([name, body]) => ({ name, mimeType: "text/plain", buffer: Buffer.from(body) })))
const MINE = { "mine.ttl": "@prefix ex: <http://example.org/> .\nex:a ex:b ex:c .\n", "more.ttl": "@prefix ex: <http://example.org/> .\nex:d ex:e ex:f .\n" }
// Import `named` into the sample as it came, keeping both.
async function keepBoth(page, named) {
  await pick(page, named)
  const notice = page.locator("#toast", { hasText: "Replace the sample with your files?" })
  await notice.waitFor()
  await notice.getByRole("button", { name: "Keep both" }).click()
  for (const name of Object.keys(named)) await item(page, name).waitFor()
}
const removeSample = (page) => page.getByRole("button", { name: "Remove Sample Files" })
const confirmation = (page) => page.locator("#confirm")
const origins = async (page) => Object.fromEntries((await records(page)).files.map((f) => [f.path, f.origin]))

test("Remove Sample Files keeps every file and folder the user made or imported, and goes when no sample file is left", async () => {
  const ctx = await newContext()
  try {
    const { page, errors } = await open(ctx)
    await saved(page)
    assert.deepEqual(await files(page), SAMPLE)
    await keepBoth(page, MINE)
    // A folder of the user's, empty, and a new file in a sample folder.
    await page.getByRole("button", { name: "New Folder" }).click()
    await page.locator(".tree-input").fill("notes")
    await page.locator(".tree-input").press("Enter")
    await item(page, "notes").waitFor()
    await item(page, "queries/people.rq").click()
    await page.getByRole("button", { name: "New File" }).click()
    await page.locator(".tree-input").fill("mine.rq")
    await page.locator(".tree-input").press("Enter")
    await item(page, "queries/mine.rq").waitFor()
    const supported = () => page.evaluate(() => window.monaco.editor.getEditors()[0].getAction("workspace.removeSample")?.isSupported() ?? false)
    assert.equal(await supported(), true, "the command palette offers it")

    await removeSample(page).click()
    // Nothing of the user's is at stake: no question.
    await page.locator("#toast", { hasText: `Removed ${WORKSPACE.length} sample files` }).waitFor()
    assert.equal(await confirmation(page).isVisible(), false)
    assert.deepEqual(await files(page), ["mine.ttl", "more.ttl", "queries/mine.rq"])
    await item(page, "start-here.ttl").waitFor({ state: "detached" })
    assert.deepEqual((await paths(page)).sort(), ["mine.ttl", "more.ttl", "notes", "queries", "queries/mine.rq"])
    await removeSample(page).waitFor({ state: "hidden" })
    assert.equal(await supported(), false, "nor does the command palette")
    // It stays so after a reload.
    await saved(page)
    await page.reload()
    await page.locator("body[data-ready='true']").waitFor({ timeout: 20_000 })
    await item(page, "mine.ttl").waitFor()
    assert.equal(await removeSample(page).isVisible(), false)
    assert.deepEqual(errors, [])
  } finally {
    await ctx.close()
  }
})

test("a file's origin is kept with it and survives a reload; an edited sample file is named before it goes, and Cancel and Escape change nothing", async () => {
  const ctx = await newContext()
  try {
    const { page, errors } = await open(ctx)
    await saved(page)
    assert.ok(Object.values(await origins(page)).every((o) => o === "sample"))
    await keepBoth(page, { "mine.ttl": MINE["mine.ttl"] })
    await openFile(page, "data/people.ttl")
    await at(page, "id:bob")
    await page.keyboard.type("# mine now\n")
    await saved(page)
    const kept = await origins(page)
    assert.equal(kept["data/people.ttl"], "edited")
    assert.equal(kept["mine.ttl"], "own")
    assert.equal(kept["start-here.ttl"], "sample")

    await page.reload()
    await page.locator("body[data-ready='true']").waitFor({ timeout: 20_000 })
    const before = await files(page)
    const dialog = page.getByRole("dialog", { name: "Remove the sample files?" })
    await removeSample(page).click()
    await dialog.waitFor()
    assert.match(await dialog.locator("#confirm-text").textContent(), new RegExp(`This removes ${WORKSPACE.length} sample files; your own files stay\\. You edited 1 of them`))
    assert.deepEqual(await dialog.locator("li").allTextContents(), ["data/people.ttl"])
    assert.equal(await page.evaluate(() => document.activeElement.textContent), "Cancel")
    // Tab goes round the buttons, and stays in the dialog.
    await page.keyboard.press("Tab")
    assert.equal(await page.evaluate(() => document.activeElement.textContent), `Remove ${WORKSPACE.length} sample files`)
    await page.keyboard.press("Shift+Tab")
    assert.equal(await page.evaluate(() => document.activeElement.textContent), "Cancel")
    await page.keyboard.press("Escape")
    await dialog.waitFor({ state: "hidden" })
    assert.deepEqual(await files(page), before)
    await removeSample(page).click()
    await dialog.getByRole("button", { name: "Cancel" }).click()
    await dialog.waitFor({ state: "hidden" })
    assert.deepEqual(await files(page), before)
    assert.match(await text(page, "data/people.ttl"), /# mine now\nid:bob/)

    await removeSample(page).click()
    await dialog.getByRole("button", { name: `Remove ${WORKSPACE.length} sample files` }).click()
    await dialog.waitFor({ state: "hidden" })
    assert.deepEqual(await files(page), ["mine.ttl"])
    // Undo puts them back, with their origins.
    await page.locator("#toast").getByRole("button", { name: "Undo" }).click()
    await item(page, "data/people.ttl").waitFor()
    assert.deepEqual(await files(page), [...SAMPLE, "mine.ttl"].sort())
    await saved(page)
    assert.equal((await origins(page))["data/people.ttl"], "edited")
    assert.deepEqual(errors, [])
  } finally {
    await ctx.close()
  }
})

test("a workspace kept before files had an origin loads with every file the user's: nothing passes for the sample", async () => {
  const ctx = await newContext()
  try {
    // The sample's own files, kept as this version's store did: no origin.
    const seed = await ctx.newPage()
    await seed.goto(origin + "/dom.js")
    await seed.evaluate(
      (sample) =>
        new Promise((resolve, reject) => {
          const req = indexedDB.open("rdf-toolbox-editor", 2)
          req.onupgradeneeded = () => (req.result.createObjectStore("files", { keyPath: "path" }), req.result.createObjectStore("meta"))
          req.onsuccess = () => {
            const tx = req.result.transaction(["files", "meta"], "readwrite")
            for (const f of sample) tx.objectStore("files").put({ path: f.path, text: f.text, rev: 1 })
            tx.objectStore("meta").put({ folders: [], expanded: [], roots: [], groups: [{ tabs: ["start-here.ttl"], active: "start-here.ttl" }], focused: 0, settings: {} }, "layout")
            tx.oncomplete = () => (req.result.close(), resolve())
            tx.onerror = () => reject(tx.error)
          }
        }),
      WORKSPACE.filter((f) => f.path === "start-here.ttl" || f.path.startsWith("data/people"))
    )
    await seed.close()
    const { page, errors } = await open(ctx)
    await page.getByRole("tab", { name: "start-here.ttl" }).waitFor()
    assert.deepEqual(await files(page), ["data/people.nt", "data/people.ttl", "start-here.ttl"])
    assert.equal(await removeSample(page).isVisible(), false, "no sample file to remove")
    // An import joins them without asking to replace anything.
    await pick(page, { "mine.ttl": MINE["mine.ttl"] })
    await page.locator("#toast", { hasText: "1 file imported" }).waitFor()
    assert.doesNotMatch(await page.locator("#toast").textContent(), /Replace/)
    // And every one of them counts as the user's when all files go.
    await run(page, "workspace.clear")
    const dialog = page.getByRole("dialog", { name: "Remove all files?" })
    await dialog.waitFor()
    assert.match(await dialog.locator("#confirm-text").textContent(), /This removes 4 files\. 4 of them exist only in this browser/)
    await page.keyboard.press("Escape")
    await dialog.waitFor({ state: "hidden" })
    assert.equal((await files(page)).length, 4)
    assert.deepEqual(errors, [])
  } finally {
    await ctx.close()
  }
})

test("Remove All Files asks first when files exist only in this browser, counting them; on the sample as it came it asks nothing", async () => {
  const ctx = await newContext()
  try {
    const { page, errors } = await open(ctx)
    await saved(page)
    await keepBoth(page, MINE)
    const total = WORKSPACE.length + 2
    const dialog = page.getByRole("dialog", { name: "Remove all files?" })
    await run(page, "workspace.clear")
    await dialog.waitFor()
    assert.equal(await dialog.locator("#confirm-text").textContent(), `This removes ${total} files. 2 of them exist only in this browser:`)
    assert.deepEqual((await dialog.locator("li").allTextContents()).sort(), ["mine.ttl", "more.ttl"])
    const buttons = await dialog.getByRole("button").allTextContents()
    assert.deepEqual(buttons, [`Remove ${total} files`, "Export as zip first", "Cancel"])
    await dialog.getByRole("button", { name: "Cancel" }).click()
    await dialog.waitFor({ state: "hidden" })
    assert.equal((await files(page)).length, total)
    await run(page, "workspace.clear")
    await dialog.waitFor()
    await page.keyboard.press("Escape")
    await dialog.waitFor({ state: "hidden" })
    assert.equal((await files(page)).length, total)
    await run(page, "workspace.clear")
    await dialog.getByRole("button", { name: `Remove ${total} files` }).click()
    await page.waitForFunction(() => !document.querySelector("[role=treeitem]"))
    assert.deepEqual(await files(page), [])

    // The sample as it came: nothing to lose, so no question.
    await run(page, "workspace.sample")
    await item(page, "start-here.ttl").waitFor()
    assert.equal(await dialog.isVisible(), false)
    await run(page, "workspace.clear")
    await page.waitForFunction(() => !document.querySelector("[role=treeitem]"))
    assert.equal(await dialog.isVisible(), false)
    assert.deepEqual(errors, [])
  } finally {
    await ctx.close()
  }
})

// The page cannot tell whether the browser saved the download, so the export
// removes nothing: the question stays until the user goes on or cancels.
test("Reset to the Sample: Export as zip first downloads the workspace and asks again; the reset waits for the user", async () => {
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 }, acceptDownloads: true })
  try {
    const { page, errors } = await open(ctx)
    await saved(page)
    await keepBoth(page, { "mine.ttl": MINE["mine.ttl"] })
    await run(page, "workspace.sample")
    const dialog = page.getByRole("dialog", { name: "Reset to the sample?" })
    await dialog.waitFor()
    assert.match(await dialog.locator("#confirm-text").textContent(), new RegExp(`The sample replaces the ${WORKSPACE.length + 1} files of the workspace\\. 1 of them exists only in this browser`))
    const download = page.waitForEvent("download")
    await dialog.getByRole("button", { name: "Export as zip first" }).click()
    const zip = await download
    assert.equal(zip.suggestedFilename(), "workspace.zip")
    const bytes = fs.readFileSync(await zip.path())
    assert.ok(bytes.includes(Buffer.from(MINE["mine.ttl"])), "the zip holds the user's file")
    // Still asking, and nothing removed.
    await page.evaluate(() => new Promise((r) => setTimeout(r, 300)))
    assert.equal(await dialog.isVisible(), true, "the question stays after the export")
    assert.match(await dialog.locator("#confirm-text").textContent(), /check that your browser saved it/)
    assert.equal(await item(page, "mine.ttl").count(), 1)
    // Cancel keeps everything; asked again, the user goes on.
    await dialog.getByRole("button", { name: "Cancel" }).click()
    await dialog.waitFor({ state: "hidden" })
    assert.equal(await item(page, "mine.ttl").count(), 1)
    await run(page, "workspace.sample")
    await dialog.getByRole("button", { name: "Reset to the sample" }).click()
    await item(page, "mine.ttl").waitFor({ state: "detached" })
    assert.deepEqual(await files(page), SAMPLE)
    await saved(page)
    assert.ok(Object.values(await origins(page)).every((o) => o === "sample"))
    assert.deepEqual(errors, [])
  } finally {
    await ctx.close()
  }
})

test("Open my files… puts the user's files in place of the sample, with an Undo; an import into the sample asks to replace it", async () => {
  const ctx = await newContext()
  try {
    const { page, errors } = await open(ctx, { intro: true })
    const note = page.getByRole("dialog", { name: "Private by design" })
    await note.waitFor()
    // One of the user's files has a sample file's name.
    const theirs = { ...MINE, "start-here.ttl": "# my own start\n" }
    const chooser = page.waitForEvent("filechooser")
    await note.getByRole("button", { name: "Open my files…" }).click()
    await (await chooser).setFiles(Object.entries(theirs).map(([name, body]) => ({ name, mimeType: "text/plain", buffer: Buffer.from(body) })))
    await page.locator("#toast", { hasText: "3 files imported, in place of the sample" }).waitFor()
    assert.deepEqual(await files(page), ["mine.ttl", "more.ttl", "start-here.ttl"])
    assert.equal(await removeSample(page).isVisible(), false)
    // Undo brings the sample back beside them; the user's start-here.ttl stays theirs.
    await page.locator("#toast").getByRole("button", { name: "Undo" }).click()
    await item(page, "prefixes.ttl").waitFor()
    assert.deepEqual(await files(page), [...SAMPLE, "mine.ttl", "more.ttl"].sort())
    assert.equal(await text(page, "start-here.ttl"), "# my own start\n")
    await saved(page)
    assert.equal((await origins(page))["start-here.ttl"], "own")

    // The sample as it came again; an import offers Replace, which removes the sample only.
    await run(page, "workspace.sample")
    await page.getByRole("dialog", { name: "Reset to the sample?" }).getByRole("button", { name: "Reset to the sample" }).click()
    await item(page, "mine.ttl").waitFor({ state: "detached" })
    await pick(page, { "mine.ttl": MINE["mine.ttl"] })
    const notice = page.locator("#toast", { hasText: "1 file imported. Replace the sample with your files?" })
    await notice.waitFor()
    await notice.getByRole("button", { name: "Replace" }).click()
    await page.locator("#toast", { hasText: `Removed ${WORKSPACE.length} sample files` }).waitFor()
    assert.deepEqual(await files(page), ["mine.ttl"])
    assert.deepEqual(errors, [])
  } finally {
    await ctx.close()
  }
})

test("a read-only tab still refuses to remove files: no confirmation, nothing removed", async () => {
  const ctx = await newContext()
  try {
    const first = await open(ctx)
    await saved(first.page)
    await keepBoth(first.page, { "mine.ttl": MINE["mine.ttl"] })
    await saved(first.page)
    const second = await open(ctx)
    const notice = second.page.getByRole("dialog", { name: "Open in another tab" })
    await notice.waitFor()
    await notice.getByRole("button", { name: "Read only" }).click()
    const before = await files(second.page)
    for (const act of [() => removeSample(second.page).click(), () => run(second.page, "workspace.clear"), () => run(second.page, "workspace.sample")]) {
      await act()
      await notice.waitFor()
      assert.equal(await confirmation(second.page).isVisible(), false)
      await notice.getByRole("button", { name: "Read only" }).click()
      await notice.waitFor({ state: "hidden" })
    }
    assert.deepEqual(await files(second.page), before)
    assert.equal((await records(first.page)).files.length, WORKSPACE.length + 1)
    assert.deepEqual(second.errors, [])
  } finally {
    await ctx.close()
  }
})

test("on a 375 px phone the first-visit dialog and the confirmation fit the screen", async () => {
  const ctx = await browser.newContext({ viewport: { width: 375, height: 740 }, isMobile: true, hasTouch: true, deviceScaleFactor: 2 })
  try {
    const { page, errors } = await open(ctx, { intro: true, address: "/index.html?editor" })
    // Every box in the dialog lies on the screen, and the page is no wider than it.
    const fits = (dialog) =>
      page.evaluate((id) => {
        const width = window.visualViewport.width
        const out = [...document.querySelectorAll(`#${id} .intro-card, #${id} .intro-card *`)].filter((e) => {
          const r = e.getBoundingClientRect()
          return r.width && (r.left < 0 || r.right > width + 0.5)
        })
        return { width, page: document.documentElement.scrollWidth, out: out.map((e) => e.tagName + "." + e.className) }
      }, dialog)
    const note = page.getByRole("dialog", { name: "Private by design" })
    await note.waitFor()
    assert.deepEqual(await fits("intro"), { width: 375, page: 375, out: [] })
    await note.getByRole("button", { name: "Start editing" }).click()
    await keepBoth(page, { "mine.ttl": MINE["mine.ttl"] })
    await run(page, "workspace.clear")
    await page.getByRole("dialog", { name: "Remove all files?" }).waitFor()
    assert.deepEqual(await fits("confirm"), { width: 375, page: 375, out: [] })
    assert.deepEqual(errors, [])
  } finally {
    await ctx.close()
  }
})

// Undo after a removal puts a file of a folder opened in place back with
// what is on disk: saved stays saved, unsaved stays unsaved. The folder
// picker answers with a folder of the browser's private file system.
test("Undo after Delete keeps a file opened in place as saved or unsaved as it was", async () => {
  const ctx = await newContext()
  try {
    await ctx.addInitScript(() => {
      window.showDirectoryPicker = async () => (await navigator.storage.getDirectory()).getDirectoryHandle("proj", { create: true })
    })
    const A = "@prefix ex: <http://example.org/> .\nex:a ex:b ex:c .\n"
    const { page, errors } = await open(ctx)
    await page.evaluate(async (text) => {
      const root = await (await navigator.storage.getDirectory()).getDirectoryHandle("proj", { create: true })
      for (const name of ["a.ttl", "b.ttl"]) {
        const w = await (await root.getFileHandle(name, { create: true })).createWritable()
        await w.write(text)
        await w.close()
      }
    }, A)
    await page.getByRole("button", { name: "Open Folder in Place" }).click()
    await item(page, "proj/b.ttl").waitFor()
    const isDirty = (p) => page.evaluate((p) => document.querySelector(`.tab[data-path="${p}"]`).classList.contains("dirty"), p)
    // a.ttl saved, b.ttl edited and not saved.
    await openFile(page, "proj/a.ttl")
    await at(page, "ex:a")
    await page.keyboard.type("# saved\n")
    await page.keyboard.press("ControlOrMeta+s")
    await page.locator("#toast", { hasText: "Saved proj/a.ttl to disk" }).waitFor()
    await openFile(page, "proj/b.ttl")
    await at(page, "ex:a")
    await page.keyboard.type("# unsaved\n")
    await page.waitForFunction(() => document.querySelector('.tab[data-path="proj/b.ttl"]')?.classList.contains("dirty"))
    for (const p of ["proj/a.ttl", "proj/b.ttl"]) {
      const was = await text(page, p)
      await item(page, p).click({ button: "right" })
      await page.getByRole("menuitem", { name: "Delete" }).click()
      await item(page, p).waitFor({ state: "detached" })
      await page.locator("#toast").getByRole("button", { name: "Undo" }).click()
      await openFile(page, p)
      assert.equal(await text(page, p), was)
    }
    assert.equal(await isDirty("proj/a.ttl"), false, "a saved file comes back saved")
    assert.equal(await isDirty("proj/b.ttl"), true, "an unsaved file comes back unsaved")
    // Revert reads the disk text back: the saved file keeps its text.
    await openFile(page, "proj/a.ttl")
    await run(page, "file.revert")
    await page.evaluate(() => new Promise((r) => setTimeout(r, 300)))
    assert.equal(await text(page, "proj/a.ttl"), "@prefix ex: <http://example.org/> .\n# saved\nex:a ex:b ex:c .\n")
    assert.deepEqual(errors, [])
  } finally {
    await ctx.close()
  }
})

// An import that ends while Remove All asks changes what it would remove:
// the click on the old count asks again, with the new one.
test("Remove All asks again when an import ends while it asks, counting the new files", async () => {
  const ctx = await newContext()
  try {
    const { page, errors } = await open(ctx)
    await saved(page)
    await keepBoth(page, { "mine.ttl": MINE["mine.ttl"] })
    const total = WORKSPACE.length + 1
    // The import's read waits until the test lets it go.
    await page.evaluate(() => {
      const read = Blob.prototype.arrayBuffer
      window.__go = null
      const gate = new Promise((r) => (window.__go = r))
      Blob.prototype.arrayBuffer = async function () {
        await gate
        return read.call(this)
      }
    })
    await pick(page, { "late.ttl": MINE["more.ttl"] })
    await run(page, "workspace.clear")
    const dialog = page.getByRole("dialog", { name: "Remove all files?" })
    await dialog.waitFor()
    assert.match(await dialog.locator("#confirm-text").textContent(), new RegExp(`^This removes ${total} files\\. 1 of them exists only`))
    await page.evaluate(() => window.__go())
    await item(page, "late.ttl").waitFor()
    await dialog.getByRole("button", { name: `Remove ${total} files` }).click()
    // Asked again: the new file is counted and named.
    await page.locator("#confirm-text", { hasText: new RegExp(`^This removes ${total + 1} files\\. 2 of them exist only`) }).waitFor()
    assert.equal(await item(page, "late.ttl").count(), 1, "nothing removed on the old count")
    assert.deepEqual((await dialog.locator("li").allTextContents()).sort(), ["late.ttl", "mine.ttl"])
    await dialog.getByRole("button", { name: `Remove ${total + 1} files` }).click()
    await page.waitForFunction(() => !document.querySelector("[role=treeitem]"))
    assert.deepEqual(await files(page), [])
    assert.deepEqual(errors, [])
  } finally {
    await ctx.close()
  }
})
