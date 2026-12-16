// The class test of the VS Code extension's lifecycles, against the stand-in
// for `vscode` (test/host.mjs). Each flow lists the points where a promise
// settles or an event fires; the test runs every order of them (past 5,040
// orders, a seeded sample) and checks the flow's invariant at the end. Each
// audit finding is one such order, also run by name. The checks read only
// what crosses the editor's boundary: webview messages, notifications to the
// server, messages shown, clients started.
//
// ORDERS_SEED=<n> chooses the sample; ORDERS_ONLY=<flow>#<i> runs one order.
import { test } from "node:test"
import assert from "node:assert/strict"
import { createHost, deferred, settle as settleAll } from "./host.mjs"

const LIMIT = 5040
const SAMPLE = 1000
const SEED = Number(process.env.ORDERS_SEED ?? 20261216)
const ONLY = process.env.ORDERS_ONLY
// The desktop entry runs the configured binary: any file that exists.
const settings = { "turtle.server.path": process.execPath }
const TEXT = "<urn:a> <urn:b> <urn:c> .\n"
// The stand-in settles with promises only, which one round drains; three for margin.
const settle = () => settleAll(3)

/** A seeded generator of numbers in [0, 1) (mulberry32). */
function random(seed) {
  let a = seed >>> 0
  return () => {
    a = (a + 0x6d2b79f5) >>> 0
    let t = Math.imul(a ^ (a >>> 15), a | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

const ready = (steps, done) => steps.filter((s) => !done.has(s.name) && (s.after ?? []).every((a) => done.has(a)))

/** The orders of `steps` with each step after the ones its `after` names: all of them, or past LIMIT a seeded sample. */
function ordersOf(steps) {
  const all = []
  const walk = (done, order) => {
    if (all.length > LIMIT) return
    if (order.length === steps.length) return void all.push(order)
    for (const s of ready(steps, done)) walk(new Set([...done, s.name]), [...order, s])
  }
  walk(new Set(), [])
  if (all.length <= LIMIT) return all
  const next = random(SEED)
  return Array.from({ length: SAMPLE }, () => {
    const done = new Set()
    const order = []
    for (let r = ready(steps, done); r.length; r = ready(steps, done)) {
      const s = r[Math.floor(next() * r.length)]
      done.add(s.name)
      order.push(s)
    }
    return order
  })
}

/** Runs `order` of `flow`'s steps in a new window and checks the invariant. */
async function runOrder(flow, order) {
  const w = await flow.setup()
  try {
    for (const step of order) {
      await step.run(w)
      await settle()
      await flow.afterStep?.(w, step)
    }
    await flow.finish?.(w)
    flow.check(w)
  } finally {
    await w.h.deactivate()
  }
}

/** Every order of `flow`; the first failures, with their replay lines. */
async function everyOrder(flow) {
  const failures = []
  const orders = ordersOf(flow.steps)
  for (const [i, order] of orders.entries()) {
    const id = `${flow.name}#${i}`
    if (ONLY && ONLY !== id) continue
    try {
      await runOrder(flow, order)
    } catch (err) {
      failures.push(`${id}: ${order.map((s) => s.name).join(" → ")}\n  ${err.message.split("\n").join("\n  ")}\n  replay: ORDERS_SEED=${SEED} ORDERS_ONLY=${id} node --test test/lifecycle-orders.test.mjs`)
      if (failures.length === 3) break
    }
  }
  return { orders: orders.length, failures }
}

/** Runs `flow`'s steps named `names`, in that order. */
const fixedOrder = (flow, names) =>
  runOrder(
    flow,
    names.map((n) => flow.steps.find((s) => s.name === n) ?? assert.fail(`no step ${n}`)),
  )

/** Resolves every held call named `name` now. */
const releaseHeld = (h, name) => h.held.filter((x) => x.name === name).forEach((x) => x.resolve())

// ---------------------------------------------------------------------------
// Graph (02): the view shows the answer to its newest request, and its marks
// are that answer's.

const A = "file:///work/a.ttl"

function graphFlow() {
  const ask = (key) => (w) => {
    const page = w.page
    void page.requests.request("turtle/graph", { focus: key }).then((r) => (w.shown[key] = r.focus))
  }
  const answer = (key) => (w) => {
    w.marksAt[key] = w.h.diagnostics.has(A) ? [1] : []
    w.h.held.find((x) => x.params.focus === key).resolve()
  }
  return {
    name: "graph",
    async setup() {
      const h = createHost({ folders: ["file:///work"] })
      const client = new h.LanguageClient("turtle", "Turtle", {}, {})
      await client.start()
      h.serve = (_, params) => ({ nodes: [{ uri: A }], focus: params.focus })
      h.diagnostics.set(A, [{ range: new h.vscode.Range(0, 0, 0, 4), severity: h.vscode.DiagnosticSeverity.Error }])
      h.load("graph.ts").registerGraphCommand({ context: h.context, client: () => client, served: () => true })
      await h.commands.get("turtle.showGraph")()
      h.hold("request")
      const [panel] = h.panels
      const { pageRequests } = h.load("graph-requests.js")
      const w = { h, shown: {}, marksAt: {} }
      // A page loads in the panel: hiding and showing the panel loads a new one.
      w.load = () => (w.page = { requests: pageRequests((m) => panel.receive(m)), seen: panel.posted.length })
      w.deliver = () => {
        for (const m of panel.posted.slice(w.page.seen)) if (m.type === "response") w.page.requests.receive(m)
        w.page.seen = panel.posted.length
      }
      w.load()
      return w
    },
    steps: [
      { name: "page asks old", run: ask("old") },
      { name: "page reloads", after: ["page asks old"], run: (w) => w.load() },
      { name: "new page asks new", after: ["page reloads"], run: ask("new") },
      { name: "server answers old", after: ["page asks old"], run: answer("old") },
      { name: "server answers new", after: ["new page asks new"], run: answer("new") },
      { name: "new page asks again", after: ["server answers new"], run: ask("again") },
      { name: "server answers again", after: ["new page asks again"], run: answer("again") },
      { name: "file fixed", run: (w) => w.h.diagnostics.delete(A) },
    ],
    afterStep: async (w) => (w.deliver(), await settle()),
    check(w) {
      for (const [asked, focus] of Object.entries(w.shown)) assert.equal(focus, asked, `the request for ${asked} showed ${focus}`)
      assert.equal(w.shown.again, "again", "the newest request is not shown")
      assert.deepEqual(
        w.page.requests.diagnostics(A).map((d) => d.severity),
        w.marksAt.again,
        "the marks are not the newest answer's",
      )
    },
  }
}

// ---------------------------------------------------------------------------
// Query Results (03): the panel shows the newest run that finished; an older
// run never closes or replaces it; Copy acts only on the view on screen.

const QUERY = "file:///work/a.rq"
const askResult = (boolean) => ({ kind: "result", uri: QUERY, name: "a.rq", files: 1, elapsedMs: 1, prefixes: {}, answer: { kind: "ask", boolean } })

function queryFlow(first, second) {
  const settleRun = (n, outcome) => (w) => {
    if (outcome === "fails") w.runs[n].reject(new Error(`run ${n} failed`))
    else w.runs[n].resolve(outcome === "answers" ? askResult(n === 1) : "a Markdown document")
  }
  const start = (n) => (w) => {
    w.runs[n] = deferred()
    if (n === 2) w.atSecond = { posted: w.h.panels[0]?.posted.length ?? 0, result: w.lastShown()?.view.result }
    void w.results.middleware("turtle.runQuery", [QUERY], () => w.runs[n].promise).catch(() => {})
  }
  return {
    name: `query (run 1 ${first}, run 2 ${second})`,
    async setup() {
      const h = createHost({ folders: ["file:///work"] })
      const { QueryResults } = h.load("query-results.ts")
      const w = { h, results: new QueryResults(h.context), runs: {}, panels: new Set() }
      w.lastShown = () => h.panels[0]?.posted.filter((m) => m.type === "show").at(-1)
      return w
    },
    steps: [
      { name: "run 1 starts", run: start(1) },
      { name: "run 2 starts", after: ["run 1 starts"], run: start(2) },
      { name: `run 1 ${first}`, after: ["run 1 starts"], run: settleRun(1, first) },
      { name: `run 2 ${second}`, after: ["run 2 starts"], run: settleRun(2, second) },
      {
        name: "Copy clicked",
        after: ["run 1 starts"],
        run(w) {
          const shown = w.lastShown()
          if (shown) w.click = { panel: w.h.panels[0], number: shown.number, result: shown.view.phase === "done" ? shown.view.result : undefined }
        },
      },
      { name: "Copy handled", after: ["Copy clicked"], run: (w) => w.click?.panel.receive({ type: "copy", view: w.click.number }) },
    ],
    afterStep: (w) => w.h.panels.forEach((p) => w.panels.add(p)),
    check(w) {
      const { h } = w
      if (second === "answers") {
        assert.equal(h.panels.length, 1, `panels: ${h.panels.length}`)
        assert.equal(w.lastShown().view.result?.answer.boolean, false, "the newest result is not on screen")
      }
      for (const p of w.panels) {
        if (p.posted.some((m) => m.type === "show" && m.view.phase === "done")) assert.equal(p.disposed, false, "a panel with a result was closed")
      }
      // After run 2 started, run 1's result shows only if it was there already.
      const after = (h.panels[0]?.posted ?? []).slice(w.atSecond.posted).filter((m) => m.type === "show")
      for (const m of after) {
        if (m.view.result?.answer.boolean === true) assert.equal(w.atSecond.result?.answer.boolean, true, "run 1's late result replaced run 2's view")
      }
      if (h.clipboard) {
        assert.ok(w.click?.result, "copied with no result on the page")
        assert.equal(h.clipboard.includes(String(w.click.result.answer.boolean)), true, `copied ${JSON.stringify(h.clipboard)}, not the clicked view`)
        assert.equal(h.clipboard.includes(String(!w.click.result.answer.boolean)), false, `copied ${JSON.stringify(h.clipboard)}, not the clicked view`)
      }
    },
  }
}

// ---------------------------------------------------------------------------
// Roots (04): after any sequence of folder changes and restarts, the running
// client's folders (desktop) and schemes (browser) are the window's.

function desktopRootsFlow() {
  const change = (f) => (w) => void w.h.setFolders(f(w.h.vscode.workspace.workspaceFolders.map((x) => x.uri.toString())))
  return {
    name: "desktop roots",
    async setup() {
      const h = createHost({ folders: ["file:///work/one"], documents: [["file:///work/one/a.ttl", "turtle"]], settings })
      h.hold("start")
      const w = { h, activating: h.activate("extension.ts") }
      await settle()
      return w
    },
    steps: [
      { name: "local folder two added", run: change((f) => [...f, "file:///work/two"]) },
      { name: "virtual folder added", run: change((f) => [...f, "vscode-vfs://github/owner/repo"]) },
      { name: "local folder three added", run: change((f) => [...f, "file:///work/three"]) },
      { name: "local folder two removed", after: ["local folder two added"], run: change((f) => f.filter((u) => u !== "file:///work/two")) },
      { name: "Restart", run: (w) => void w.h.commands.get("turtle.restartServer")() },
      { name: "starts complete", run: (w) => releaseHeld(w.h, "start") },
      { name: "later starts complete", after: ["starts complete"], run: (w) => releaseHeld(w.h, "start") },
    ],
    async finish(w) {
      w.h.release("start")
      releaseHeld(w.h, "start")
      const api = await w.activating
      await api.idle()
      await settle()
      w.api = api
    },
    check({ h, api }) {
      const running = h.clients.filter((c) => c.isRunning())
      assert.equal(running.length, 1, `running clients: ${running.length}`)
      assert.equal(running[0], api.client())
      const local = (uris) => uris.filter((u) => u.startsWith("file:"))
      assert.deepEqual(local(running[0].folders), local(h.vscode.workspace.workspaceFolders.map((f) => f.uri.toString())), "the server's roots are not the window's")
    },
  }
}

function webRootsFlow() {
  const change = (f) => (w) => void w.h.setFolders(f(w.h.vscode.workspace.workspaceFolders.map((x) => x.uri.toString())))
  const events = ["memfs folder added", "local folder added", "first folder removed"]
  return {
    name: "browser roots",
    async setup() {
      const vfs = "vscode-vfs://github/owner/repo"
      const h = createHost({ folders: [vfs], documents: [[`${vfs}/a.ttl`, "turtle"]] })
      h.hold("start")
      const w = { h, activating: h.activate("web/extension.ts") }
      await settle()
      return w
    },
    steps: [
      { name: events[0], run: change((f) => [...f, "memfs://folder"]) },
      { name: events[1], run: change((f) => [...f, "file:///work"]) },
      { name: events[2], after: [events[0]], run: change((f) => f.slice(1)) },
      // The browser serves a folder added after the start once the server restarts.
      { name: "Restart", after: events, run: (w) => void w.h.commands.get("turtle.restartServer")() },
      { name: "starts complete", run: (w) => releaseHeld(w.h, "start") },
      { name: "later starts complete", after: ["starts complete"], run: (w) => releaseHeld(w.h, "start") },
    ],
    async finish(w) {
      w.h.release("start")
      releaseHeld(w.h, "start")
      const api = await w.activating
      await api.idle()
      await settle()
      w.api = api
    },
    check({ h, api }) {
      const running = h.clients.filter((c) => c.isRunning())
      assert.deepEqual(running, [api.client()], `running clients: ${running.length}`)
      const served = new Set(api.client().clientOptions.documentSelector.map((f) => f.scheme))
      for (const f of h.vscode.workspace.workspaceFolders) assert.ok(served.has(f.uri.scheme), `serves ${f.uri.scheme}: false`)
    },
  }
}

// ---------------------------------------------------------------------------
// Activation (05): with an RDF document open at any point, or an RDF file in
// the workspace, exactly one client runs; with neither, none.

function activationFlow(turtle, file) {
  return {
    name: `activation (${turtle ? "a Turtle document opens" : "no Turtle document"}, ${file ? "an RDF file" : "no RDF file"})`,
    async setup() {
      const h = createHost({ folders: ["file:///work"], documents: [["file:///work/package.json", "json"]], files: file ? { "file:///work/a.ttl": TEXT } : {}, settings })
      h.hold("findFiles", "start")
      const w = { h, activating: h.activate("extension.ts") }
      await settle()
      return w
    },
    steps: [
      { name: "search ends", run: (w) => releaseHeld(w.h, "findFiles") },
      ...(turtle ? [{ name: "Turtle document opens", run: (w) => void w.h.open("untitled:Untitled-1", "turtle") }] : []),
      { name: "JSON document opens", run: (w) => void w.h.open("file:///work/other.json", "json") },
      { name: "starts complete", run: (w) => releaseHeld(w.h, "start") },
    ],
    async finish(w) {
      w.h.release("findFiles", "start")
      releaseHeld(w.h, "findFiles")
      releaseHeld(w.h, "start")
      const api = await w.activating
      await api.idle()
      await settle()
      releaseHeld(w.h, "start")
      await api.idle()
    },
    check({ h }) {
      const expected = turtle || file ? 1 : 0
      assert.equal(h.clients.length, expected, `clients started: ${h.clients.length}`)
      assert.equal(h.clients.filter((c) => c.isRunning()).length, expected, "clients running")
    },
  }
}

// ---------------------------------------------------------------------------
// File sync (06): the server holds the files that exist in the window's
// folders, within the caps; a file dropped past the caps is told; the graph
// asks again after each delivery.

const FILES = "turtle/web/files"
const MAX_BYTES = 50 * 1024 * 1024
const SYNC = { a: "memfs://ws/a.ttl", b: "memfs://ws/b.ttl", c: "memfs://ws2/c.ttl", d: "memfs://ws/d.ttl" }

/** The files `client`'s server holds, from the file notifications it was sent. */
function heldBy(client) {
  const files = new Set()
  for (const { method, params } of client?.notifications ?? []) {
    if (method !== FILES) continue
    for (const { uri } of params.changed) files.add(uri)
    for (const uri of params.deleted) files.delete(uri)
  }
  return [...files].sort()
}

function syncFlow() {
  const deliveries = (h) => h.clients.flatMap((c) => c.notifications).filter((n) => n.method === FILES).length
  const refreshes = (w) => w.graph.posted.filter((m) => m.type === "refresh").length
  return {
    name: "file sync",
    async setup() {
      const h = createHost({
        folders: ["memfs://ws", "memfs://ws2"],
        documents: [["memfs://ws/open.ttl", "turtle"]],
        files: { [SYNC.a]: TEXT, [SYNC.b]: TEXT, [SYNC.c]: TEXT },
      })
      h.hold("readFile")
      const activating = h.activate("web/extension.ts")
      // The settings file is read before the client starts.
      for (let s; (await settle(), (s = h.held.find((x) => x.uri.endsWith("/turtle-lsp.json")))); ) s.resolve()
      const api = await activating
      await h.commands.get("turtle.showGraph")()
      const w = { h, api, graph: h.panels[0], delivered: 0, refreshed: 0 }
      await this.afterStep(w)
      return w
    },
    steps: [
      { name: "reads complete", run: (w) => releaseHeld(w.h, "readFile") },
      { name: "later reads complete", after: ["reads complete"], run: (w) => releaseHeld(w.h, "readFile") },
      {
        name: "b grows past the cap",
        run(w) {
          w.grewQuiet = w.h.held.length === 0 && heldBy(w.api.client()).includes(SYNC.b)
          w.h.files.set(SYNC.b, new Uint8Array(MAX_BYTES + 1))
          w.h.fileEvent("change", SYNC.b)
        },
      },
      { name: "d created", run: (w) => w.h.fileEvent("create", SYNC.d, TEXT) },
      { name: "a deleted", run: (w) => w.h.fileEvent("delete", SYNC.a) },
      { name: "folder ws2 removed", run: (w) => void w.h.setFolders(["memfs://ws"]) },
      { name: "Restart", after: ["folder ws2 removed"], run: (w) => void w.h.commands.get("turtle.restartServer")() },
    ],
    // The graph's debounce passes after each step: a delivery in the step is followed by a refresh.
    async afterStep(w) {
      await settle()
      await w.h.advance(500)
      const [delivered, refreshed] = [deliveries(w.h), refreshes(w)]
      if (delivered > w.delivered) assert.ok(refreshed > w.refreshed, "files reached the server and the graph did not ask again")
      Object.assign(w, { delivered, refreshed })
    },
    async finish(w) {
      w.h.release("readFile")
      releaseHeld(w.h, "readFile")
      await settle()
      await w.api.idle()
      await this.afterStep(w)
    },
    check(w) {
      const { h, api } = w
      const folders = h.vscode.workspace.workspaceFolders.map((f) => `${f.uri}/`)
      const exist = [...h.files].filter(([uri, bytes]) => folders.some((f) => uri.startsWith(f)) && bytes.byteLength <= MAX_BYTES).map(([uri]) => uri)
      assert.deepEqual(heldBy(api.client()), exist.sort(), "the server's files are not the window's")
      // A file the server held, dropped by its own event while no scan runs, is named.
      if (w.grewQuiet) assert.ok(h.shown.some((m) => /b\.ttl/.test(m.message)), "b.ttl was dropped past the cap without a word")
    },
  }
}

// ---------------------------------------------------------------------------

test("whatever order asynchronous work completes in, each view shows its newest result", async () => {
  const flows = [
    graphFlow(),
    ...["answers", "fails", "answers with no result"].flatMap((first) => ["answers", "fails"].map((second) => queryFlow(first, second))),
    desktopRootsFlow(),
    webRootsFlow(),
    ...[true, false].flatMap((turtle) => [true, false].map((file) => activationFlow(turtle, file))),
    syncFlow(),
  ]
  const failures = []
  let orders = 0
  for (const flow of flows) {
    const result = await everyOrder(flow)
    orders += result.orders
    failures.push(...result.failures)
  }
  assert.deepEqual(failures, [], `${failures.length} failing orders:\n${failures.join("\n")}`)
  assert.ok(ONLY || orders > 1000, `only ${orders} orders`)
})

test("B2/T8/b2-T8-3: a node's error mark goes once its file is fixed", () =>
  fixedOrder(graphFlow(), [
    "page asks old",
    "server answers old",
    "page reloads",
    "new page asks new",
    "server answers new",
    "file fixed",
    "new page asks again",
    "server answers again",
  ]))

test("B2/T8/b2-T8-4: an answer for a page that is gone does not show in the new page", () =>
  fixedOrder(graphFlow(), [
    "page asks old",
    "page reloads",
    "new page asks new",
    "server answers old",
    "server answers new",
    "new page asks again",
    "server answers again",
    "file fixed",
  ]))

test("B2/T8/b2-T8-5: a Turtle document opened while activation searches the workspace starts the server", () =>
  fixedOrder(activationFlow(true, false), ["Turtle document opens", "search ends", "JSON document opens", "starts complete"]))

test("B2/T8/b2-T8-7: a restart after a folder with a new scheme was added serves that scheme", () =>
  fixedOrder(webRootsFlow(), ["starts complete", "memfs folder added", "local folder added", "first folder removed", "Restart", "later starts complete"]))

test("B2/T8/b2-T8-8: a local folder added to the window reaches the server", () =>
  fixedOrder(desktopRootsFlow(), [
    "Restart",
    "starts complete",
    "later starts complete",
    "local folder two added",
    "virtual folder added",
    "local folder three added",
    "local folder two removed",
  ]))

test("B2/T8/b2-T8-12: a run that fails after a newer run succeeded leaves the newer result on screen", () =>
  fixedOrder(queryFlow("fails", "answers"), ["run 1 starts", "run 2 starts", "run 2 answers", "run 1 fails", "Copy clicked", "Copy handled"]))

test("B2/T8/b2-T8-13: a Copy clicked on an earlier view copies nothing", () =>
  fixedOrder(queryFlow("answers", "answers"), ["run 1 starts", "run 1 answers", "Copy clicked", "run 2 starts", "run 2 answers", "Copy handled"]))

test("B2/T8/b2-T8-14: a graph opened during the first read asks again once the files are sent", () =>
  fixedOrder(syncFlow(), ["reads complete", "later reads complete", "b grows past the cap", "d created", "a deleted", "folder ws2 removed", "Restart"]))

test("B2/T8/b2-T8-15: a folder removed during a read, then a restart, leaves none of its files in the server", () =>
  fixedOrder(syncFlow(), ["folder ws2 removed", "Restart", "reads complete", "later reads complete", "b grows past the cap", "d created", "a deleted"]))

test("B2/T8/b2-T8-16: a watched file that outgrows the limit is named", () =>
  fixedOrder(syncFlow(), ["folder ws2 removed", "Restart", "reads complete", "later reads complete", "d created", "a deleted", "b grows past the cap"]))
