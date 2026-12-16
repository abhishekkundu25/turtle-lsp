// The turtle-lsp language server inside the engine, spoken to in LSP. The
// engine runs one step of the server per call and returns what the server
// sent; this host keeps the protocol state: pending requests, published
// diagnostics, the server's timers, and the open documents, which it
// replays into a fresh server if the engine crashes.

import { lineStarts, offsetOf, replaceSpans } from "./text.js"

// The line starts of each tracked document's text (doc -> starts), found at
// its first ranged change and kept through the next ones. Kept beside the
// document, which is replayed as it is.
const linesOf = new WeakMap()

function startsOf(doc) {
  let starts = linesOf.get(doc)
  if (!starts) linesOf.set(doc, (starts = lineStarts(doc.text)))
  return starts
}

// Whether LSP position `p` is at an offset no later than `bound` in both the
// text before a change at `bound` and the text after it: on a line `starts`
// has, which starts before `bound` (a change there can move that start), and
// not past the end of the text.
function before(starts, p, bound) {
  const start = starts[p.line]
  return start !== undefined && (p.line === 0 || start < bound) && start + p.character <= bound
}

// `doc` with `changes` (LSP: line and UTF-16 character, as JS strings count)
// applied in order. Ranged changes that each end where the change before
// them starts or earlier (Monaco sends a multi-edit from the end) have the
// same offsets in the text before them all, so they apply in one pass.
function change(doc, changes) {
  let i = 0
  while (i < changes.length) {
    const c = changes[i]
    if (!c.range) {
      doc.text = c.text
      linesOf.delete(doc)
      i++
      continue
    }
    const text = doc.text
    const starts = startsOf(doc)
    const run = []
    for (; i < changes.length && changes[i].range; i++) {
      const { range, text: insert } = changes[i]
      const bound = run.at(-1)?.[0]
      if (run.length && !(before(starts, range.start, bound) && before(starts, range.end, bound))) break
      const from = offsetOf(starts, text, range.start)
      const to = offsetOf(starts, text, range.end)
      if (from > to) break
      run.push([from, to, insert])
    }
    if (run.length) {
      doc.text = replaceSpans(text, starts, run.reverse())
      continue
    }
    // A range that ends before it starts is the range between the two, as
    // the engine takes it.
    const { range, text: insert } = changes[i++]
    const [a, b] = [offsetOf(starts, text, range.start), offsetOf(starts, text, range.end)]
    doc.text = text.slice(0, Math.min(a, b)) + insert + text.slice(Math.max(a, b))
    linesOf.delete(doc)
  }
}

// Two didChange notifications of one document, in order, as one.
function mergeChanges(a, b) {
  if (a.method !== "textDocument/didChange" || b.method !== "textDocument/didChange") return null
  if (a.params.textDocument.uri !== b.params.textDocument.uri) return null
  // The second is for a lower version: the engine refuses it. Merged, the
  // pair would have that version, and the first would be refused with it.
  if (b.params.textDocument.version < a.params.textDocument.version) return null
  const changes = [...a.params.contentChanges, ...b.params.contentChanges]
  // A change with no range is the whole text: what came before it is gone.
  let from = 0
  changes.forEach((c, i) => c.range || (from = i))
  return { ...b, params: { ...b.params, contentChanges: changes.slice(from) } }
}

// What a worker does with the messages that came while it was busy: those
// whose request was cancelled (`{ kind: "cancel", id }`, which follows the
// request) are `dropped`, the rest are to `run`, in order.
export function plan(items) {
  const cancelled = new Set(items.filter((i) => i.kind === "cancel").map((i) => i.id))
  const run = []
  const dropped = []
  for (const item of items) {
    if (item.kind === "cancel") continue
    ;(item.id != null && cancelled.has(item.id) ? dropped : run).push(item)
  }
  return { run, dropped }
}

// Both workers take everything queued while the engine was busy in one
// batch. Each adapter supplies its current server and handles the messages
// in its own protocol, including the operations that run outside a batch.
export class WorkerHost {
  constructor(ready, on) {
    this.ready = Promise.resolve(ready)
    this.ready.catch(() => {}) // pump reports a load failure to each request
    this.on = on
    this.queue = []
    this.pumping = null
  }

  enqueue(item) {
    this.queue.push(item)
    this.wake()
  }

  wake() {
    this.pumping ??= this.pump().finally(() => {
      this.pumping = null
      if (this.queue.length) this.wake()
    })
  }

  async idle() {
    while (this.pumping) await this.pumping
  }

  async pump() {
    while (this.queue.length) {
      let loaded
      try {
        loaded = await this.ready
      } catch (err) {
        const items = this.queue.splice(0).filter((i) => i.kind !== "cancel")
        for (const { id } of items) if (id != null) this.on.loadFailed(id, err)
        this.on.ack?.(items.length)
        continue
      }
      const { run, dropped } = plan(this.queue.splice(0))
      for (const { id } of dropped) this.on.cancelled(id)
      const answers = []
      let batch = []
      const flush = () => {
        if (!batch.length) return
        const server = this.on.server(loaded)
        const send = () => {
          for (const { kind, id, method, params } of batch) {
            if (kind === "notify") this.on.notify(method, params, server)
            else answers.push(this.on.request(id, method, params, server))
          }
        }
        try {
          if (server) server.batch(send)
          else send()
        } catch {
          // A refused batch already rejected its pending requests.
        }
        batch = []
      }
      for (const item of run) {
        if (item.kind === "request" || item.kind === "notify") batch.push(item)
        else {
          flush()
          await this.on.single(item, loaded)
        }
      }
      flush()
      await Promise.all(answers)
      this.on.ack?.(run.length + dropped.length)
      await new Promise((r) => setTimeout(r))
    }
  }
}

// Keeps `state` ({ open, config }) in step with what the page sent: the open
// documents as edited so far (uri -> { languageId, version, text }), and the
// last configuration. What a fresh server needs to take over.
export function track(state, method, params) {
  const uri = params?.textDocument?.uri
  if (method === "textDocument/didOpen") {
    const d = params.textDocument
    state.open.set(d.uri, { languageId: d.languageId, version: d.version, text: d.text })
  } else if (method === "textDocument/didChange") {
    const doc = state.open.get(uri)
    // A change for a lower version than the document's is a late message:
    // the engine refuses it, and so does the copy.
    if (doc && !(params.textDocument.version < doc.version)) {
      change(doc, params.contentChanges)
      doc.version = params.textDocument.version
    }
  } else if (method === "workspace/didChangeConfiguration") {
    state.config = params
  } else if (method === "textDocument/didClose") {
    state.open.delete(uri)
  }
}

const didOpen = ([uri, d]) => ({ jsonrpc: "2.0", method: "textDocument/didOpen", params: { textDocument: { uri, ...d } } })

export class EmbeddedServer {
  // `engine`: from createEngine. `on`: optional handlers, `diagnostics(uri,
  // list)`, `request(method, params)` (a server request; return its result),
  // `notification(method, params)`, `crash(error)` and `timers(pending)`
  // (whether a server timer is pending, after each change).
  constructor(engine, on = {}) {
    this.crashes = [] // when the engine crashed, the last minute
    this.engine = engine
    this.on = on
    this.nextId = 0
    this.pending = new Map()
    this.published = new Map()
    this.open = new Map() // uri -> { languageId, version, text }
    this.timer = null
    this.timerResolvers = []
    this.initParams = null
    this.queued = null // the messages of a batch, while one is being made
  }

  async initialize(params) {
    // The host's copy of a document counts columns as JavaScript strings
    // do: the engine is asked for UTF-16, whatever the client offers.
    const general = { ...params.capabilities?.general, positionEncodings: ["utf-16"] }
    params = { ...params, capabilities: { ...params.capabilities, general } }
    this.initParams = params
    const { messages } = this.engine.call("lsp_start", { params })
    const init = messages.find((m) => m.id === 0 && "result" in m)
    this.send({ jsonrpc: "2.0", method: "initialized", params: {} })
    return init?.result
  }

  // A request's answer. The server answers within the same step, so the
  // promise is settled by the time this returns.
  request(method, params) {
    const id = ++this.nextId
    const done = new Promise((resolve, reject) => this.pending.set(id, { resolve, reject }))
    this.send({ jsonrpc: "2.0", id, method, params })
    return done
  }

  notify(method, params) {
    // A didChange for a lower version than the document's is a late message:
    // the engine refuses it, so it is not sent, nor merged into a newer one.
    if (method === "textDocument/didChange") {
      const doc = this.open.get(params.textDocument.uri)
      if (doc && params.textDocument.version < doc.version) return
    }
    this.track(method, params)
    this.send({ jsonrpc: "2.0", method, params })
  }

  // Runs `f`, which sends messages (notify, request), and hands the server
  // all of them in one engine call, so a burst of edits costs one analysis:
  // consecutive didChange notifications of a document become one. The
  // answers to its requests are there when this returns.
  batch(f) {
    if (this.queued) return f()
    this.queued = []
    try {
      f()
    } finally {
      const messages = this.queued
      this.queued = null
      if (messages.length) {
        try {
          this.run("lsp", { messages })
        } catch (e) {
          // The engine refused the batch: its requests will not be answered.
          for (const p of this.pending.values()) p.reject(e)
          this.pending.clear()
          throw e
        }
      }
    }
  }

  // The diagnostics last published for `uri`.
  diagnostics(uri) {
    return this.published.get(uri) ?? []
  }

  // Resolves when no timer of the server is pending (tests; idle checks).
  settle() {
    if (!this.timer) return Promise.resolve()
    return new Promise((r) => this.timerResolvers.push(r))
  }

  // Stops the server's timers, for good: the session is over (the client
  // shut it down, or a new server takes its place). Waiters of settle()
  // resolve. Calling it again does nothing.
  stop() {
    this.schedule(null)
  }

  // ---- internals ----

  track(method, params) {
    track(this, method, params)
    if (method === "textDocument/didClose") this.published.delete(params?.textDocument?.uri)
  }

  send(message) {
    if (!this.queued) return this.run("lsp", { messages: [message] })
    const merged = this.queued.length && !("id" in message) ? mergeChanges(this.queued.at(-1), message) : null
    if (merged) this.queued[this.queued.length - 1] = merged
    else this.queued.push(message)
  }

  run(op, payload) {
    let out
    try {
      out = this.call(op, payload)
    } catch (e) {
      if (e.crashed) return // call already rejected the pending requests
      throw e
    }
    this.schedule(out.due)
    for (const m of out.messages) this.received(m)
  }

  call(op, payload) {
    try {
      return this.engine.call(op, payload)
    } catch (e) {
      if (!e.crashed) throw e
      // `state`: "restarted" (with every document), "dropped" (without the
      // documents in `dropped`, which crash it), or "off" (no documents).
      let error = Object.assign(new Error(e.message), { crashed: true, state: "restarted", dropped: [] })
      // Crashes close together mean restarting does not help (a timer that
      // crashes on every run, whatever is open): the third within a minute
      // leaves the server running with no documents until the page reloads.
      const now = Date.now()
      this.crashes = [...this.crashes.filter((t) => now - t < 60_000), now]
      try {
        if (this.crashes.length >= 3) {
          const dropped = [...this.open.keys()]
          this.open.clear()
          for (const uri of dropped) this.forget(uri)
          this.boot([])
          error = Object.assign(error, { state: "off", dropped })
        } else {
          const dropped = this.restart()
          if (dropped.length) error = Object.assign(error, { state: "dropped", dropped })
        }
      } catch (again) {
        error = Object.assign(new Error(`${e.message}; the language server could not be started again (${again.message})`), { crashed: true, state: "off", dropped: [...this.open.keys()] })
      }
      for (const p of this.pending.values()) p.reject(error)
      this.pending.clear()
      this.on.crash?.(error)
      throw error
    }
  }

  // A fresh server with the open documents, after a crash. If the replay
  // crashes too, the documents are opened one at a time and each one that
  // crashes the server is closed. Returns the URIs of those.
  restart() {
    const docs = [...this.open]
    try {
      this.boot(docs)
      return []
    } catch (e) {
      if (!e.crashed) throw e
    }
    const kept = []
    const dropped = []
    this.boot(kept)
    for (const doc of docs) {
      try {
        this.deliver([didOpen(doc)])
        kept.push(doc)
      } catch (e) {
        if (!e.crashed) throw e
        dropped.push(doc[0])
        this.boot(kept)
      }
    }
    for (const uri of dropped) (this.open.delete(uri), this.forget(uri))
    return dropped
  }

  // A document the server no longer has: its problems are cleared.
  forget(uri) {
    this.published.delete(uri)
    this.on.diagnostics?.(uri, [])
  }

  // Starts a server with the settings and `docs` ([uri, doc] pairs) open.
  boot(docs) {
    this.engine.call("lsp_start", { params: this.initParams })
    const replay = [{ jsonrpc: "2.0", method: "initialized", params: {} }]
    if (this.config) replay.push({ jsonrpc: "2.0", method: "workspace/didChangeConfiguration", params: this.config })
    this.deliver([...replay, ...docs.map(didOpen)])
  }

  // Sends `messages` straight to the engine; a crash is the caller's.
  deliver(messages) {
    const out = this.engine.call("lsp", { messages })
    this.schedule(out.due)
    for (const m of out.messages) this.received(m)
  }

  received(m) {
    if ("id" in m && !("method" in m)) {
      const p = this.pending.get(m.id)
      this.pending.delete(m.id)
      if (!p) return
      if (m.error) p.reject(Object.assign(new Error(m.error.message), { code: m.error.code }))
      else p.resolve(m.result ?? null)
    } else if ("id" in m) {
      // A request from the server (refreshes): answer it.
      let result = null
      try {
        result = this.on.request?.(m.method, m.params) ?? null
      } catch {}
      this.send({ jsonrpc: "2.0", id: m.id, result })
    } else if (m.method === "textDocument/publishDiagnostics") {
      const { uri, diagnostics } = m.params
      if (!diagnostics.length && !this.open.has(uri)) return this.forget(uri)
      this.published.set(uri, diagnostics)
      this.on.diagnostics?.(uri, diagnostics)
    } else {
      this.on.notification?.(m.method, m.params)
    }
  }

  // `due`: milliseconds until the server's next timer, or null.
  schedule(due) {
    clearTimeout(this.timer)
    this.timer = null
    if (due == null) {
      for (const r of this.timerResolvers.splice(0)) r()
      this.on.timers?.(false)
      return
    }
    this.timer = setTimeout(() => {
      this.timer = null
      this.run("lsp_tick", {})
      if (!this.timer) {
        for (const r of this.timerResolvers.splice(0)) r()
        this.on.timers?.(false)
      }
    }, Math.max(0, due))
    this.on.timers?.(true)
  }
}
