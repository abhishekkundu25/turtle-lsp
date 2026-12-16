// The editor's language server: turtle-lsp (engine.wasm) in this worker,
// spoken to in LSP through EmbeddedServer. Messages in:
//   { kind: "initialize" | "request" | "notify" | "fixAll", id, method, params }
//   { kind: "cancel", id }                     the page no longer wants request `id`
// The engine takes one step at a time and a step can take long (40 ms for
// each edit of a large file), so messages wait in a queue: whatever has
// come when the engine is free goes in as one batch (a burst of edits is
// one analysis), less the requests cancelled meanwhile. Out:
//   { type: "response", id, result | error }   to each message with an id
//   { type: "diagnostics", uri, list }         as the server publishes them
//   { type: "serverRequest", method, params }  refreshes the page acts on
//   { type: "idle", busy, ack }                after every message (ack: how many
//                                              were done) and when the server's
//                                              timers end
//   { type: "crash", message }                 the engine restarted
import { createEngine } from "./engine.js"
import { EmbeddedServer, WorkerHost } from "./lsp-host.js"

const post = (m) => self.postMessage(m)
let timersPending = false

const ready = fetch(new URL("engine.wasm", import.meta.url))
  .then((r) => (r.ok ? r.arrayBuffer() : Promise.reject(new Error(`engine.wasm: HTTP ${r.status}`))))
  .then(createEngine)
  .then((engine) => new EmbeddedServer(engine, {
    diagnostics: (uri, list) => post({ type: "diagnostics", uri, list }),
    request: (method, params) => post({ type: "serverRequest", method, params }),
    crash: (e) => post({ type: "crash", message: e.message, state: e.state, dropped: e.dropped }),
    timers: (pending) => {
      timersPending = pending
      if (!pending) post({ type: "idle", busy: false, ack: false })
    },
  }))

const fail = (id, e) => post({ type: "response", id, error: String(e?.message ?? e) })
async function reply(id, call) {
  try {
    post({ type: "response", id, result: await call() })
  } catch (e) {
    fail(id, e)
  }
}

const host = new WorkerHost(ready, {
  server: (server) => server,
  notify: (method, params, server) => server.notify(method, params),
  request: (id, method, params, server) => reply(id, () => server.request(method, params)),
  single({ kind, id, params }, server) {
    if (kind === "initialize") return reply(id, () => server.initialize(params))
    if (kind === "fixAll") return reply(id, () => server.call("fix_all", params))
  },
  loadFailed: fail,
  cancelled: (id) => fail(id, "request cancelled"),
  ack: (ack) => post({ type: "idle", busy: timersPending, ack }),
})

self.onmessage = ({ data }) => host.enqueue(data)
