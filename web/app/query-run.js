// A SPARQL query run that can be stopped: the engine's `query` op in an
// engine worker of its own (worker.js), so Cancel and a watchdog past the
// query's time limit end the worker, and the next run starts a new one. The
// worker is made on the first run, not before: worker.js fetches the engine
// as it loads. One query at a time: a run while another runs stops it.
// Also what a page shows of an answer and can export from it.
//
// The Toolbox uses it. The Editor's query pane (query-pane.js) has the same
// worker handling with a queue of its own; it can move to this module.

const plural = (n, what) => `${n.toLocaleString("en")} ${what}${n === 1 ? "" : "s"}`

// How long past its time limit a query runs before the watchdog ends its
// worker; the engine stops it near the limit itself, so this is for a query
// it cannot stop (or a crash that leaves the worker spinning). Tests shorten it.
export const watchdog = { graceMs: 5_000 }

// Why a run has no answer from the engine: `status` is "cancelled" or
// "stopped" (past its time limit).
export class Stopped extends Error {
  constructor(message, status) {
    super(message)
    this.status = status
  }
}

export function createQueryRunner() {
  let worker = null
  let seq = 0
  let current = null // { id, resolve, reject, timer, started }

  function end(error) {
    const p = current
    if (!p) return
    current = null
    clearTimeout(p.timer)
    p.reject(error)
  }
  // The worker answers nothing more: it failed to load, crashed or was stopped.
  function drop(w) {
    if (!w || worker !== w) return
    worker = null
    w.terminate()
  }

  function start() {
    const w = (worker = new Worker(new URL("worker.js", import.meta.url), { type: "module" }))
    w.onmessage = ({ data }) => {
      if (worker !== w || data.id !== current?.id) return
      if (data.started) return current.start()
      const p = current
      current = null
      clearTimeout(p.timer)
      // A crash is the query's: the engine was running it.
      if ("error" in data) p.reject(Object.assign(new Error(data.error), { crashed: Boolean(data.crashed) }))
      else p.resolve(data.ok)
      if (data.crashed) drop(w)
    }
    w.onerror = w.onmessageerror = (e) => {
      e.preventDefault()
      if (worker !== w) return
      drop(w)
      end(new Error("the query engine stopped" + (e.message ? `: ${e.message}` : "")))
    }
  }

  // Ends the run with `error`; its worker goes too, as it may be busy with it.
  function stop(error) {
    if (!current) return
    end(error)
    drop(worker)
  }

  return {
    // The answer to `request` (the engine's `query` request, `timeout` its
    // time limit in seconds, 0 for none), a promise. It rejects with a
    // Stopped, the engine's error, or an Error that says the worker stopped.
    run(request) {
      stop(new Stopped("Cancelled.", "cancelled"))
      const limit = request.timeout ?? 0
      return new Promise((resolve, reject) => {
        const id = ++seq
        const p = (current = { id, resolve, reject, timer: null, started: false })
        p.start = () => {
          p.started = true
          const ms = limit * 1000 + watchdog.graceMs
          // 0 is no limit; past setTimeout's range is as good as none.
          if (limit > 0 && ms < 2 ** 31)
            p.timer = setTimeout(() => current === p && stop(new Stopped(`Stopped: the query ran past its time limit of ${plural(limit, "second")}.`, "stopped")), Math.max(ms, 0))
        }
        try {
          if (!worker) start()
          worker.postMessage({ id, announce: true, ...request })
        } catch (e) {
          drop(worker)
          end(e)
        }
      })
    },
    // Ends the run, if one is going, as cancelled.
    cancel: () => stop(new Stopped("Cancelled.", "cancelled")),
  }
}

// The Inferred choice's values, as the setting `query.reasoning` has them.
export const INFERRED = [
  ["off", "Off"],
  ["default", "Default rules"],
  ["complete", "Complete rules (slower)"],
]

// The line that says what inference added to the query's data (the answer's
// `inferred`), or "" when it was off.
export function inferredNote(i) {
  if (!i) return ""
  if (i.skipped?.inferred) return `Inferred triples skipped: TurbOWL inferred more than ${plural(i.skipped.limit, "triple")}, over the reasoning limit`
  if (i.skipped) return `Inferred triples skipped: the workspace has ${plural(i.skipped.triples, "triple")}, over the reasoning limit of ${i.skipped.limit.toLocaleString("en")}`
  const line = `Includes ${plural(i.triples, "inferred triple")} (TurbOWL, ${i.rules} rules)`
  return i.findings ? `${line}; TurbOWL reported ${plural(i.findings, "finding")}` : line
}

// The engine's export formats (its `export`) that fit each kind of answer,
// each with its file extension and media type; the first is what Copy takes.
export const EXPORTS = {
  select: [
    { format: "tsv", label: "TSV", ext: "tsv", type: "text/tab-separated-values" },
    { format: "csv", label: "CSV", ext: "csv", type: "text/csv" },
    { format: "json", label: "SPARQL JSON", ext: "json", type: "application/sparql-results+json" },
  ],
  ask: [{ format: "json", label: "SPARQL JSON", ext: "json", type: "application/sparql-results+json" }],
  construct: [{ format: "turtle", label: "Turtle", ext: "ttl", type: "text/turtle" }],
}
