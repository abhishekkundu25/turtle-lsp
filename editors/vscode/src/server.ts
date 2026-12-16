// Whether the desktop extension runs a server, and which binary. It does not import
// `vscode`, so Node tests it directly (test/find-server.test.mjs).
import * as nodePath from "node:path"

/** The file-system calls `findServer` makes; tests pass a stub. */
export interface ServerFs {
  existsSync(p: string): boolean
  /** Resolves symlinks; when absent, paths are compared as given. */
  realpathSync?(p: string): string
}

/** The part of `node:path` that `findServer` uses. */
export type PathApi = Pick<typeof nodePath, "resolve" | "relative" | "isAbsolute" | "join" | "sep" | "delimiter">

export interface FindServerOptions {
  /** `turtle.server.path`, as the user set it (may be empty). */
  configured?: string
  /** `turtle-lsp` or `turtle-lsp.exe`. */
  exe: string
  /** Where the .vsix bundles the server, then where a repository checkout builds it. */
  candidates: string[]
  /** The `PATH` variable. */
  pathEnv?: string
  /** Whether VS Code trusts the workspace. */
  trusted: boolean
  /** Directories of the open workspace folders. */
  workspaceFolders: string[]
  fs: ServerFs
  /** `node:path` (or its `win32` or `posix` flavour); default: the host's. */
  path?: PathApi
}

export type FoundServer = { command: string } | { error: string }

const NOT_FOUND = "turtle-lsp binary not found. Set `turtle.server.path`, or build it with `cargo build --release`."

/**
 * Picks the binary to run. A configured path is used as it is, or reported
 * when it is relative or missing (never silently replaced by another binary).
 * Otherwise the first of the bundled and checkout candidates, then the
 * absolute `PATH` entries, that exists. A relative or empty `PATH` entry means
 * the current directory, which is the workspace for a spawned process, so it
 * is never used. In an untrusted workspace nothing inside a workspace folder
 * runs.
 */
export function findServer(opts: FindServerOptions): FoundServer {
  const p = opts.path ?? nodePath
  const real = (file: string): string => {
    try {
      return opts.fs.realpathSync ? opts.fs.realpathSync(file) : file
    } catch {
      return file
    }
  }
  const folders = opts.workspaceFolders.map((f) => p.resolve(f))
  const inWorkspace = (file: string): boolean => {
    const target = real(p.resolve(file))
    return folders.some((folder) => {
      for (const root of new Set([folder, real(folder)])) {
        const rel = p.relative(root, target)
        if (rel !== "" && rel !== ".." && !rel.startsWith(`..${p.sep}`) && !p.isAbsolute(rel)) return true
      }
      return false
    })
  }
  const refused = (file: string): boolean => !opts.trusted && inWorkspace(file)

  const configured = opts.configured?.trim()
  if (configured) {
    if (!p.isAbsolute(configured)) return { error: `turtle.server.path must be an absolute path, not "${configured}".` }
    if (!opts.fs.existsSync(configured)) return { error: `turtle.server.path does not exist: ${configured}` }
    if (refused(configured)) {
      return { error: `turtle.server.path is inside the workspace, which is not trusted: ${configured}` }
    }
    return { command: configured }
  }

  const onPath = (opts.pathEnv ?? "")
    .split(p.delimiter)
    .filter((dir) => dir !== "" && p.isAbsolute(dir))
    .map((dir) => p.join(dir, opts.exe))
  for (const file of [...opts.candidates, ...onPath]) {
    if (opts.fs.existsSync(file) && !refused(file)) return { command: file }
  }
  return { error: NOT_FOUND }
}

// ---------------------------------------------------------------------------
// Virtual workspaces

/** A workspace folder's URI, in parts (`vscode.Uri` fields). */
export interface FolderUri {
  scheme: string
  authority: string
  path: string
  /** The folder's name in the workspace. */
  name: string
}

/** What to tell the user about folders the desktop server cannot read. */
export interface VirtualNotice {
  message: string
  /** Passed to `git.clone`: the repository's clone URL, when known. */
  cloneUrl?: string
  /** Where the folder opens in the browser, whose entry serves virtual files. */
  browserUrl: string
}

export interface WorkspacePlan {
  /** Whether to run the native server (for the `file` folders and untitled documents). */
  runServer: boolean
  /** The schemes of the folders the server does not read; empty when none. */
  unserved: string[]
  notice?: VirtualNotice
}

/** The repository host of a GitHub Repositories or Azure Repos folder (`vscode-vfs://github+ref/owner/repo`). */
function vfsHost(folder: FolderUri): string | undefined {
  if (folder.scheme !== "vscode-vfs") return undefined
  const host = folder.authority.split("+")[0]
  return host === "github" || host === "azurerepos" ? host : undefined
}

/**
 * Whether the desktop entry runs its server, from the workspace folders as
 * its extension host sees them. The binary reads files from disk, which a
 * folder on a virtual file system (`vscode-vfs:` for GitHub Repositories) is
 * not. Remote windows (SSH, WSL, containers, Codespaces) run this entry on
 * the remote machine, where their folders are `file:` URIs, so they count as
 * on disk.
 *
 * - No folders, or every folder `file:`: run the server, say nothing.
 * - Every folder virtual: no server, not even for untitled documents (they
 *   would check without the workspace around them); say the folder must be
 *   on disk.
 * - Some of each: run the server for the `file:` folders and untitled
 *   documents; say the virtual folders are not checked.
 */
export function planWorkspace(folders: readonly FolderUri[]): WorkspacePlan {
  const virtual = folders.filter((f) => f.scheme !== "file")
  if (virtual.length === 0) return { runServer: true, unserved: [] }
  const first = virtual[0]
  const host = vfsHost(first)
  const repo = first.path.replace(/^\/+|\/+$/g, "")
  const cloneUrl = host === "github" && /^[^/]+\/[^/]+$/.test(repo) ? `https://github.com/${repo}.git` : undefined
  const browserUrl = host && repo ? `https://vscode.dev/${host}/${repo}` : "https://vscode.dev"
  const all = virtual.length === folders.length
  const names = virtual.map((f) => f.name).join(", ")
  const one = virtual.length === 1
  const [it, folder, is] = one ? ["it", "folder", "is"] : ["them", "folders", "are"]
  const why = all ? `Turtle features need the ${folder} on disk.` : `Turtle features need the ${folder} on disk, so ${names} ${is} not checked.`
  const message = `${why} Clone ${it}, or open ${it} in vscode.dev or github.dev, where they run in the browser.`
  return {
    runServer: !all,
    unserved: [...new Set(virtual.map((f) => f.scheme))],
    notice: { message, browserUrl, ...(cloneUrl ? { cloneUrl } : {}) },
  }
}

/**
 * Whether the server started for the folders `before` must restart for the
 * folders `after`: it reads its roots once, when it starts. So when the
 * ordered list of folders on disk changes, or whether a server runs at all.
 */
export function restartFor(before: readonly FolderUri[], after: readonly FolderUri[]): boolean {
  const onDisk = (folders: readonly FolderUri[]) => JSON.stringify(folders.filter((f) => f.scheme === "file").map((f) => [f.authority, f.path]))
  return onDisk(before) !== onDisk(after) || planWorkspace(before).runServer !== planWorkspace(after).runServer
}
