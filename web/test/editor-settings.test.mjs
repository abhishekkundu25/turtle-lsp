// The editor's Settings page (web/app/settings.js) in the installed Google
// Chrome, driven by Playwright: Ctrl+, opens it, search filters, turtle-lsp
// settings change what the server answers, editor settings change the
// editor, settings survive a reload and Reset restores the default.
// Run `npm run web:build` first.
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { chromium } from "playwright-core"
import { listen } from "./static-server.mjs"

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

// Wait until the workspace is written to the browser's storage (the page says so in body[data-saved]).
const saved = (page) => page.locator("body[data-saved='true']").waitFor({ timeout: 10_000 })

async function open() {
  const ctx = await browser.newContext({ viewport: { width: 1440, height: 900 } })
  const page = await ctx.newPage()
  // The first-visit note is tested on its own (editor.test.mjs).
  await page.addInitScript(() => localStorage.setItem("rdf-editor-intro-seen", "1"))
  const errors = []
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()))
  page.on("pageerror", (e) => errors.push(String(e)))
  await page.goto(origin + "/index.html")
  await page.locator("body[data-ready='true']").waitFor({ timeout: 20_000 })
  return { page, errors, close: () => ctx.close() }
}

const idle = (page) => page.locator("body[data-busy='false']").waitFor()
const settingsPage = (page) => page.getByRole("region", { name: "Settings" })
const control = (page, name) => settingsPage(page).getByLabel(name, { exact: true })

// Open Settings with Ctrl+, from inside the editor.
async function openSettings(page) {
  await page.locator(".group .monaco-editor textarea").first().focus()
  await page.keyboard.press("ControlOrMeta+Comma")
  await settingsPage(page).waitFor()
}

// Markers of `p` whose message matches `re`.
const markerCount = (page, p, re) =>
  page.evaluate(
    ([p, src]) => window.monaco.editor.getModelMarkers({ resource: window.monaco.Uri.parse(`file:///work/${p}`) }).filter((m) => new RegExp(src, "i").test(m.message)).length,
    [p, re.source]
  )
const labelsIs = (page, text) => page.locator("#status-labels", { hasText: new RegExp(`^${text}$`) }).waitFor()
const shaclCount = (page) => page.locator("#status-shacl").textContent().then(Number)

test("Ctrl+, opens Settings, the search box filters, Escape closes", async () => {
  const { page, errors, close } = await open()
  try {
    await openSettings(page)
    const search = page.getByRole("searchbox", { name: "Search settings" })
    assert.equal(await search.evaluate((el) => el === document.activeElement), true, "Ctrl+, focuses the search box")
    const all = await settingsPage(page).locator(".stg-item:visible").count()
    assert.equal(all, 19)
    await search.fill("shacl")
    const titles = await settingsPage(page).locator(".stg-item:visible .stg-title b").allTextContents()
    // Reasoning's Diagnostics too: its description names SHACL shapes.
    assert.deepEqual(titles, ["Enabled", "Validate While Typing", "Max Triples", "Diagnostics"])
    assert.equal(await settingsPage(page).locator(".stg-count").textContent(), "4 Settings Found")
    assert.equal(await settingsPage(page).getByRole("heading", { name: "Editor" }).isVisible(), false)
    await search.fill("zzzz")
    await settingsPage(page).getByText("No settings found.").waitFor()
    await search.press("Escape")
    assert.equal(await search.inputValue(), "")
    assert.equal(await settingsPage(page).locator(".stg-item:visible").count(), all)
    await search.press("Escape")
    await settingsPage(page).waitFor({ state: "hidden" })
    // The gear button and the palette open it too.
    await page.getByRole("button", { name: "Settings", exact: true }).click()
    await settingsPage(page).waitFor()
    await page.getByRole("button", { name: "Close Settings" }).click()
    await settingsPage(page).waitFor({ state: "hidden" })
    await page.locator(".group .monaco-editor textarea").first().focus()
    await page.keyboard.press("F1")
    await page.keyboard.type("Preferences: Open Settings")
    await page.keyboard.press("Enter")
    await settingsPage(page).waitFor()
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

// A collection stays on one line only when it fits the line width.
test("Format: Line Width changes what Format Document writes", async () => {
  const { page, errors, close } = await open()
  try {
    const long = `@prefix ex: <https://toolbox.example.org/def/> .\n@prefix id: <https://toolbox.example.org/id/> .\n\nid:alice ex:knows ( id:bob id:carol id:dave id:erin id:frank id:grace id:heidi id:ivan ) .\n`
    const format = () =>
      page.evaluate(async (text) => {
        const ed = window.monaco.editor.getEditors()[0]
        ed.getModel().setValue(text)
        await ed.getAction("editor.action.formatDocument").run()
        return ed.getModel().getValue()
      }, long)
    await openSettings(page)
    await control(page, "Format: Line Width").fill("40")
    const narrow = await format()
    await control(page, "Format: Line Width").fill("120")
    const wide = await format()
    assert.notEqual(narrow, wide)
    assert.ok(narrow.split("\n").filter((l) => !l.startsWith("@prefix")).every((l) => l.length <= 40), narrow)
    assert.ok(wide.split("\n").some((l) => l.includes("id:bob") && l.includes("id:ivan")), wide)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("SHACL: Enabled off removes the violations, on brings them back", async () => {
  const { page, errors, close } = await open()
  try {
    const on = await shaclCount(page)
    assert.ok(on > 0)
    await openSettings(page)
    await control(page, "SHACL: Enabled").uncheck()
    await page.waitForFunction(() => document.getElementById("status-shacl").textContent === "0")
    await control(page, "SHACL: Enabled").check()
    await page.waitForFunction((n) => document.getElementById("status-shacl").textContent === String(n), on)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("Inlay Hints: Labels all shows label hints and the status-bar button follows", async () => {
  const { page, errors, close } = await open()
  try {
    await page.locator('#tree [data-path="data/people.ttl"]').click()
    await idle(page)
    const button = page.locator("#status-labels")
    await labelsIs(page, "Labels: Opaque")
    const HINTS = ".monaco-editor [class*='dyn-rule'], .monaco-editor .inlay-hint, .monaco-editor [class*='inlay']"
    const hints = () => page.locator(HINTS).count()
    const before = await hints()
    await openSettings(page)
    await control(page, "Inlay Hints: Labels").selectOption("all")
    await labelsIs(page, "Labels: All")
    await page.waitForFunction(([sel, n]) => document.querySelectorAll(sel).length > n, [HINTS, before])
    // The button goes back to the other mode, and the select follows.
    await button.click()
    await labelsIs(page, "Labels: Opaque")
    assert.equal(await control(page, "Inlay Hints: Labels").inputValue(), "opaque")
    await control(page, "Inlay Hints: Labels").selectOption("off")
    await button.click()
    await labelsIs(page, "Labels: All")
    await button.click()
    await labelsIs(page, "Labels: Off")
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("an added prefix declares rdfs: everywhere; removing it brings the problem back", async () => {
  const { page, errors, close } = await open()
  try {
    const undeclared = () => markerCount(page, "data/people.ttl", /rdfs/)
    assert.ok((await undeclared()) > 0, "data/people.ttl uses rdfs: without declaring it")
    await openSettings(page)
    await settingsPage(page).getByRole("button", { name: "Add Prefix" }).click()
    await settingsPage(page).getByLabel("Prefix name").fill("rdfs")
    await settingsPage(page).getByLabel("Namespace IRI").fill("http://www.w3.org/2000/01/rdf-schema#")
    await page.waitForFunction(() => {
      const uri = window.monaco.Uri.parse("file:///work/data/people.ttl")
      return !window.monaco.editor.getModelMarkers({ resource: uri }).some((m) => /rdfs/i.test(m.message))
    })
    await settingsPage(page).getByRole("button", { name: "Remove Prefix rdfs" }).click()
    await page.waitForFunction(() => {
      const uri = window.monaco.Uri.parse("file:///work/data/people.ttl")
      return window.monaco.editor.getModelMarkers({ resource: uri }).some((m) => /rdfs/i.test(m.message))
    })
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("Tab Size, Word Wrap, Minimap and Font Size apply to the editor and its models", async () => {
  const { page, errors, close } = await open()
  try {
    const opts = () =>
      page.evaluate(() => {
        const ed = window.monaco.editor.getEditors()[0]
        const O = window.monaco.editor.EditorOption
        return { wrap: ed.getOption(O.wordWrap), minimap: ed.getOption(O.minimap).enabled, font: ed.getOption(O.fontSize), tabs: window.monaco.editor.getModels().map((m) => m.getOptions().tabSize) }
      })
    const start = await opts()
    assert.deepEqual([start.wrap, start.minimap, start.font], ["off", true, 13])
    await openSettings(page)
    await control(page, "Editor: Detect Indentation").uncheck()
    await control(page, "Editor: Tab Size").fill("2")
    await control(page, "Editor: Word Wrap").selectOption("on")
    await control(page, "Minimap: Enabled").uncheck()
    await control(page, "Editor: Font Size").fill("16")
    const now = await opts()
    assert.deepEqual([now.wrap, now.minimap, now.font], ["on", false, 16])
    assert.ok(now.tabs.length > 3 && now.tabs.every((t) => t === 2), JSON.stringify(now.tabs))
    // A file created afterwards gets them too.
    const fresh = await page.evaluate(() => {
      const m = window.monaco.editor.createModel("a\n", "turtle", window.monaco.Uri.parse("inmemory://x.ttl"))
      const o = m.getOptions()
      m.dispose()
      return [o.tabSize, o.insertSpaces]
    })
    assert.deepEqual(fresh, [2, true])
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("settings survive a reload; Reset and Reset All restore the defaults", async () => {
  const { page, errors, close } = await open()
  try {
    await openSettings(page)
    await control(page, "Format: Line Width").fill("60")
    await control(page, "Minimap: Enabled").uncheck()
    await control(page, "Inlay Hints: Labels").selectOption("all")
    assert.equal(await settingsPage(page).locator(".stg-item.modified").count(), 3)
    await saved(page)
    await page.reload()
    await page.locator("body[data-ready='true']").waitFor({ timeout: 20_000 })
    await labelsIs(page, "Labels: All")
    assert.equal(await page.evaluate(() => window.monaco.editor.getEditors()[0].getOption(window.monaco.editor.EditorOption.minimap).enabled), false)
    await openSettings(page)
    assert.equal(await control(page, "Format: Line Width").inputValue(), "60")
    assert.equal(await control(page, "Minimap: Enabled").isChecked(), false)

    await settingsPage(page).getByRole("button", { name: "Reset Format: Line Width" }).click()
    assert.equal(await control(page, "Format: Line Width").inputValue(), "100")
    assert.equal(await settingsPage(page).locator(".stg-item.modified").count(), 2)
    await settingsPage(page).getByRole("button", { name: "Reset All" }).click()
    assert.equal(await settingsPage(page).locator(".stg-item.modified").count(), 0)
    assert.equal(await control(page, "Minimap: Enabled").isChecked(), true)
    assert.equal(await page.evaluate(() => window.monaco.editor.getEditors()[0].getOption(window.monaco.editor.EditorOption.minimap).enabled), true)
    await labelsIs(page, "Labels: Opaque")
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("reasoning is on with TurbOWL's default rules from the first visit: the editor is a showcase", async () => {
  const { page, errors, close } = await open()
  try {
    await openSettings(page)
    assert.equal(await control(page, "Reasoning: Rules").inputValue(), "default")
    assert.equal(await control(page, "Reasoning: Diagnostics").isChecked(), false)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("opening a file from the explorer or Quick Open closes Settings and shows the file", async () => {
  const { page, errors, close } = await open()
  const tree = (p) => page.locator(`[role=treeitem][data-path="${p}"]`)
  const shows = (p) => page.locator(`.tab[aria-selected="true"][data-path="${p}"]`).waitFor({ timeout: 5000 })
  try {
    await openSettings(page)
    await tree("ontology/core.ttl").click()
    await settingsPage(page).waitFor({ state: "hidden", timeout: 5000 })
    await shows("ontology/core.ttl")
    assert.equal(await page.locator(".group .monaco-editor").first().isVisible(), true)
    // Quick Open.
    await openSettings(page)
    await page.keyboard.press("ControlOrMeta+KeyP")
    await page.keyboard.type("people.ttl")
    await page.keyboard.press("Enter")
    await settingsPage(page).waitFor({ state: "hidden", timeout: 5000 })
    await shows("data/people.ttl")
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

// The sample's turtle-lsp.json turns on missing-ontology-title, which
// ontology/core.ttl breaks on purpose.
test("the sample's turtle-lsp.json reaches the server: its lint shows on ontology/core.ttl", async () => {
  const { page, errors, close } = await open()
  try {
    await page.locator('#tree [data-path="turtle-lsp.json"]').waitFor()
    const codes = await page.evaluate(() =>
      window.monaco.editor.getModelMarkers({ resource: window.monaco.Uri.parse("file:///work/ontology/core.ttl") }).map((m) => m.code?.value ?? m.code)
    )
    assert.ok(codes.includes("missing-ontology-title"), JSON.stringify(codes))
    assert.equal(await page.evaluate(() => window.monaco.editor.getModel(window.monaco.Uri.parse("file:///work/turtle-lsp.json")).getLanguageId()), "json")
    assert.equal(await markerCount(page, "turtle-lsp.json", /./), 0)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

// A turtle-lsp.json at the top of the workspace is a settings layer under
// the Settings page, as in VS Code (the file, then the values the user set);
// one in a folder, beside files outside it, is neither settings nor RDF.
test(
  "turtle-lsp.json at the top turns its lint on, saving it off removes it, a bad one warns, and the Settings page wins",
  async () => {
    const { page, errors, close } = await open()
    // The markers of `p` matching `re` number `n` (or, with `n` null, any).
    const markersAre = (p, re, n) =>
      page.waitForFunction(
        ([p, src, n]) => {
          const all = window.monaco.editor.getModelMarkers({ resource: window.monaco.Uri.parse(`file:///work/${p}`) })
          const k = all.filter((m) => new RegExp(src, "i").test(m.message)).length
          return n === null ? k > 0 : k === n
        },
        [p, re.source, n],
        { timeout: 10_000 }
      )
    // Set the text of `p`, shown in the editor; save it with Ctrl+S.
    const edit = async (p, text) => {
      await page.locator(`#tree [data-path="${p}"]`).click()
      await page.evaluate(
        ([p, text]) => window.monaco.editor.getModel(window.monaco.Uri.parse(`file:///work/${p}`)).setValue(text),
        [p, text]
      )
      await idle(page)
    }
    const save = async () => {
      await page.locator(".group .monaco-editor textarea").first().focus()
      await page.keyboard.press("ControlOrMeta+s")
      await idle(page)
    }
    const saveAs = async (p, text) => (await edit(p, text), await save())
    const classes =
      "@prefix ex: <http://example.org/> .\n@prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n" +
      "ex:A a owl:Class . ex:B a owl:Class . ex:C a owl:Class . ex:D a owl:Class .\nex:E a owl:Class ; rdfs:subClassOf ex:Zed .\n"
    const settings = JSON.stringify({ lint: { enable: ["missing-label"], undescribedTerms: false } })
    try {
      // The sample has a turtle-lsp.json: this import replaces it, and the
      // replacement applies at once, with no save.
      await page.locator("#files-input").setInputFiles([
        { name: "classes.ttl", mimeType: "text/plain", buffer: Buffer.from(classes) },
        { name: "turtle-lsp.json", mimeType: "application/json", buffer: Buffer.from(settings) },
        { name: "other.json", mimeType: "application/json", buffer: Buffer.from("{}") },
      ])
      await page.locator("#tree").getByText("turtle-lsp.json", { exact: true }).waitFor()
      assert.equal(await page.locator('#tree [data-path="other.json"]').count(), 0, "other .json files stay out")
      await idle(page)
      await markersAre("classes.ttl", /has no rdfs:label/, 5)
      // The Settings page, untouched, sends no value over the file's: its
      // undescribedTerms false holds, as in VS Code.
      assert.equal(await markerCount(page, "classes.ttl", /not described anywhere/), 0)
      assert.equal(await markerCount(page, "turtle-lsp.json", /./), 0, "the settings file is not checked as RDF")
      // One in a folder: no problems of its own, and its settings are not read.
      const dir = fs.mkdtempSync(path.join(os.tmpdir(), "turtle-web-settings-"))
      fs.mkdirSync(path.join(dir, "sub"))
      fs.writeFileSync(path.join(dir, "sub", "turtle-lsp.json"), JSON.stringify({ lint: { enable: [] } }))
      await page.locator("#folder-input").setInputFiles(path.join(dir, "sub"))
      await page.locator('#tree [data-path="sub/turtle-lsp.json"]').waitFor()
      fs.rmSync(dir, { recursive: true, force: true })
      await idle(page)
      assert.equal(await markerCount(page, "sub/turtle-lsp.json", /./), 0, "a nested settings file is not checked as RDF")
      assert.equal(await markerCount(page, "classes.ttl", /has no rdfs:label/), 5, "a nested settings file is no settings layer")

      // An edit applies once saved.
      await edit("turtle-lsp.json", JSON.stringify({ lint: { enable: [], undescribedTerms: true } }))
      assert.equal(await markerCount(page, "classes.ttl", /has no rdfs:label/), 5, "not before the save")
      await save()
      await markersAre("classes.ttl", /has no rdfs:label/, 0)
      await markersAre("classes.ttl", /not described anywhere/, null)
      // A value set on the Settings page goes over the file's; set back to
      // its default, it is not sent, and the file's holds again.
      await openSettings(page)
      await control(page, "Lint: Undescribed Terms").uncheck()
      await markersAre("classes.ttl", /not described anywhere/, 0)
      await control(page, "Lint: Undescribed Terms").check()
      await markersAre("classes.ttl", /not described anywhere/, null)
      await page.keyboard.press("Escape")
      // Format Document and Fix All leave the settings file as it is.
      const text = () => page.evaluate(() => window.monaco.editor.getModel(window.monaco.Uri.parse("file:///work/turtle-lsp.json")).getValue())
      const before = await text()
      await page.evaluate(() => window.monaco.editor.getEditors()[0].getAction("editor.action.formatDocument").run())
      await page.evaluate(() => {
        const ed = window.monaco.editor.getEditors()[0]
        ed.focus()
        ed.trigger("test", "rdf.fixAll", {})
      })
      await page.locator("#toast", { hasText: /fix/i }).waitFor()
      assert.equal(await text(), before)

      // A bad file warns, and its settings are ignored.
      await saveAs("turtle-lsp.json", settings)
      await markersAre("classes.ttl", /has no rdfs:label/, 5)
      await saveAs("turtle-lsp.json", "{ not json")
      await page.locator("#toast", { hasText: /turtle-lsp\.json.*its settings are ignored/ }).waitFor({ timeout: 10_000 })
      await markersAre("classes.ttl", /has no rdfs:label/, 0)
      assert.deepEqual(errors, [])
    } finally {
      await close()
    }
  }
)

// A problem's code links to its page: in the marker (Monaco's hover shows it
// as a link) and in the Problems panel, where a click opens it in a new tab.
test("a problem's code is a link to the code's page, in the marker and in Problems", async () => {
  const { page, errors, close } = await open()
  try {
    const core = "file:///work/ontology/core.ttl"
    const targets = await page.evaluate(
      (u) =>
        window.monaco.editor
          .getModelMarkers({ resource: window.monaco.Uri.parse(u) })
          .filter((m) => (m.code?.value ?? m.code) === "missing-ontology-title")
          .map((m) => m.code?.target?.toString()),
      core
    )
    assert.equal(targets.length, 1, JSON.stringify(targets))
    assert.match(targets[0] ?? "", /^https:\/\/.+\/codes\/missing-ontology-title\/$/)
    const link = page.locator("#problems .problem a", { hasText: /^missing-ontology-title$/ })
    assert.equal(await link.getAttribute("href"), targets[0])
    assert.equal(await link.getAttribute("target"), "_blank")
    assert.match(await link.getAttribute("rel"), /\bnoopener\b/)
    // The page opens in a new tab (answered here: no test reaches the network).
    await page.context().route(targets[0], (r) => r.fulfill({ status: 200, contentType: "text/html", body: "<title>code</title>" }))
    const popup = page.context().waitForEvent("page")
    await link.click()
    assert.equal((await popup).url(), targets[0])
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

// Save All applies an edited turtle-lsp.json, as Ctrl+S does: it is kept only
// in this browser, so it is never unsaved on disk. Vim's :wa runs the same
// Save All (vim.js).
test("Save All applies an edited turtle-lsp.json kept in this browser, and says so", async () => {
  const { page, errors, close } = await open()
  try {
    const titled = () =>
      page.evaluate(() =>
        window.monaco.editor
          .getModelMarkers({ resource: window.monaco.Uri.parse("file:///work/ontology/core.ttl") })
          .some((m) => (m.code?.value ?? m.code) === "missing-ontology-title")
      )
    await idle(page)
    assert.equal(await titled(), true, "the sample's lint is on")
    await page.evaluate(() => window.monaco.editor.getModel(window.monaco.Uri.parse("file:///work/turtle-lsp.json")).setValue(JSON.stringify({ lint: { enable: [] } })))
    await idle(page)
    assert.equal(await titled(), true, "not before the save")
    await page.evaluate(() => {
      const ed = window.monaco.editor.getEditors()[0]
      ed.focus()
      ed.trigger("test", "file.saveAll", {})
    })
    await page.locator("#toast", { hasText: /^Applied turtle-lsp\.json$/ }).waitFor()
    await page.waitForFunction(
      () =>
        !window.monaco.editor
          .getModelMarkers({ resource: window.monaco.Uri.parse("file:///work/ontology/core.ttl") })
          .some((m) => (m.code?.value ?? m.code) === "missing-ontology-title"),
      null,
      { timeout: 10_000 }
    )
    // Applied once: a second Save All has nothing to do.
    await page.evaluate(() => window.monaco.editor.getEditors()[0].trigger("test", "file.saveAll", {}))
    await page.locator("#toast", { hasText: /^No unsaved changes$/ }).waitFor()
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

// A project imported as a folder, in place of the sample: every file is in
// that folder, so its turtle-lsp.json is the project's, as in VS Code when
// the folder is opened.
test("a folder imported in place of the sample brings its turtle-lsp.json: the settings apply", async () => {
  const { page, errors, close } = await open()
  const labels = (n) =>
    page.waitForFunction(
      (n) => window.monaco.editor.getModelMarkers({ resource: window.monaco.Uri.parse("file:///work/proj/classes.ttl") }).filter((m) => /has no rdfs:label/.test(m.message)).length === n,
      n,
      { timeout: 10_000 }
    )
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "turtle-web-project-"))
  try {
    fs.mkdirSync(path.join(dir, "proj"))
    fs.writeFileSync(path.join(dir, "proj", "classes.ttl"), "@prefix ex: <http://example.org/> .\n@prefix owl: <http://www.w3.org/2002/07/owl#> .\nex:A a owl:Class . ex:B a owl:Class .\n")
    fs.writeFileSync(path.join(dir, "proj", "turtle-lsp.json"), JSON.stringify({ lint: { enable: ["missing-label"] } }))
    await page.locator("#folder-input").setInputFiles(path.join(dir, "proj"))
    const notice = page.locator("#toast", { hasText: "Replace the sample with your files?" })
    await notice.waitFor()
    // Beside the sample, the folder is not the workspace: its file is inert.
    await page.locator('#tree [data-path="proj/classes.ttl"]').waitFor()
    await idle(page)
    assert.equal(await markerCount(page, "proj/classes.ttl", /has no rdfs:label/), 0)
    await notice.getByRole("button", { name: "Replace" }).click()
    await labels(2)
    assert.equal(await markerCount(page, "proj/turtle-lsp.json", /./), 0)
    assert.deepEqual(errors, [])
  } finally {
    fs.rmSync(dir, { recursive: true, force: true })
    await close()
  }
})
