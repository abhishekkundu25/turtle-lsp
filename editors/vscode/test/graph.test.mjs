// The workspace graph panel (src/graph.ts) with its page's requests
// (src/graph-requests.js), against the stand-in for `vscode`: an answer
// reaches only the page that asked, and the marks are the answer's.
import { test } from "node:test"
import assert from "node:assert/strict"
import { createHost, settle } from "./host.mjs"

const GRAPH = "turtle/graph"
const A = "file:///work/a.ttl"

/** A window with the graph panel open over a running client; the server answers `turtle/graph` with one node of a.ttl and the focus asked for. */
async function graphWindow() {
  const h = createHost({ folders: ["file:///work"] })
  const client = new h.LanguageClient("turtle", "Turtle", {}, {})
  await client.start()
  h.serve = (_, params) => ({ nodes: [{ uri: A }], focus: params.focus })
  const graph = h.load("graph.ts")
  graph.registerGraphCommand({ context: h.context, client: () => client, served: () => true })
  await h.commands.get("turtle.showGraph")()
  const [panel] = h.panels
  /** A page loaded in the panel: its posts reach the host; `deliver` hands it what the host posted since. */
  const page = () => {
    let seen = panel.posted.length
    const requests = h.load("graph-requests.js").pageRequests((m) => panel.receive(m))
    const deliver = () => {
      for (const m of panel.posted.slice(seen)) if (m.type === "response") requests.receive(m)
      seen = panel.posted.length
    }
    return { ...requests, deliver }
  }
  return { h, panel, page }
}

test("an answer for a page that is gone does not resolve the new page's request", async () => {
  const { h, panel, page } = await graphWindow()
  h.hold("request")
  const old = page()
  void old.request(GRAPH, { focus: "urn:old" })
  await settle()
  // Hidden with request 1 pending: the page is gone. Shown again: a new page asks.
  panel.visible = false
  panel.visible = true
  const fresh = page()
  let shown
  const latest = fresh.request(GRAPH, { focus: "urn:new" }).then((r) => (shown = r.focus))
  await settle()
  const [oldAsk, newAsk] = h.held
  assert.deepEqual([oldAsk.params.focus, newAsk.params.focus], ["urn:old", "urn:new"])
  oldAsk.resolve()
  await settle()
  fresh.deliver()
  await settle()
  assert.equal(shown, undefined, `displayed ${shown}`)
  newAsk.resolve()
  await settle()
  fresh.deliver()
  await latest
  assert.equal(shown, "urn:new")
})

test("the marks of a refreshed graph are the marks of its answer", async () => {
  const { h, page } = await graphWindow()
  const view = page()
  const range = new h.vscode.Range(0, 0, 0, 4)
  h.diagnostics.set(A, [{ range, severity: h.vscode.DiagnosticSeverity.Error }])
  const first = view.request(GRAPH, {})
  await settle()
  view.deliver()
  await first
  assert.deepEqual(
    view.diagnostics(A).map((d) => d.severity),
    [1],
  )
  // The file is fixed: the next answer carries no diagnostics for it.
  h.diagnostics.delete(A)
  const second = view.request(GRAPH, {})
  await settle()
  view.deliver()
  await second
  assert.deepEqual(view.diagnostics(A), [])
})
