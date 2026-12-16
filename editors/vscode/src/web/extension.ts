// The browser entry (vscode.dev, github.dev): the server is turtle-lsp's
// engine in a web worker (worker.ts). It has no disk, so this side sends it
// the workspace's files (files.ts) and `turtle-lsp.json`'s bytes, which the
// engine reads as the server on the desktop reads the file.
// What the extension does with the client is in src/activate.ts, shared with
// the desktop entry.
import * as vscode from "vscode"
import { LanguageClient, State, type InitializeParams, type LanguageClientOptions } from "vscode-languageclient/browser"
import * as shared from "../activate"
import type { TurtleApi } from "../activate"
import { documentSelector, settingsFileReloads } from "../client"
import { workspaceFileSync } from "./files"
import { FILES, SETTINGS_FILE_TEXT } from "./handler"

export type { TurtleApi }

const SETTINGS_FILE = "turtle-lsp.json"

// The tsconfig has no DOM lib; the extension host has a Worker.
declare const Worker: new (url: string) => WebWorker
interface WebWorker {
  postMessage(message: unknown): void
  terminate(): void
}

/** The server worker, told where the engine is (worker.ts). */
function serverWorker(script: string, engine: string): WebWorker {
  const worker = new Worker(script)
  worker.postMessage(engine)
  return worker
}

/**
 * A client whose server runs in its own worker, ended when the client stops.
 * The client's own restarts (after a crash) reuse the worker, which takes a
 * new `initialize`.
 */
class WorkerClient extends LanguageClient {
  private readonly worker: WebWorker

  constructor(worker: WebWorker, options: LanguageClientOptions) {
    // Passed as is: the client checks a factory's result with `instanceof
    // Worker`, which the extension host's own Worker class fails.
    super("turtle", "Turtle", worker as never, options)
    this.worker = worker
  }

  // The client pulls diagnostics only for the documents it has open; the
  // embedded server has every workspace file open (the files sent from disk)
  // and pushes theirs when the client cannot pull, so a problem in a file
  // never opened is in the Problems panel.
  protected override fillInitializeParams(params: InitializeParams): void {
    super.fillInitializeParams(params)
    delete params.capabilities.textDocument?.diagnostic
  }

  // stop() ends the session (shutdown, exit) but leaves the worker running;
  // dispose() and the client's own shutdown on errors come through here too.
  override async stop(timeout?: number): Promise<void> {
    try {
      await super.stop(timeout)
    } finally {
      this.worker.terminate()
    }
  }
}

/**
 * The URI schemes the server serves: the workspace folders' (`vscode-vfs`
 * on github.dev, `file` for a local folder, `vscode-test-web` …), local
 * files and untitled documents. Not every scheme: `git:` (the old side of a
 * diff) and other extensions' virtual documents would be second copies.
 */
function schemes(): string[] {
  return [...new Set(["file", "untitled", ...(vscode.workspace.workspaceFolders ?? []).map((f) => f.uri.scheme)])]
}

/**
 * The bytes of `turtle-lsp.json` at the first workspace folder, null when
 * there is none. The engine reads them as the server on the desktop reads
 * the file; a read that fails is shown, and counts as no file.
 */
async function readSettingsFile(): Promise<Uint8Array | null> {
  const root = vscode.workspace.workspaceFolders?.[0]?.uri
  if (!root) return null
  try {
    return await vscode.workspace.fs.readFile(vscode.Uri.joinPath(root, SETTINGS_FILE))
  } catch (err) {
    if (err instanceof vscode.FileSystemError && err.code === "FileNotFound") return null
    void vscode.window.showWarningMessage(`turtle-lsp: ${SETTINGS_FILE}: ${err instanceof Error ? err.message : String(err)}`)
    throw err
  }
}

export async function activate(context: vscode.ExtensionContext): Promise<TurtleApi> {
  const script = vscode.Uri.joinPath(context.extensionUri, "out/web/worker.js").toString(true)
  const engine = vscode.Uri.joinPath(context.extensionUri, "out/web/engine.wasm").toString(true)
  let current: LanguageClient | undefined
  const files = workspaceFileSync(async (message) => {
    if (current?.isRunning()) await current.sendNotification(FILES, message)
  })
  const reloadSettings = settingsFileReloads(readSettingsFile, async (file) => {
    if (current?.isRunning()) await current.sendNotification(SETTINGS_FILE_TEXT, { bytes: file && [...file] })
  })
  context.subscriptions.push(files)
  const root = vscode.workspace.workspaceFolders?.[0]?.uri
  if (root) {
    const watcher = vscode.workspace.createFileSystemWatcher(new vscode.RelativePattern(root, SETTINGS_FILE))
    const reload = () => void reloadSettings()
    context.subscriptions.push(watcher, watcher.onDidCreate(reload), watcher.onDidChange(reload), watcher.onDidDelete(reload))
  }
  return shared.activate(context, {
    documentSelector: () => documentSelector(schemes()),
    filesSent: files.onDidSend,
    createClient: (options) => {
      const client = new WorkerClient(serverWorker(script, engine), options)
      current = client
      // Every start sends `turtle-lsp.json`, then every file (a new worker
      // has none; to the same worker, after the client's own restart, a file
      // sent again changes nothing): the files are read with the settings.
      client.onDidChangeState((e) => {
        if (e.newState === State.Running && current === client) void reloadSettings().finally(() => files.sendAll())
      })
      return client
    },
  })
}

export const deactivate = shared.deactivate
