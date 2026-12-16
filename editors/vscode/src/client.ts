// The parts of the client that need neither `vscode` nor Node, so both
// entries share them and Node tests them directly (test/find-server.test.mjs,
// test/configuration.test.mjs, test/manifest.test.mjs): the settings the
// server is sent, the documents it serves, and a handle that starts, restarts
// and stops the language client one step at a time.

// ---------------------------------------------------------------------------
// The served files

/**
 * The workspace's RDF and SPARQL files: the `workspaceContains` activation
 * glob (test/manifest.test.mjs checks they are the same) and the extensions
 * of src/workspace/kinds.rs. `.owl` and `.rdf` (RDF/XML, or whatever syntax
 * their content has) are read and watched as workspace files, and so are
 * `.ofn` (OWL Functional syntax) and `.owx` (OWL/XML), whose axioms the
 * server reads as RDF.
 */
export const RDF_GLOB = "**/*.{ttl,turtle,trig,nt,nq,rq,sparql,ru,jsonld,owl,rdf,ofn,owx}"

/** The languages the extension contributes that the server writes; the server handles each. */
export const LANGUAGES = ["turtle", "trig", "ntriples", "nquads", "sparql"] as const

/**
 * The languages the extension contributes that the server writes only by
 * completion and rename: `ofn`, OWL Functional syntax (`.ofn`), which gets
 * what an RDF/XML file gets (diagnostics, hover, definition, references,
 * highlights, symbols, folding, rename) and completion. The server
 * registers rename and completion for them and nothing else that writes
 * (src/server/registrations.rs).
 */
export const READ_ONLY_LANGUAGES = ["ofn"] as const

// JSON-LD files keep VS Code's own JSON language (and its highlighting): the
// server attaches to them by name, and detects JSON-LD from the extension.
export const JSONLD_PATTERN = "**/*.jsonld"

// RDF/XML files keep VS Code's XML language too. The server reads them by
// their content, and only a rename and completion write them: asked with
// OPT_IN, it registers formatting and code actions for the other documents
// only, so VS Code lists no turtle-lsp formatter for XML files, and rename
// and completion for these files too (their selectors have this pattern; the
// server's RDFXML_PATTERN in src/server/registrations.rs must equal it).
export const RDFXML_PATTERN = "**/*.{owl,rdf}"

// OWL/XML files keep VS Code's XML language too (through the manifest's
// `files.associations` default, as VS Code's XML language does not list
// `.owx`). The server reads them by their name and content, and only a
// rename and completion write them: it registers nothing else that writes
// for them, and rename and completion for them (their selectors have this
// pattern; the server's OWX_PATTERN in src/server/registrations.rs must
// equal it).
export const OWX_PATTERN = "**/*.owx"

/**
 * The `initializationOptions` key that asks the server for those
 * registrations (src/server/registrations.rs). It is no setting: it goes in
 * `initialize` only, beside the settings.
 */
export const OPT_IN = "registerOutsideRdfXml"

/** One entry of the client's document selector. */
export type DocumentFilter = { scheme: string; language: string } | { scheme: string; pattern: string }

/** The documents the server handles, in the URI `schemes` given. An untitled document has no file name. */
export function documentSelector(schemes: readonly string[]): DocumentFilter[] {
  return [
    ...[...LANGUAGES, ...READ_ONLY_LANGUAGES].flatMap((language) => schemes.map((scheme) => ({ scheme, language }))),
    ...schemes
      .filter((s) => s !== "untitled")
      .flatMap((scheme) => [
        { scheme, pattern: JSONLD_PATTERN },
        { scheme, pattern: RDFXML_PATTERN },
        { scheme, pattern: OWX_PATTERN },
      ]),
  ]
}

/** A document filter as the server sends it in a registration. */
export type ServerFilter = { language?: string; scheme?: string; pattern?: string }

/**
 * The server's document selector for a registered feature, in the client's
 * schemes: the server names no scheme (it cannot know them), and a filter
 * without one would reach a document in any scheme, a Git diff's for
 * example. Each of `selector`'s filters stays when a server filter without
 * a scheme has its language or pattern; a server filter with a scheme stays
 * as it is.
 */
export function inSchemes(server: readonly ServerFilter[], selector: readonly DocumentFilter[]): ServerFilter[] {
  const bare = server.filter((s) => s.scheme === undefined)
  const ours = selector.filter((f) =>
    bare.some((s) => ("language" in f ? s.language === f.language && s.pattern === undefined : s.pattern === f.pattern && s.language === undefined)),
  )
  return [...ours, ...server.filter((s) => s.scheme !== undefined)]
}

/** A `client/registerCapability` request's params, with each document selector in the client's schemes. */
export function registrationsInSchemes<P extends { registrations: { registerOptions?: unknown }[] }>(params: P, selector: readonly DocumentFilter[]): P {
  const registrations = params.registrations.map((r) => {
    const options = r.registerOptions as { documentSelector?: unknown } | undefined
    if (!Array.isArray(options?.documentSelector)) return r
    return { ...r, registerOptions: { ...options, documentSelector: inSchemes(options.documentSelector, selector) } }
  })
  return { ...params, registrations }
}

// ---------------------------------------------------------------------------
// Settings

/** One scope-by-scope reading of a setting, as `WorkspaceConfiguration.inspect` returns it. */
export interface Inspected {
  globalValue?: unknown
  workspaceValue?: unknown
  workspaceFolderValue?: unknown
}

export interface SettingsSource {
  /** `contributes.configuration.properties` of the manifest. */
  properties: Record<string, unknown>
  /** `capabilities.untrustedWorkspaces.restrictedConfigurations` of the manifest. */
  restricted: readonly string[]
  /** Reads `key` relative to the `turtle` section, e.g. `format.lineWidth`. */
  inspect(key: string): Inspected | undefined
  trusted: boolean
}

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v)

/**
 * Keys no setting has and that, assigned or descended into, reach an object's
 * prototype. `JSON.parse` keeps `"__proto__"` as an own key, and a
 * `turtle-lsp.json` or a workspace's settings come from any repository, so
 * the settings code skips these wherever it reads a key.
 */
const isUnsafeKey = (k: string): boolean => k === "__proto__" || k === "constructor" || k === "prototype"

/** `o`'s own entries without the unsafe keys. */
const entries = (o: Record<string, unknown>): [string, unknown][] => Object.entries(o).filter(([k]) => !isUnsafeKey(k))

/** The `turtle.*` settings that belong to the editor, not the server. */
const isClientSetting = (key: string): boolean => key.startsWith("server.") || key.startsWith("trace.")

/**
 * Restricted settings that `turtle-lsp.json` may set: in an untrusted
 * workspace the user's value, or the default, is always sent, so that the
 * workspace's file does not decide them either (the server reads the file
 * itself, and the user's settings go over it).
 */
const USER_ONLY_WHEN_UNTRUSTED = ["reasoning.rules"]

/**
 * The `turtle.*` settings to send the server, as nested objects. Only values
 * the user set go: an unset setting is left out, so `turtle-lsp.json` (which the
 * server reads first) decides it, not the default the manifest contributes. In
 * an untrusted workspace a restricted setting takes the user's value only,
 * `reasoning.rules` is always sent (the user's value or the default), and
 * network imports are off.
 */
export function settingsFrom(src: SettingsSource): Record<string, unknown> {
  const out: Record<string, unknown> = {}
  for (const full of Object.keys(src.properties)) {
    if (!full.startsWith("turtle.")) continue
    const key = full.slice("turtle.".length)
    if (isClientSetting(key)) continue
    const seen = src.inspect(key)
    const layers = [seen?.globalValue]
    if (src.trusted || !src.restricted.includes(full)) layers.push(seen?.workspaceValue, seen?.workspaceFolderValue)
    const set = layers.filter((v) => v !== undefined)
    if (set.length === 0) {
      const property = src.properties[full]
      if (!src.trusted && USER_ONLY_WHEN_UNTRUSTED.includes(key) && isObject(property)) put(out, key.split("."), property.default)
      continue
    }
    // Objects (the prefixes) merge across scopes; anything else takes the narrowest.
    const value = set.every(isObject) ? Object.fromEntries(set.flatMap(entries)) : set[set.length - 1]
    put(out, key.split("."), value)
  }
  if (!src.trusted) put(out, ["imports", "network"], false)
  return out
}

/**
 * The `workspace/didChangeConfiguration` params for `settings` (what
 * `settingsFrom` returns): the server reads them as the `turtle` section, and
 * that section replaces the settings it was started with.
 */
export function configurationChange(settings: Record<string, unknown>): { settings: { turtle: Record<string, unknown> } } {
  return { settings: { turtle: settings } }
}

/**
 * Reloads of `turtle-lsp.json`, one at a time in the order asked, so the
 * last save is the one in force: each reads the file with `read` (its
 * contents, or null when there is none) and hands that to `send`. A read
 * that fails sends null, as the server on the desktop counts a file it
 * cannot read as absent. Returns the function that asks for a reload, which
 * settles once it is done.
 */
export function settingsFileReloads<T>(read: () => Promise<T | null>, send: (file: T | null) => unknown): () => Promise<void> {
  let last = Promise.resolve()
  const reload = async (): Promise<void> => {
    let file: T | null
    try {
      file = await read()
    } catch {
      file = null
    }
    await send(file)
  }
  return () => (last = last.then(reload, reload))
}

/** Sets `value` at `path` in `target`, making the objects on the way; a path with an unsafe key sets nothing. */
function put(target: Record<string, unknown>, path: string[], value: unknown): void {
  if (path.some(isUnsafeKey)) return
  let at = target
  for (const step of path.slice(0, -1)) {
    const next = Object.hasOwn(at, step) ? at[step] : undefined
    at = isObject(next) ? next : (at[step] = {})
  }
  at[path[path.length - 1]] = value
}

// ---------------------------------------------------------------------------
// Starting and stopping

/** What `ServerHandle` needs of a `LanguageClient`. */
export interface ClientLike {
  start(): Promise<void>
  stop(): Promise<void>
}

/**
 * Owns the language client. Starting, restarting and stopping run one at a
 * time, in the order asked. A client that failed to start is dropped (it
 * cannot be stopped, and `stop()` throws unless it is running), and every
 * restart builds a new one.
 */
export class ServerHandle<C extends ClientLike> {
  private current: C | undefined = undefined
  private tail: Promise<void> = Promise.resolve()
  private disposed = false
  private readonly create: () => C | undefined

  /** `create` returns a new, not yet started client, or `undefined` (after telling the user why) when there is no server to run. */
  constructor(create: () => C | undefined) {
    this.create = create
  }

  /** The current client, running or still starting. */
  client(): C | undefined {
    return this.current
  }

  /** Settles when everything asked so far has finished. */
  idle(): Promise<void> {
    return this.tail
  }

  /** Starts the client unless there is one. Rejects when the start fails. */
  ensureStarted(): Promise<C | undefined> {
    return this.enqueue(async () => {
      if (this.disposed) return undefined
      return this.current ?? (await this.startNew())
    })
  }

  /** Stops the client, if any, and starts a new one. Rejects when the start fails. */
  restart(): Promise<C | undefined> {
    return this.enqueue(async () => {
      if (this.disposed) return undefined
      await this.stopCurrent()
      return this.startNew()
    })
  }

  /** Stops the client for good; later calls do nothing. */
  dispose(): Promise<void> {
    this.disposed = true
    return this.enqueue(() => this.stopCurrent())
  }

  private enqueue<T>(task: () => Promise<T>): Promise<T> {
    const run = this.tail.then(task)
    this.tail = run.then(
      () => undefined,
      () => undefined,
    )
    return run
  }

  private async startNew(): Promise<C | undefined> {
    const client = this.create()
    if (!client) return undefined
    this.current = client
    try {
      await client.start()
    } catch (err) {
      this.current = undefined
      await quietStop(client)
      throw err
    }
    return client
  }

  private async stopCurrent(): Promise<void> {
    const client = this.current
    this.current = undefined
    if (!client) return
    await quietStop(client)
  }
}

/** Stops `client`, ignoring the error of one that never ran or is already gone. */
async function quietStop(client: ClientLike): Promise<void> {
  try {
    await client.stop()
  } catch {
    // vscode-languageclient's stop() throws unless the client is running.
  }
}
