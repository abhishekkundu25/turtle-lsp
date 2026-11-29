// The toolbox page in a real browser: the installed Google Chrome, driven by
// Playwright, with the page served from web/app by a static server on a free
// port. Run `npm run web:build` first.
import { test, before, after } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { chromium, webkit, firefox } from "playwright-core"
import { listen, APP } from "./static-server.mjs"
import { createEngine } from "../app/engine.js"
import { SETS } from "../app/samples.js"

// BROWSER=webkit or BROWSER=firefox runs these in Playwright's builds of
// those browsers; the default is the installed Google Chrome.
const BROWSER = process.env.BROWSER ?? "chrome"
const launch = () => (BROWSER === "chrome" ? chromium.launch({ channel: "chrome", headless: true }) : { webkit, firefox }[BROWSER].launch({ headless: true }))

let server, origin, browser
before(async () => {
  server = await listen()
  origin = server.origin
  browser = await launch()
})
after(async () => {
  await browser?.close()
  await server?.close()
})

// A fresh page on the toolbox, ready (the first analysis shown), recording
// console errors and requests to anywhere but the page's own server.
async function open({ width = 1280, height = 900 } = {}) {
  const ctx = await browser.newContext({ viewport: { width, height } })
  const page = await ctx.newPage()
  const errors = []
  const foreign = []
  page.on("console", (m) => m.type() === "error" && errors.push(m.text()))
  page.on("pageerror", (e) => errors.push(String(e)))
  page.on("request", (r) => !r.url().startsWith(origin) && !r.url().startsWith("data:") && foreign.push(r.url()))
  await page.goto(origin + "/toolbox.html")
  await page.locator("body[data-ready='true']").waitFor({ timeout: 15_000 })
  return { page, errors, foreign, close: () => ctx.close() }
}

const tab = (page, name) => page.getByRole("tab", { name: new RegExp(`^${name}`) })
const count = async (page, name) => Number((await tab(page, name).locator(".count").textContent()).replace(/\D/g, "") || 0)
// Wait until the page has applied the analysis of the latest input.
const settled = (page) => page.locator("body[data-busy='false']").waitFor({ timeout: 10_000 })
const editor = (page) => page.getByRole("textbox", { name: "File text" })
const chooseFile = (page, name) => page.getByRole("button", { name, exact: true }).click()

test("the page opens on the sample input, analysed, with nothing loaded from elsewhere", async () => {
  const { page, errors, foreign, close } = await open()
  try {
    for (const name of ["Format", "Validate", "SHACL", "SPARQL"]) await tab(page, name).waitFor()
    assert.ok((await count(page, "Validate")) > 0)
    assert.equal(await count(page, "SHACL"), 2)
    assert.ok((await count(page, "Format")) > 0)
    assert.match(await page.locator("footer").textContent(), /turtle-lsp \d+\.\d+\.\d+/)
    assert.deepEqual(errors, [])
    assert.deepEqual(foreign, [])
  } finally {
    await close()
  }
})

test("validate lists problems with fixes, and one fix removes its problem", async () => {
  const { page, errors, close } = await open()
  try {
    await tab(page, "Validate").click()
    const before = await count(page, "Validate")
    await page.getByRole("button", { name: "Change to 'rdfs:label'" }).click()
    await settled(page)
    assert.equal(await count(page, "Validate"), before - 1)
    await chooseFile(page, "ontology.ttl")
    assert.match(await editor(page).inputValue(), /rdfs:label "Person"/)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("apply all fixes every fixable problem in every file", async () => {
  const { page, close } = await open()
  try {
    await tab(page, "Validate").click()
    await page.getByRole("button", { name: /^Apply all \d+ fixes$/ }).click()
    await settled(page)
    assert.equal(await page.getByRole("button", { name: /^Apply all/ }).count(), 0)
    await chooseFile(page, "data.ttl")
    assert.match(await editor(page).inputValue(), /@prefix rdfs: /)
  } finally {
    await close()
  }
})

test("apply all fixes on the SPARQL side uses the RDF files' terms", async () => {
  const { page, errors, close } = await open()
  try {
    await chooseFile(page, "people.rq")
    await editor(page).fill((await editor(page).inputValue()).replace("a ex:Person", "a ex:Persn"))
    await settled(page)
    await tab(page, "SPARQL").click()
    await page.getByText("Did you mean 'ex:Person'?").waitFor()
    await page.getByRole("button", { name: /^Apply all \d+ fixes$/ }).click()
    await settled(page)
    assert.match(await editor(page).inputValue(), /\?p a ex:Person ;/)
    assert.match(await editor(page).inputValue(), /^PREFIX foaf: /m)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("clicking a problem shows its file and line in the input", async () => {
  const { page, close } = await open()
  try {
    await tab(page, "Validate").click()
    await page.locator(".problem", { hasText: "rdfs:labl" }).getByRole("button", { name: /ontology\.ttl:\d+/ }).click()
    assert.match(await editor(page).inputValue(), /rdfs:labl/)
    const line = await page.locator(".line.current").textContent()
    assert.match(line, /rdfs:labl/)
  } finally {
    await close()
  }
})

test("format shows the diff with its guarantee, and applying it updates the input", async () => {
  const { page, close } = await open()
  try {
    await tab(page, "Format").click()
    await chooseFile(page, "data.ttl")
    await page.getByText("Same graph").waitFor()
    assert.ok((await page.locator(".diff .add").count()) > 0)
    const before = await count(page, "Format")
    await page.getByRole("button", { name: "Apply formatting" }).click()
    await settled(page)
    assert.equal(await count(page, "Format"), before - 1)
    assert.match(await editor(page).inputValue(), /^id:acme a ex:Organisation ;\n {4}rdfs:label "ACME" \.$/m)
    await page.getByText("Already formatted").waitFor()
  } finally {
    await close()
  }
})

test("typing updates every tool; a syntax error stops formatting and says why", async () => {
  const { page, close } = await open()
  try {
    await chooseFile(page, "data.ttl")
    const before = await count(page, "Validate")
    await editor(page).press("ControlOrMeta+End")
    await editor(page).pressSequentially("\nid:x ex:name .\n")
    await settled(page)
    assert.ok((await count(page, "Validate")) > before)
    await tab(page, "Format").click()
    await page.getByText(/not formatted.*syntax error/i).waitFor()
  } finally {
    await close()
  }
})

test("the SHACL tab follows the shapes in the input", async () => {
  const { page, close } = await open()
  try {
    await tab(page, "SHACL").click()
    await page.getByText("Every person needs a name").first().waitFor()
    await page.getByRole("combobox", { name: "Sample input" }).selectOption("queries")
    await settled(page)
    assert.equal(await tab(page, "SHACL").count(), 0)
  } finally {
    await close()
  }
})

test("SPARQL shows the query's problems and fixes, and its formatted text", async () => {
  const { page, close } = await open()
  try {
    await tab(page, "SPARQL").click()
    await page.getByText("Not formatted: the query has 1 error; fix it first").waitFor()
    await page.getByRole("button", { name: /^Add PREFIX foaf: / }).first().click()
    await settled(page)
    await chooseFile(page, "people.rq")
    assert.match(await editor(page).inputValue(), /^PREFIX foaf: <http:\/\/xmlns\.com\/foaf\/0\.1\/>$/m)
    await page.getByText("Same SPARQL algebra").waitFor()
    assert.ok((await page.locator(".diff .add").count()) > 0)
  } finally {
    await close()
  }
})

test("pasted text and opened files join the input", async () => {
  const { page, close } = await open()
  try {
    await page.getByRole("button", { name: "Paste" }).click()
    await page.getByRole("textbox", { name: "Pasted text" }).fill("@prefix ex: <https://e.org/> .\nex:a ex:b ex:c .\n")
    await page.getByRole("button", { name: "Add to input" }).click()
    await settled(page)
    await page.getByRole("button", { name: "pasted.ttl", exact: true }).waitFor()
    await page.getByRole("button", { name: "Paste", exact: true }).click()
    await page.getByRole("textbox", { name: "Pasted text" }).fill('{\n  "@context": { "ex": "https://e.org/" },\n  "@id": "ex:a"\n}\n')
    await page.getByRole("button", { name: "Add to input" }).click()
    await settled(page)
    await page.getByRole("button", { name: "pasted.jsonld", exact: true }).waitFor()
    await page.locator("input[type=file]").first().setInputFiles({
      name: "extra.rq",
      mimeType: "application/sparql-query",
      buffer: Buffer.from("SELECT * WHERE { ?s ?p ?o }\n"),
    })
    await settled(page)
    await page.getByRole("button", { name: "extra.rq", exact: true }).waitFor()
  } finally {
    await close()
  }
})

test("a chosen file that is not UTF-8 is not added, and the notice names it", async () => {
  const { page, errors, close } = await open()
  try {
    await page.locator("input[type=file]").first().setInputFiles([
      { name: "latin1.ttl", mimeType: "text/plain", buffer: Buffer.concat([Buffer.from('@prefix ex: <https://e.org/> .\nex:a ex:b "caf'), Buffer.from([0xe9]), Buffer.from('" .\n')]) },
      { name: "fine.ttl", mimeType: "text/plain", buffer: Buffer.from("@prefix ex: <https://e.org/> .\nex:c ex:d ex:e .\n") },
    ])
    await settled(page)
    await page.getByRole("button", { name: "fine.ttl", exact: true }).waitFor()
    await page.getByText("latin1.ttl not read: not valid UTF-8 (first bad byte at offset 45)").waitFor()
    assert.equal(await page.getByRole("button", { name: "latin1.ttl", exact: true }).count(), 0)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("an opened folder adds its RDF and SPARQL files, subfolders included, and skips the rest", async () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "turtle-web-folder-"))
  const { page, errors, close } = await open()
  try {
    fs.mkdirSync(path.join(dir, "shapes"))
    fs.writeFileSync(path.join(dir, "people.ttl"), "@prefix ex: <https://e.org/> .\nex:a ex:b ex:c .\n")
    fs.writeFileSync(path.join(dir, "shapes", "people.ttl"), "@prefix ex: <https://e.org/> .\nex:s ex:p ex:o .\n")
    fs.writeFileSync(path.join(dir, "ask.rq"), "ASK { ?s ?p ?o }\n")
    fs.writeFileSync(path.join(dir, "onto.owl"), '<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"/>\n')
    fs.writeFileSync(path.join(dir, "notes.md"), "# not RDF\n")
    await page.getByRole("button", { name: "Open folder" }).click()
    await page.locator("#folder-picker").setInputFiles(dir)
    await settled(page)
    for (const name of ["people.ttl", "shapes/people.ttl", "ask.rq", "onto.owl"]) {
      await page.getByRole("button", { name, exact: true }).waitFor()
    }
    assert.equal(await page.getByRole("button", { name: "notes.md", exact: true }).count(), 0)
    await page.getByText("1 file skipped").waitFor()
    assert.deepEqual(errors, [])
  } finally {
    await close()
    fs.rmSync(dir, { recursive: true, force: true })
  }
})

test("on a phone the panes stack and nothing scrolls sideways", async () => {
  const { page, errors, close } = await open({ width: 390, height: 844 })
  try {
    const sideways = await page.evaluate(() => document.scrollingElement.scrollWidth - window.innerWidth)
    assert.ok(sideways <= 0, `${sideways}px of horizontal scroll`)
    const [input, tool] = await Promise.all([page.locator(".pane.input").boundingBox(), page.locator(".pane.tool").boundingBox()])
    assert.ok(tool.y >= input.y + input.height - 1, "the tool pane is below the input")
    for (const name of ["Format", "Validate", "SHACL", "SPARQL"]) assert.ok(await tab(page, name).isVisible())
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("the front page is the editor; on a phone it offers the toolbox in a card, unless ?editor; editor.html leads to the front page", async () => {
  const at = async ({ width, height }, url, act) => {
    const ctx = await browser.newContext({ viewport: { width, height } })
    const page = await ctx.newPage()
    const errors = []
    page.on("pageerror", (e) => errors.push(String(e)))
    await page.goto(origin + url)
    await page.waitForLoadState("domcontentloaded")
    await page.waitForFunction(() => document.title !== "")
    const card = page.getByRole("dialog", { name: "On a phone, try the Toolbox" })
    const where = { path: new URL(page.url()).pathname, title: await page.title(), card: await card.isVisible() }
    await act?.(page, card)
    assert.deepEqual(errors, [])
    await ctx.close()
    return where
  }
  const desktop = { width: 1280, height: 900 }
  const phone = { width: 390, height: 800 }
  assert.deepEqual(await at(desktop, "/"), { path: "/", title: "RDF Editor", card: false })
  // A phone stays on the Editor's page, with the card over it: the Toolbox first, then the Editor.
  assert.deepEqual(
    await at(phone, "/", async (page, card) => {
      const links = card.locator("a, button")
      assert.deepEqual(await links.allTextContents(), ["Open the Toolbox", "Use the Editor"])
      assert.equal(await page.evaluate(() => document.activeElement?.textContent), "Open the Toolbox")
      // The Editor's first-visit dialog waits behind the card, and comes after it.
      const intro = page.getByRole("dialog", { name: "Private by design" })
      await page.locator("body[data-ready='true']").waitFor({ timeout: 20_000 })
      assert.equal(await intro.isVisible(), false)
      await card.getByRole("button", { name: "Use the Editor" }).click()
      assert.equal(await card.isVisible(), false)
      await intro.waitFor()
      assert.equal(await page.evaluate(() => document.activeElement?.textContent), "Start editing")
    }),
    { path: "/", title: "RDF Editor", card: true },
  )
  assert.deepEqual(
    await at(phone, "/", async (page, card) => {
      await card.getByRole("link", { name: "Open the Toolbox" }).click()
      await page.waitForURL(/\/toolbox\.html$/)
    }),
    { path: "/", title: "RDF Editor", card: true },
  )
  assert.deepEqual(await at(phone, "/?editor"), { path: "/", title: "RDF Editor", card: false })
  assert.deepEqual(await at(desktop, "/editor.html"), { path: "/", title: "RDF Editor", card: false })
  // The toolbox links to the editor so that a phone gets there too.
  const ctx = await browser.newContext({ viewport: phone })
  const page = await ctx.newPage()
  await page.goto(origin + "/toolbox.html")
  assert.equal(await page.getByRole("link", { name: "Open the editor" }).getAttribute("href"), "./?editor")
  await ctx.close()
})

// ---- the sample and the user's files ------------------------------------------------

const chips = (page) => page.locator("#files .fchip .nm").allTextContents()
const toast = (page) => page.getByRole("status").filter({ has: page.getByRole("button", { name: "Undo", exact: true }) })
const pasteFile = async (page, text) => {
  await page.getByRole("button", { name: "Paste", exact: true }).click()
  await page.getByRole("textbox", { name: "Pasted text" }).fill(text)
  await page.getByRole("button", { name: "Add to input" }).click()
}
const toolbarUndo = (page) => page.locator(".intools").getByRole("button", { name: "Undo", exact: true })
const STARTER = ["ontology.ttl", "shapes.ttl", "data.ttl", "people.rq"]

test("Remove sample files and Remove all leave an empty input that says how to add files; Undo or the sample brings them back", async () => {
  const { page, errors, close } = await open()
  try {
    assert.deepEqual(await chips(page), STARTER)
    await page.getByRole("button", { name: "Remove sample files" }).click()
    assert.deepEqual(await chips(page), [])
    await page.getByText("The input is empty", { exact: true }).waitFor()
    assert.equal(await editor(page).isVisible(), false)
    assert.equal(await page.getByRole("button", { name: "Remove all" }).count(), 0)
    // The focus is on the way out of the empty state.
    assert.equal(await page.evaluate(() => document.activeElement?.textContent), "Load the sample")
    await toast(page).getByText("Removed 4 sample files.").waitFor()
    await toast(page).getByRole("button", { name: "Undo", exact: true }).click()
    assert.deepEqual(await chips(page), STARTER)
    assert.equal(await toast(page).isVisible(), false)
    await settled(page)
    await page.getByRole("button", { name: "Remove all" }).click()
    assert.deepEqual(await chips(page), [])
    await settled(page)
    await tab(page, "Validate").click()
    await page.locator("#tool").getByText("The input is empty. Add files to it, or load the sample.").waitFor()
    await page.getByRole("button", { name: "Load the sample" }).click()
    assert.deepEqual(await chips(page), STARTER)
    await settled(page)
    assert.ok((await count(page, "Validate")) > 0)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("the user's files replace the untouched sample, and Undo puts the sample back beside them", async () => {
  const { page, errors, close } = await open()
  try {
    await pasteFile(page, "@prefix ex: <https://e.org/> .\nex:a ex:b ex:c .\n")
    assert.deepEqual(await chips(page), ["pasted.ttl"])
    await toast(page).getByText("Your file replaced the sample.").waitFor()
    await toast(page).getByRole("button", { name: "Undo", exact: true }).click()
    assert.deepEqual(await chips(page), [...STARTER, "pasted.ttl"])
    // Now the input is not only the sample: an opened file joins it.
    await page.locator("#picker").setInputFiles({ name: "extra.rq", mimeType: "application/sparql-query", buffer: Buffer.from("ASK { ?s ?p ?o }\n") })
    await page.getByRole("button", { name: "extra.rq", exact: true }).waitFor()
    assert.deepEqual(await chips(page), [...STARTER, "pasted.ttl", "extra.rq"])
    // The toolbar's Undo takes the same step back, and Escape dismisses the notice.
    await page.getByRole("button", { name: "Remove sample files" }).click()
    assert.deepEqual(await chips(page), ["pasted.ttl", "extra.rq"])
    await toast(page).getByRole("button", { name: "Undo", exact: true }).focus()
    await page.keyboard.press("Escape")
    assert.equal(await toast(page).count(), 0)
    await toolbarUndo(page).click()
    assert.deepEqual(await chips(page), [...STARTER, "pasted.ttl", "extra.rq"])
    await settled(page)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("an edited sample file is the user's: it is kept when files are added and when the sample files are removed", async () => {
  const { page, errors, close } = await open()
  try {
    await chooseFile(page, "data.ttl")
    await editor(page).press("ControlOrMeta+End")
    await editor(page).pressSequentially("\n# mine\n")
    await pasteFile(page, "@prefix ex: <https://e.org/> .\nex:a ex:b ex:c .\n")
    assert.deepEqual(await chips(page), [...STARTER, "pasted.ttl"])
    await page.getByRole("button", { name: "Remove sample files" }).click()
    assert.deepEqual(await chips(page), ["data.ttl", "pasted.ttl"])
    await chooseFile(page, "data.ttl")
    assert.match(await editor(page).inputValue(), /# mine\n$/)
    // A fix makes a sample file the user's too.
    await toolbarUndo(page).click()
    await settled(page)
    await tab(page, "Validate").click()
    await page.getByRole("button", { name: "Change to 'rdfs:label'" }).click()
    await page.getByRole("button", { name: "Remove sample files" }).click()
    assert.deepEqual(await chips(page), ["ontology.ttl", "data.ttl", "pasted.ttl"])
    await settled(page)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

// ---- running a query ------------------------------------------------------------------

const runButton = (page) => page.getByRole("button", { name: "Run", exact: true })
const answer = (page) => page.locator("#run-out")
const runStatus = (page) => page.locator("#run-status")
// The toolbox on the "All formats" sample, its SPARQL tab showing `query`.
async function openOnQuery(query, options) {
  const opened = await open(options)
  const { page } = opened
  await page.getByRole("combobox", { name: "Sample input" }).selectOption("all")
  await settled(page)
  await tab(page, "SPARQL").click()
  await chooseFile(page, query)
  return opened
}

test("Run shows a SELECT as a table with its row count, an ASK as yes or no, a CONSTRUCT and a DESCRIBE as Turtle", async () => {
  const { page, errors, close } = await openOnQuery("people.rq")
  try {
    await runButton(page).click()
    await answer(page).locator("table").waitFor()
    assert.deepEqual(await answer(page).locator("th").allTextContents(), ["?name"])
    assert.equal(await answer(page).locator("tbody tr").count(), 7)
    assert.match(await runStatus(page).textContent(), /^7 rows · \d+ ms$/)
    assert.ok((await answer(page).locator("td").allTextContents()).includes('"Alice"'))
    await chooseFile(page, "anyone-idle.rq")
    // Another query has no answer yet.
    await answer(page).getByText(/^Run the query to see its answer here/).waitFor()
    await runButton(page).click()
    await answer(page).getByText("Yes", { exact: true }).waitFor()
    await chooseFile(page, "org-chart.rq")
    await runButton(page).click()
    await answer(page).getByLabel("Constructed graph (Turtle)").waitFor()
    assert.match(await answer(page).textContent(), /^id:acme ex:employs id:alice , id:dave \.$/m)
    assert.match(await runStatus(page).textContent(), /^3 triples/)
    await chooseFile(page, "alice.sparql")
    await runButton(page).click()
    await answer(page).getByLabel("Constructed graph (Turtle)").waitFor()
    assert.match(await answer(page).textContent(), /ex:name "Alice"/)
    // Back on the first query, its answer is still there.
    await chooseFile(page, "people.rq")
    await answer(page).locator("table").waitFor()
    // A long answer: the table says it shows the first rows only.
    await editor(page).fill("SELECT * WHERE { ?a ?b ?c . ?d ?e ?f }")
    await runButton(page).click()
    await runStatus(page).getByText(/^first 1,000 of [\d,]+ rows shown · \d+ ms$/).waitFor()
    assert.equal(await answer(page).locator("tbody tr").count(), 1000)
    // With Inferred on, a note says what reasoning added.
    await page.getByRole("combobox", { name: "Inferred" }).selectOption("default")
    await page.getByText("The Inferred choice changed since this ran.", { exact: false }).waitFor()
    await runButton(page).click()
    await page.getByText(/^Includes \d+ inferred triples \(TurbOWL, default rules\)$/).waitFor()
    assert.equal(await page.locator("#run-stale").isVisible(), false)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("a syntax error in the query shows its message and its line in the input", async () => {
  const { page, errors, close } = await open()
  try {
    await tab(page, "SPARQL").click()
    await chooseFile(page, "data.ttl")
    await runButton(page).click()
    await answer(page).getByText("Undeclared prefix 'foaf:'").waitFor()
    assert.match(await runStatus(page).textContent(), /^error · \d+ ms$/)
    // The query is in the editor, its line marked.
    assert.match(await editor(page).inputValue(), /foaf:knows/)
    assert.match(await page.locator(".line.current").textContent(), /\?p foaf:knows \?friend/)
    await answer(page).getByRole("button", { name: "people.rq:9:6" }).click()
    assert.equal(await page.evaluate(() => document.activeElement?.id), "editor")
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("an update says it is checked and formatted, not run", async () => {
  const { page, close } = await open()
  try {
    await page.getByRole("combobox", { name: "Sample input" }).selectOption("queries")
    await settled(page)
    await tab(page, "SPARQL").click()
    await chooseFile(page, "add-carol.ru")
    await page.getByText("add-carol.ru is a SPARQL update: the Toolbox checks and formats updates, but does not run them.").waitFor()
    assert.equal(await runButton(page).count(), 0)
    await chooseFile(page, "people.rq")
    await runButton(page).waitFor()
  } finally {
    await close()
  }
})

test("a removed query takes its answer with it: the file Undo puts back, or a new file of that name, has none", async () => {
  const { page, errors, close } = await open()
  try {
    const openAsk = async () => {
      await page.locator("#picker").setInputFiles({ name: "people.rq", mimeType: "application/sparql-query", buffer: Buffer.from("ASK { ?s ?p ?o }\n") })
      await page.waitForFunction(() => document.querySelector("#editor").value === "ASK { ?s ?p ?o }\n")
    }
    const noAnswer = async (why) => {
      await answer(page).getByText(/^Run the query to see its answer here/).waitFor({ timeout: 5_000 })
      assert.equal(await page.locator("#run-stale").isVisible(), false, why)
      assert.equal(await page.getByRole("button", { name: "Copy answer" }).isDisabled(), true, why)
      assert.equal(await page.getByRole("button", { name: "Download answer" }).isDisabled(), true, why)
    }
    const runAsk = async () => {
      await runButton(page).click()
      await answer(page).getByText("Yes", { exact: true }).waitFor()
    }
    // An edited sample file is the user's, so an opened file joins the input.
    await chooseFile(page, "data.ttl")
    await editor(page).press("ControlOrMeta+End")
    await editor(page).pressSequentially("\n# mine\n")
    await tab(page, "SPARQL").click()
    await chooseFile(page, "people.rq")
    await runButton(page).click()
    await answer(page).locator(".run-error").waitFor()
    // Its chip's ×, then a new file of the same name.
    await page.getByRole("button", { name: "Remove people.rq" }).click()
    await openAsk()
    assert.deepEqual(await chips(page), ["ontology.ttl", "shapes.ttl", "data.ttl", "people.rq"])
    await noAnswer("a new file after ×")
    // Remove all, then Undo.
    await runAsk()
    await page.getByRole("button", { name: "Remove all" }).click()
    await toast(page).getByRole("button", { name: "Undo", exact: true }).click()
    await chooseFile(page, "people.rq")
    await noAnswer("the file Undo put back")
    // Remove all, then a new file of the same name.
    await runAsk()
    await page.getByRole("button", { name: "Remove all" }).click()
    await openAsk()
    assert.deepEqual(await chips(page), ["people.rq"])
    await noAnswer("a new file after Remove all")
    // A file that replaces the untouched sample.
    await page.getByRole("combobox", { name: "Sample input" }).selectOption("starter")
    await settled(page)
    await chooseFile(page, "people.rq")
    await runButton(page).click()
    await answer(page).locator(".run-error").waitFor()
    await openAsk()
    assert.deepEqual(await chips(page), ["people.rq"])
    await noAnswer("a new file that replaced the sample")
    await settled(page)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

test("Ctrl/Cmd+Enter runs the query, from the SPARQL tab or from the query in the editor; an edit marks the answer stale and keeps it", async () => {
  const { page, errors, close } = await openOnQuery("people.rq")
  try {
    await editor(page).focus()
    await page.keyboard.press("ControlOrMeta+Enter")
    await answer(page).locator("table").waitFor()
    await editor(page).press("ControlOrMeta+End")
    await editor(page).pressSequentially("\n# changed")
    await page.getByText("The input changed since this ran. Run the query again to update the answer.").waitFor()
    assert.equal(await answer(page).locator("tbody tr").count(), 7, "the answer is kept")
    assert.match(await answer(page).getAttribute("class"), /\bstale\b/)
    // From another tab, with the query in the editor.
    await tab(page, "Validate").click()
    await editor(page).focus()
    await page.keyboard.press("ControlOrMeta+Enter")
    assert.equal(await tab(page, "SPARQL").getAttribute("aria-selected"), "true")
    await page.locator("#run-stale").waitFor({ state: "hidden" })
    // A Turtle file in the editor on another tab: the keys do nothing there.
    await tab(page, "Validate").click()
    await chooseFile(page, "core.ttl")
    await editor(page).focus()
    await page.keyboard.press("ControlOrMeta+Enter")
    assert.equal(await tab(page, "Validate").getAttribute("aria-selected"), "true")
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})

// A query that runs until its time limit: a product of every triple, five times.
const SLOW = "SELECT (COUNT(*) AS ?n) WHERE { ?a ?b ?c . ?d ?e ?f . ?g ?h ?i . ?j ?k ?l . ?m ?n2 ?o }"

test("opening the toolbox fetches the engine once; Cancel stops a slow query, the time limit stops one, and the next run answers", async () => {
  let fetched = 0
  const counting = (req) => new URL(req.url, "http://x").pathname === "/engine.wasm" && fetched++
  server.server.on("request", counting)
  const { page, errors, close } = await openOnQuery("people.rq")
  try {
    await settled(page)
    assert.equal(fetched, 1, "the page's engine")
    await editor(page).fill(SLOW)
    await settled(page)
    assert.equal(fetched, 1, "no query worker before the first Run")
    await runButton(page).click()
    const cancel = page.getByRole("button", { name: "Cancel", exact: true })
    await cancel.waitFor()
    assert.equal(await runStatus(page).textContent(), "Running…")
    // Long enough for the engine to have the query.
    await page.waitForTimeout(500)
    await cancel.focus()
    await page.keyboard.press("Enter")
    await answer(page).getByText("Cancelled.", { exact: true }).waitFor({ timeout: 3_000 })
    assert.equal(await page.evaluate(() => document.activeElement?.id), "run-btn", "the button keeps the focus")
    // The time limit, 30 seconds and a grace: a grace of -29.5 s ends it at 0.5 s.
    await page.evaluate(async () => ((await import("/query-run.js")).watchdog.graceMs = -29_500))
    await runButton(page).click()
    await answer(page).getByText("Stopped: the query ran past its time limit of 30 seconds.", { exact: true }).waitFor({ timeout: 10_000 })
    assert.equal(await runStatus(page).textContent(), "stopped")
    await editor(page).fill("ASK { ?s ?p ?o }")
    await runButton(page).click()
    await answer(page).getByText("Yes", { exact: true }).waitFor({ timeout: 10_000 })
    // One engine for the page, and one for each query worker: the first, and
    // one after the Cancel and one after the stop, as each ends its worker.
    assert.equal(fetched, 4)
    assert.deepEqual(errors, [])
  } finally {
    server.server.off("request", counting)
    await close()
  }
})

test("Copy and the Download menu give the engine's export of the answer, which is turtle-lsp query's output", async () => {
  const { page, errors, close } = await openOnQuery("people.rq")
  try {
    // Only Chrome lets a test read the clipboard.
    if (BROWSER === "chrome") await page.context().grantPermissions(["clipboard-read", "clipboard-write"], { origin })
    const engine = await createEngine(fs.readFileSync(path.join(APP, "engine.wasm")))
    const files = await page.evaluate(() => [...document.querySelectorAll("#files .nm")].map((b) => b.textContent))
    const texts = Object.fromEntries(SETS.all.files.map((f) => [f.name, f.text]))
    const expected = (query, format) => engine.call("query", { files: files.map((name) => ({ name, text: texts[name] })), query, timeout: 30, reasoning: "off", export: [format] }).exports[format]
    const download = async (label) => {
      await page.getByRole("button", { name: "Download answer" }).click()
      const [file] = await Promise.all([page.waitForEvent("download"), page.getByRole("menuitem", { name: new RegExp(`^${label} `) }).click()])
      return { name: file.suggestedFilename(), text: fs.readFileSync(await file.path(), "utf8") }
    }
    await runButton(page).click()
    await answer(page).locator("table").waitFor()
    assert.deepEqual(await download("CSV"), { name: "people.csv", text: expected("people.rq", "csv") })
    assert.deepEqual(await download("TSV"), { name: "people.tsv", text: expected("people.rq", "tsv") })
    assert.deepEqual(await download("SPARQL JSON"), { name: "people.json", text: expected("people.rq", "json") })
    // By keyboard: the arrows move through the menu, Escape closes it.
    await page.getByRole("button", { name: "Download answer" }).focus()
    await page.keyboard.press("Enter")
    await page.keyboard.press("ArrowDown")
    assert.equal(await page.evaluate(() => document.activeElement?.textContent), "CSV .csv")
    await page.keyboard.press("Escape")
    assert.equal(await page.getByRole("menu").count(), 0)
    assert.equal(await page.evaluate(() => document.activeElement?.id), "run-download")
    if (BROWSER === "chrome") {
      await page.getByRole("button", { name: "Copy answer" }).click()
      await runStatus(page).getByText("Copied as TSV").waitFor()
      assert.equal(await page.evaluate(() => navigator.clipboard.readText()), expected("people.rq", "tsv"))
    }
    await chooseFile(page, "org-chart.rq")
    await runButton(page).click()
    await answer(page).getByLabel("Constructed graph (Turtle)").waitFor()
    assert.deepEqual(await download("Turtle"), { name: "org-chart.ttl", text: expected("org-chart.rq", "turtle") })
    await chooseFile(page, "anyone-idle.rq")
    await runButton(page).click()
    await answer(page).getByText("Yes", { exact: true }).waitFor()
    await page.getByRole("button", { name: "Download answer" }).click()
    assert.deepEqual(await page.getByRole("menuitem").allTextContents(), ["SPARQL JSON .json"])
    await page.keyboard.press("Escape")
    // A stale answer exports what it shows, not the input as it is now.
    await editor(page).fill("ASK { ?s <https://none.example.org/> ?o }")
    await page.locator("#run-stale").waitFor()
    assert.deepEqual(await download("SPARQL JSON"), { name: "anyone-idle.json", text: expected("anyone-idle.rq", "json") })
    // The export is the answer shown, not another run: a new UUID each run.
    await editor(page).fill("SELECT ?u WHERE { BIND (STRUUID() AS ?u) }")
    await runButton(page).click()
    const cell = await answer(page).locator("td").first().textContent()
    const csv = await download("CSV")
    assert.equal(csv.text, `u\r\n${cell.slice(1, -1)}\r\n`)
    assert.deepEqual(errors, [])
  } finally {
    await close()
  }
})
