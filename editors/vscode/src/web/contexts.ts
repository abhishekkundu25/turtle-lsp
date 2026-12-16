// The JSON-LD contexts the workspace's documents name, for the browser entry
// (files.ts). The server worker has no disk, so it reads a local context
// (`"@context": "ctx.json"`) only when it has the file: the extension reads
// the files a document's `@context` and `@import` entries name, inside the
// workspace folders and within the read budget, and sends them with it. The
// worker opens them as JSON-LD and keeps their diagnostics (layers.ts,
// handler.ts). No VS Code here; files.ts passes the reads.
import { gather, type Io, type Read, type Room, type Skipped } from "./budget.ts"

/** A file sent only as a JSON-LD context: a `.json` name, in any letter case. */
export const isContextFile = (uri: string): boolean => /\.json$/i.test(uri)

/**
 * The URIs of the string-valued `@context` and `@import` entries anywhere in
 * a JSON text, resolved against `uri`, without a fragment. None when the
 * text is not JSON.
 */
export function contextRefs(text: string, uri: string): string[] {
  if (!/^\s*[{[]/.test(text)) return []
  let json: unknown
  try {
    json = JSON.parse(text)
  } catch {
    return []
  }
  const refs = new Set<string>()
  const add = (ref: unknown): void => {
    if (typeof ref !== "string") return
    try {
      const url = new URL(ref, uri)
      url.hash = ""
      refs.add(url.href)
    } catch {}
  }
  const walk = (v: unknown): void => {
    if (Array.isArray(v)) return v.forEach(walk)
    if (v === null || typeof v !== "object") return
    for (const [key, value] of Object.entries(v)) {
      if (key === "@context") (Array.isArray(value) ? value : [value]).forEach(add)
      else if (key === "@import") add(value)
      walk(value)
    }
  }
  walk(json)
  return [...refs]
}

export interface Contexts extends Skipped {
  /** The contexts read, in the order they were found. */
  files: Read<string>[]
  read: number
  /** Every context named inside the workspace folders, read or not. */
  named: string[]
}

/**
 * Reads the contexts `refs` names that are inside one of `folders` and not
 * `sent`, within `room`, then the contexts those name in turn, each once.
 * Returns them, every local context named, and how many were read and why
 * the rest were not.
 */
export async function withContexts(refs: Iterable<string>, io: Io<string>, room: Room, folders: readonly string[], sent: (uri: string) => boolean): Promise<Contexts> {
  const roots = folders.map((f) => (f.endsWith("/") ? f : `${f}/`))
  const named = new Set<string>()
  const out: Contexts = { files: [], read: 0, tooBig: 0, tooMany: 0, unreadable: 0, named: [] }
  let left = { ...room }
  let next = [...refs]
  while (next.length) {
    const fresh: string[] = []
    for (const uri of next) {
      if (named.has(uri) || !roots.some((r) => uri.startsWith(r))) continue
      named.add(uri)
      if (!sent(uri)) fresh.push(uri)
    }
    const batch: Read<string>[] = []
    const tally = await gather(fresh, io, left, async (files) => void batch.push(...files))
    out.read += tally.read
    out.tooBig += tally.tooBig
    out.tooMany += tally.tooMany
    out.unreadable += tally.unreadable
    left = { files: left.files - batch.length, bytes: left.bytes - batch.reduce((n, f) => n + f.bytes, 0) }
    out.files.push(...batch)
    next = batch.flatMap((f) => contextRefs(f.text, f.uri))
  }
  out.named = [...named]
  return out
}
