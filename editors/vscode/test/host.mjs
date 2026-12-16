// A stand-in for the `vscode` module, so Node tests can load the extension's
// own source files and control the order of its asynchronous work. `load`
// bundles one file of src/ with esbuild, with `vscode`, the language client
// and the timers replaced by fakes of this host. The fakes model the editor's
// API at its boundary and record what crosses it: commands, listeners,
// webview panels and their messages, clients started and what they send,
// messages shown. They hold none of the extension's logic. An API they do not
// model throws, so a change in the extension cannot pass by accident.
//
// Any asynchronous call can be held (`hold`): it then waits in `held` until
// the test settles it, in the order the test chooses.
import { createRequire } from "node:module"
import nodePath from "node:path"
import { fileURLToPath } from "node:url"

const root = nodePath.resolve(nodePath.dirname(fileURLToPath(import.meta.url)), "..")
const require = createRequire(nodePath.join(root, "package.json"))
const esbuild = require("esbuild")
export const manifest = require("./package.json")

const CLIENT_MODULES = ["vscode-languageclient", "vscode-languageclient/node", "vscode-languageclient/browser"]
// Keys that JavaScript itself, Node or the bundler's interop read on any object.
const PASS = new Set(["then", "__esModule", "default", "toJSON", "constructor", "asymmetricMatch", "nodeType"])

/** `target`, where reading a property it does not have throws. */
function strict(target, name) {
  return new Proxy(target, {
    get(t, k, receiver) {
      if (typeof k === "symbol" || k in t || PASS.has(k)) return Reflect.get(t, k, receiver)
      throw new Error(`the vscode stand-in does not model ${name}.${String(k)}`)
    },
  })
}

const bundles = new Map()
/**
 * `src/<file>` (or an absolute path) bundled as CommonJS, with `vscode`, the
 * client and `stubs` left to `require`, compiled as a function of `names`.
 */
function bundle(file, stubs, names) {
  const key = [file, ...stubs, "", ...names].join("\0")
  if (!bundles.has(key)) {
    const out = esbuild.buildSync({
      entryPoints: [nodePath.resolve(root, "src", file)],
      bundle: true,
      write: false,
      platform: "node",
      format: "cjs",
      external: ["vscode", ...CLIENT_MODULES, ...stubs],
      loader: { ".css": "empty" },
      logLevel: "silent",
    })
    bundles.set(key, Function("module", "exports", "require", ...names, out.outputFiles[0].text))
  }
  return bundles.get(key)
}

/** A promise with its settle functions. */
export function deferred() {
  let resolve, reject
  const promise = new Promise((res, rej) => ((resolve = res), (reject = rej)))
  return { promise, resolve, reject }
}

/** Lets every promise that can settle now settle, and the work after it run. */
export async function settle(rounds = 20) {
  for (let i = 0; i < rounds; i++) await new Promise((resolve) => setImmediate(resolve))
}

/** A glob as VS Code reads one (`**`, `*`, `{a,b}`), for a path. */
function globRegExp(glob) {
  let re = ""
  for (let i = 0; i < glob.length; i++) {
    const c = glob[i]
    if (glob.startsWith("**/", i)) (re += "(?:.*/)?"), (i += 2)
    else if (glob.startsWith("**", i)) (re += ".*"), (i += 1)
    else if (c === "*") re += "[^/]*"
    else if (c === "{") re += "(?:"
    else if (c === "}") re += ")"
    else if (c === ",") re += "|"
    else re += c.replace(/[.+?^$()|[\]\\]/g, "\\$&")
  }
  return new RegExp(`^${re}$`)
}

const URI = /^([a-zA-Z][\w+.-]*):(?:\/\/([^/?#]*))?([^?#]*)(?:\?([^#]*))?(?:#(.*))?$/

export class Uri {
  constructor(scheme, authority, path, query = "", fragment = "") {
    Object.assign(this, { scheme, authority, path, query, fragment })
  }
  static parse(s) {
    const m = URI.exec(s)
    if (!m) throw new Error(`not a URI: ${s}`)
    return new Uri(m[1], m[2] ?? "", m[3], m[4] ?? "", m[5] ?? "")
  }
  static file(path) {
    return new Uri("file", "", path)
  }
  static joinPath(base, ...parts) {
    return new Uri(base.scheme, base.authority, nodePath.posix.join(base.path || "/", ...parts))
  }
  get fsPath() {
    return this.path
  }
  with(change) {
    return new Uri(change.scheme ?? this.scheme, change.authority ?? this.authority, change.path ?? this.path, change.query ?? this.query, change.fragment ?? this.fragment)
  }
  toString() {
    const slashes = this.authority || this.scheme === "file" ? `//${this.authority}` : ""
    return `${this.scheme}:${slashes}${this.path}${this.query ? `?${this.query}` : ""}${this.fragment ? `#${this.fragment}` : ""}`
  }
  toJSON() {
    return this.toString()
  }
}

const asUri = (u) => (typeof u === "string" ? Uri.parse(u) : u)
const State = { Stopped: 1, Running: 2, Starting: 3 }

/**
 * A new editor window. `folders` and `documents` are URI strings (a document
 * as `[uri, languageId]`), `files` maps URI strings to their text, `settings`
 * full keys (`turtle.server.path`) to the user's values.
 */
export function createHost({ folders = [], documents = [], files = {}, settings = {} } = {}) {
  const h = {
    commands: new Map(),
    executed: [],
    shown: [],
    statusBar: [],
    shownDocuments: [],
    panels: [],
    watchers: [],
    clients: [],
    workers: [],
    held: [],
    clipboard: "",
    saveTarget: undefined,
    files: new Map(Object.entries(files).map(([uri, text]) => [uri, new TextEncoder().encode(text)])),
    diagnostics: new Map(),
    /** The server's capabilities in each client's initialize result. */
    capabilities: { experimental: { "turtle/graph": true } },
    /** The server's answer to a request a client sends. */
    serve: (method) => Promise.reject(new Error(`no server answer for ${method}`)),
  }
  const holding = new Set()
  const listeners = new Map()

  /** Runs `run` now, or, when calls named `name` are held, when the test settles the call. */
  function gate(name, detail, run) {
    if (!holding.has(name)) return Promise.resolve().then(run)
    return new Promise((resolve, reject) => {
      const done = () => h.held.splice(h.held.indexOf(item), 1)
      const item = {
        name,
        ...detail,
        /** Settles with `value`, or with what the call would have returned now. */
        resolve(...value) {
          done()
          if (value.length) resolve(value[0])
          else Promise.resolve().then(run).then(resolve, reject)
        },
        reject(err) {
          done()
          reject(err)
        },
      }
      h.held.push(item)
    })
  }
  h.hold = (...names) => names.forEach((n) => holding.add(n))
  h.release = (...names) => names.forEach((n) => holding.delete(n))

  // Events: `h.fire("workspace.onDidOpenTextDocument", doc)` calls each live listener.
  function event(name) {
    if (!listeners.has(name)) listeners.set(name, new Set())
    const set = listeners.get(name)
    return (listener, thisArg) => {
      const entry = (e) => listener.call(thisArg, e)
      set.add(entry)
      return new Disposable(() => set.delete(entry))
    }
  }
  h.fire = (name, value) => Promise.all([...(listeners.get(name) ?? [])].map((f) => f(value)))
  h.listening = (name) => listeners.get(name)?.size ?? 0

  // Timers: the loaded code's setTimeout runs when the test advances the clock.
  let now = 0
  let timerId = 0
  const timers = new Map()
  const setTimeout = (fn, ms = 0, ...args) => (timers.set(++timerId, { at: now + ms, fn: () => fn(...args) }), timerId)
  const clearTimeout = (id) => timers.delete(id)
  h.advance = async (ms) => {
    const end = now + ms
    for (;;) {
      const due = [...timers].filter(([, t]) => t.at <= end).sort(([a, x], [b, y]) => x.at - y.at || a - b)[0]
      if (!due) break
      timers.delete(due[0])
      now = due[1].at
      due[1].fn()
      await settle()
    }
    now = end
  }

  class Disposable {
    constructor(f) {
      this.dispose = () => f?.()
    }
    static from(...ds) {
      return new Disposable(() => ds.forEach((d) => d.dispose()))
    }
  }
  class EventEmitter {
    #set = new Set()
    event = (f) => (this.#set.add(f), new Disposable(() => this.#set.delete(f)))
    fire(v) {
      for (const f of [...this.#set]) f(v)
    }
    dispose() {
      this.#set.clear()
    }
  }
  class Position {
    constructor(line, character) {
      Object.assign(this, { line, character })
    }
  }
  class Range {
    constructor(a, b, c, d) {
      ;[this.start, this.end] = typeof a === "number" ? [new Position(a, b), new Position(c, d)] : [a, b]
    }
  }
  class FileSystemError extends Error {
    constructor(message, code = "Unknown") {
      super(message)
      this.code = code
    }
    static FileNotFound(uri) {
      return new FileSystemError(`file not found: ${uri}`, "FileNotFound")
    }
  }

  const inFolder = (uri) => (vscode.workspace.workspaceFolders ?? []).find((f) => uri.startsWith(`${f.uri.toString()}/`))
  const patternOf = (p) => (typeof p === "string" ? { base: undefined, glob: p } : { base: p.base.toString(), glob: p.pattern })
  const matches = (pattern, uri) => {
    const { base, glob } = patternOf(pattern)
    const u = Uri.parse(uri)
    return base ? uri.startsWith(`${base}/`) && globRegExp(glob).test(uri.slice(base.length + 1)) : globRegExp(glob).test(u.path.replace(/^\//, ""))
  }
  const bytesOf = (uri) => {
    const bytes = h.files.get(uri.toString())
    if (!bytes) throw FileSystemError.FileNotFound(uri)
    return bytes
  }

  const configuration = (section) =>
    strict(
      {
        get: (key, fallback) => settings[`${section}.${key}`] ?? fallback,
        inspect: (key) => (`${section}.${key}` in settings ? { key, globalValue: settings[`${section}.${key}`] } : { key }),
      },
      "WorkspaceConfiguration",
    )

  function watcher(pattern) {
    const kinds = { create: new EventEmitter(), change: new EventEmitter(), delete: new EventEmitter() }
    const record = { pattern, disposed: false, fire: (kind, uri) => kinds[kind].fire(asUri(uri)) }
    h.watchers.push(record)
    return strict(
      {
        onDidCreate: kinds.create.event,
        onDidChange: kinds.change.event,
        onDidDelete: kinds.delete.event,
        dispose: () => (record.disposed = true),
      },
      "FileSystemWatcher",
    )
  }
  /** Changes a file and tells each live watcher whose pattern matches. */
  h.fileEvent = (kind, uri, text) => {
    if (kind === "delete") h.files.delete(uri)
    else if (text !== undefined) h.files.set(uri, new TextEncoder().encode(text))
    for (const w of h.watchers) if (!w.disposed && matches(w.pattern, uri)) w.fire(kind, uri)
  }

  function webviewPanel(viewType, title) {
    const received = new EventEmitter()
    const disposed = new EventEmitter()
    const record = { viewType, posted: [], visible: true, disposed: false, receive: (m) => received.fire(m) }
    const panel = strict(
      {
        viewType,
        title,
        get visible() {
          return record.visible
        },
        webview: strict(
          {
            html: "",
            cspSource: "vscode-webview:",
            asWebviewUri: (u) => u,
            onDidReceiveMessage: received.event,
            postMessage: async (m) => (record.disposed ? false : (record.posted.push(m), true)),
          },
          "Webview",
        ),
        reveal: () => (record.visible = true),
        onDidDispose: disposed.event,
        dispose() {
          if (record.disposed) return
          record.disposed = true
          h.panels.splice(h.panels.indexOf(record), 1)
          disposed.fire()
        },
      },
      "WebviewPanel",
    )
    record.panel = panel
    h.panels.push(record)
    return panel
  }

  const shown = (level) => (message, ...items) => (h.shown.push({ level, message, items }), gate("show", { level, message }, () => undefined))
  const BUILTIN_COMMANDS = new Set(["setContext", "editor.action.showReferences", "git.clone"])

  const thrower = new Proxy(
    {},
    {
      get(_, k) {
        if (typeof k === "symbol" || PASS.has(k)) return undefined
        throw new Error(`the vscode stand-in does not model vscode.${String(k)}`)
      },
    },
  )
  const vscode = Object.assign(Object.create(thrower), {
    Uri,
    Disposable,
    EventEmitter,
    Position,
    Range,
    Location: class {
      constructor(uri, range) {
        Object.assign(this, { uri, range })
      }
    },
    RelativePattern: class {
      constructor(base, pattern) {
        Object.assign(this, { base: base.uri ?? base, pattern })
      }
    },
    CancellationTokenSource: class {
      token = { isCancellationRequested: false, onCancellationRequested: () => new Disposable() }
      cancel() {
        this.token.isCancellationRequested = true
      }
      dispose() {}
    },
    FileSystemError,
    ViewColumn: { Active: -1, Beside: -2, One: 1, Two: 2 },
    DiagnosticSeverity: { Error: 0, Warning: 1, Information: 2, Hint: 3 },
    commands: strict(
      {
        registerCommand(name, f) {
          if (h.commands.has(name)) throw new Error(`command '${name}' already exists`)
          h.commands.set(name, f)
          return new Disposable(() => h.commands.get(name) === f && h.commands.delete(name))
        },
        async executeCommand(name, ...args) {
          h.executed.push({ command: name, args })
          if (h.commands.has(name)) return h.commands.get(name)(...args)
          if (!BUILTIN_COMMANDS.has(name)) throw new Error(`command '${name}' not found`)
        },
      },
      "commands",
    ),
    workspace: strict(
      {
        workspaceFolders: folders.length ? folders.map((uri, index) => ({ uri: Uri.parse(uri), name: uri.split("/").pop(), index })) : undefined,
        textDocuments: [],
        isTrusted: true,
        getConfiguration: configuration,
        getWorkspaceFolder: (uri) => inFolder(uri.toString()),
        findFiles: (include, exclude, max) =>
          gate("findFiles", { include }, () =>
            [...h.files.keys()]
              .filter((uri) => inFolder(uri) && matches(include, uri) && !(exclude && matches(exclude, uri)))
              .slice(0, max ?? Infinity)
              .map(Uri.parse),
          ),
        fs: strict(
          {
            stat: (uri) => gate("stat", { uri: uri.toString() }, () => ({ type: 1, size: bytesOf(uri).byteLength })),
            readFile: (uri) => gate("readFile", { uri: uri.toString() }, () => bytesOf(uri)),
            writeFile: (uri, bytes) => gate("writeFile", { uri: uri.toString() }, () => void h.files.set(uri.toString(), bytes)),
          },
          "workspace.fs",
        ),
        createFileSystemWatcher: watcher,
        onDidOpenTextDocument: event("workspace.onDidOpenTextDocument"),
        onDidChangeTextDocument: event("workspace.onDidChangeTextDocument"),
        onDidSaveTextDocument: event("workspace.onDidSaveTextDocument"),
        onDidChangeWorkspaceFolders: event("workspace.onDidChangeWorkspaceFolders"),
        onDidChangeConfiguration: event("workspace.onDidChangeConfiguration"),
        onDidGrantWorkspaceTrust: event("workspace.onDidGrantWorkspaceTrust"),
      },
      "workspace",
    ),
    languages: strict(
      {
        match: (selector, doc) =>
          selector.some(
            (f) =>
              (!f.scheme || f.scheme === doc.uri.scheme) &&
              (!f.language || f.language === doc.languageId) &&
              (!f.pattern || globRegExp(f.pattern).test(doc.uri.path.replace(/^\//, ""))),
          )
            ? 10
            : 0,
        getDiagnostics: (uri) => h.diagnostics.get(uri.toString()) ?? [],
      },
      "languages",
    ),
    window: strict(
      {
        createWebviewPanel: webviewPanel,
        showInformationMessage: shown("information"),
        showWarningMessage: shown("warning"),
        showErrorMessage: shown("error"),
        showTextDocument: async (target, options) => void h.shownDocuments.push({ uri: (target.uri ?? target).toString(), options }),
        showSaveDialog: (options) => gate("showSaveDialog", { options }, () => h.saveTarget),
        setStatusBarMessage: (text) => (h.statusBar.push(text), new Disposable()),
        onDidChangeActiveColorTheme: event("window.onDidChangeActiveColorTheme"),
      },
      "window",
    ),
    env: strict(
      {
        clipboard: strict({ writeText: async (text) => void (h.clipboard = text), readText: async () => h.clipboard }, "env.clipboard"),
        openExternal: async () => true,
      },
      "env",
    ),
  })
  h.vscode = vscode

  /** A text document; `open` adds it to the window and fires the open event. */
  h.document = (uri, languageId, text = "") =>
    strict({ uri: Uri.parse(uri), languageId, version: 1, isClosed: false, getText: () => text, fileName: Uri.parse(uri).path }, "TextDocument")
  h.open = async (uri, languageId, text) => {
    const doc = h.document(uri, languageId, text)
    vscode.workspace.textDocuments.push(doc)
    await h.fire("workspace.onDidOpenTextDocument", doc)
    return doc
  }
  for (const [uri, languageId] of documents) vscode.workspace.textDocuments.push(h.document(uri, languageId))

  /** Sets the window's folders to `uris` and fires the change. */
  h.setFolders = async (uris) => {
    const before = vscode.workspace.workspaceFolders ?? []
    const after = uris.map((uri, index) => before.find((f) => f.uri.toString() === uri) ?? { uri: Uri.parse(uri), name: uri.split("/").pop(), index })
    vscode.workspace.workspaceFolders = after.length ? after : undefined
    await h.fire("workspace.onDidChangeWorkspaceFolders", {
      added: after.filter((f) => !before.includes(f)),
      removed: before.filter((f) => !after.includes(f)),
    })
  }

  // The language client, for both entries (`/node` and `/browser`).
  class LanguageClient {
    #state = State.Stopped
    #states = new EventEmitter()
    constructor(id, name, server, options) {
      Object.assign(this, { id, name, server, clientOptions: options, notifications: [], features: [], registrations: [], started: 0, stopped: 0 })
      h.clients.push(this)
    }
    get initializeResult() {
      return this.#state === State.Running ? { capabilities: h.capabilities } : undefined
    }
    get state() {
      return this.#state
    }
    #move(newState) {
      const oldState = this.#state
      this.#state = newState
      this.#states.fire({ oldState, newState })
    }
    registerFeature(feature) {
      this.features.push(feature)
    }
    fillInitializeParams(params) {
      for (const f of this.features) f.fillClientCapabilities(params.capabilities)
    }
    onDidChangeState(f) {
      return this.#states.event(f)
    }
    isRunning() {
      return this.#state === State.Running
    }
    async start() {
      this.started++
      // The folders the client names in initialize.
      this.folders = (vscode.workspace.workspaceFolders ?? []).map((f) => f.uri.toString())
      this.#move(State.Starting)
      await gate("start", { client: this }, () => {})
      this.initializeParams = { capabilities: { textDocument: { diagnostic: {} } } }
      this.fillInitializeParams(this.initializeParams)
      this.#move(State.Running)
    }
    async stop() {
      this.stopped++
      await gate("stop", { client: this }, () => {})
      if (this.#state !== State.Stopped) this.#move(State.Stopped)
    }
    dispose() {
      return this.stop()
    }
    sendNotification(method, params) {
      return gate("notify", { client: this, method, params }, () => void this.notifications.push({ method, params }))
    }
    sendRequest(method, params) {
      return gate("request", { client: this, method, params }, () => h.serve(method, params, this))
    }
    /** The server registers `registrations`, through the client's middleware. */
    async register(registrations) {
      const next = async (params) => void this.registrations.push(...params.registrations)
      const middleware = this.clientOptions.middleware?.handleRegisterCapability
      await (middleware ? middleware({ registrations }, next) : next({ registrations }))
    }
  }
  const client = { LanguageClient, State }
  h.LanguageClient = LanguageClient

  class Worker {
    constructor(script) {
      Object.assign(this, { script, messages: [], terminated: false })
      h.workers.push(this)
    }
    postMessage(m) {
      this.messages.push(m)
    }
    terminate() {
      this.terminated = true
    }
  }

  /**
   * Evaluates `src/<file>` against this window: `vscode`, the client and the
   * timers are this host's; `modules` replaces other imports, `globals` adds
   * free names (a webview page's `acquireVsCodeApi`, `window`, `document`).
   */
  h.load = (file, { modules = {}, globals = {} } = {}) => {
    const scope = { setTimeout, clearTimeout, Worker, ...globals }
    const module = { exports: {} }
    const required = (name) =>
      name === "vscode" ? vscode : CLIENT_MODULES.includes(name) ? client : name in modules ? modules[name] : require(name)
    bundle(file, Object.keys(modules), Object.keys(scope))(module, module.exports, required, ...Object.values(scope))
    return module.exports
  }

  h.context = strict(
    {
      extensionUri: Uri.file("/extension"),
      extension: { packageJSON: manifest },
      subscriptions: [],
      asAbsolutePath: (p) => nodePath.join("/extension", p),
    },
    "ExtensionContext",
  )

  /** Loads an entry (`extension.ts` or `web/extension.ts`) and activates it. */
  h.activate = async (entry = "extension.ts", options) => {
    h.entry = h.load(entry, options)
    return h.entry.activate(h.context)
  }
  /** Deactivates the entry and disposes what it registered. */
  h.deactivate = async () => {
    await h.entry?.deactivate?.()
    for (const d of h.context.subscriptions.splice(0).reverse()) d.dispose()
  }
  return h
}
