// The Query Results panels (src/query-results.ts) against the stand-in for
// `vscode`: a panel acts only on the run and the view it shows.
import { test } from "node:test"
import assert from "node:assert/strict"
import { createHost, deferred, settle } from "./host.mjs"

const URI = "file:///work/a.rq"
const ask = (boolean) => ({ kind: "result", uri: URI, name: "a.rq", files: 1, elapsedMs: 1, prefixes: {}, answer: { kind: "ask", boolean } })

/** A window with the Run query middleware; `run(next)` runs the query of a.rq with `next` as the server. */
function window() {
  const h = createHost({ folders: ["file:///work"] })
  const { QueryResults } = h.load("query-results.ts")
  const results = new QueryResults(h.context)
  const run = (next) => results.middleware("turtle.runQuery", [URI], () => next())
  /** The last view each open panel was sent. */
  const shown = () => h.panels.map((p) => p.posted.filter((m) => m.type === "show").at(-1)?.view)
  return { h, results, run, shown }
}

test("a run that fails after a newer run succeeded leaves the newer result on screen", async () => {
  const { results, run, shown } = window()
  const first = deferred()
  const failed = run(() => first.promise).catch((err) => err)
  await run(() => ask(true))
  first.reject(new Error("the first run failed late"))
  assert.match((await failed).message, /failed late/)
  assert.equal(results.probe.count(), 1, `panels: ${results.probe.count()}`)
  assert.deepEqual(
    shown().map((v) => [v.phase, v.result?.answer.boolean]),
    [["done", true]],
  )
})

test("Copy and Export act only for the view on screen", async () => {
  const { h, run } = window()
  await run(() => ask(true))
  const [panel] = h.panels
  const number = () => panel.posted.filter((m) => m.type === "show").at(-1).number
  const first = number()
  await run(() => ask(false))
  h.saveTarget = h.vscode.Uri.parse("file:///work/a.csv")
  // Clicks queued on the first view.
  panel.receive({ type: "copy", view: first })
  panel.receive({ type: "export", view: first, format: "csv" })
  await settle()
  assert.equal(h.clipboard, "")
  assert.equal(h.files.has("file:///work/a.csv"), false)
  panel.receive({ type: "copy", view: number() })
  panel.receive({ type: "export", view: number(), format: "csv" })
  await settle()
  assert.match(h.clipboard, /false/)
  assert.match(new TextDecoder().decode(h.files.get("file:///work/a.csv")), /false/)
})
