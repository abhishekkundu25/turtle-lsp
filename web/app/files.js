// Reading files into the pages: the list picked in a dialog, the items
// dropped from the desktop and a folder opened in place all become
// `{ file, path }` entries (`path`: below the chosen folder, "/"-separated),
// under one set of limits so no folder can stall a tab.

/** The files a folder contributes, by extension; anything else is skipped. */
export const KNOWN = /\.(ttl|turtle|trig|nt|nq|rq|sparql|ru|jsonld|owl|rdf|ofn|owx)$/i

export const LIMITS = {
  files: 1000, // files taken in one import
  fileBytes: 10 * 1024 * 1024, // the largest file taken
  scan: 20_000, // entries looked at while walking, so a huge tree ends
  depth: 24, // folder levels walked
}

/** Folders never walked: hidden ones and dependencies. */
export const skipsFolder = (name) => name.startsWith(".") || name === "node_modules"

/** The files chosen in a dialog; a folder chosen keeps `webkitRelativePath`. */
export const picked = (list) => [...list].map((file) => ({ file, path: file.webkitRelativePath || file.name }))

const readEntries = (reader) => new Promise((res, rej) => reader.readEntries(res, rej))

/**
 * The files under the dropped `items` (DataTransferItems), folders walked.
 * Files inside folders are taken only when `KNOWN`; the others, and what the
 * walk gave up on (`limits.scan`, `limits.depth`), count in `skipped`.
 * @returns {Promise<{ entries: { file: File, path: string }[], skipped: number }>}
 */
export async function walkDropped(items, limits = LIMITS) {
  const entries = []
  let seen = 0
  let skipped = 0
  let truncated = false
  const walk = async (entry, depth, inFolder) => {
    seen++
    if (depth > limits.depth) return void (truncated = true)
    if (entry.isFile) {
      if (inFolder && !KNOWN.test(entry.name)) return void skipped++
      const file = await new Promise((res, rej) => entry.file(res, rej))
      entries.push({ file, path: entry.fullPath.replace(/^\//, "") })
    } else if (entry.isDirectory) {
      if (depth > 0 && skipsFolder(entry.name)) return
      const reader = entry.createReader()
      for (;;) {
        if (seen >= limits.scan) return void (truncated = true)
        const batch = await readEntries(reader)
        if (!batch.length) break
        for (const e of batch) {
          if (seen >= limits.scan) return void (truncated = true)
          await walk(e, depth + 1, true)
        }
      }
    }
  }
  for (const entry of [...items].map((i) => i.webkitGetAsEntry?.()).filter(Boolean)) {
    if (seen >= limits.scan) {
      truncated = true
      break
    }
    await walk(entry, 0, false)
  }
  return { entries, skipped: skipped + (truncated ? 1 : 0) }
}

/**
 * The known files under a directory handle (File System Access API), as
 * paths below `prefix`. Hidden folders and `node_modules` are not walked.
 * `skipped` is 1 when the walk gave up on part of the tree.
 * @returns {Promise<{ entries: { file: File, path: string, onDisk: true }[], skipped: number }>}
 */
export async function walkHandle(dir, prefix = "", limits = LIMITS) {
  const entries = []
  let seen = 0
  let deep = false
  let spent = false
  const walk = async (handle, base, depth) => {
    for await (const [name, h] of handle.entries()) {
      if (seen++ >= limits.scan) return void (spent = true)
      const path = base ? `${base}/${name}` : name
      if (h.kind === "directory") {
        if (skipsFolder(name)) continue
        if (depth >= limits.depth) {
          deep = true
          continue
        }
        await walk(h, path, depth + 1)
        if (spent) return
      } else if (KNOWN.test(name)) {
        entries.push({ file: await h.getFile(), path, onDisk: true })
      }
    }
  }
  await walk(dir, prefix, 0)
  return { entries, skipped: deep || spent ? 1 : 0 }
}

/**
 * Which `entries` to take: at most `limits.files` in all (`have` already
 * taken), none over `limits.fileBytes`, and with `onlyKnown` only those with a
 * known extension.
 * @returns {{ take: object[], skipped: number }}
 */
export function admit(entries, { limits = LIMITS, have = 0, onlyKnown = true } = {}) {
  const take = []
  let skipped = 0
  for (const e of entries) {
    if ((onlyKnown && !KNOWN.test(e.file.name)) || e.file.size > limits.fileBytes || have + take.length >= limits.files) skipped++
    else take.push(e)
  }
  return { take, skipped }
}

/** Why files are left out, for a note after `admit`. */
export const limitsNote = (limits = LIMITS) => `only Turtle, TriG, N-Triples, N-Quads, JSON-LD, RDF/XML (.owl, .rdf), OWL Functional (.ofn), OWL/XML (.owx) and SPARQL files up to ${limits.fileBytes / 1024 / 1024} MB are read, at most ${limits.files}`

/**
 * The text of a fetch `response`, read as it arrives; null (and the rest not
 * read) when it is longer than `max` bytes, whatever its `content-length` says.
 */
export async function readTextCapped(response, max = LIMITS.fileBytes) {
  const declared = Number(response.headers.get("content-length"))
  if (Number.isFinite(declared) && declared > max) {
    await response.body?.cancel().catch(() => {})
    return null
  }
  if (!response.body) {
    const text = await response.text()
    return new TextEncoder().encode(text).length > max ? null : text
  }
  const reader = response.body.getReader()
  const chunks = []
  let size = 0
  for (;;) {
    const { done, value } = await reader.read()
    if (done) break
    size += value.byteLength
    if (size > max) {
      await reader.cancel().catch(() => {})
      return null
    }
    chunks.push(value)
  }
  const bytes = new Uint8Array(size)
  let at = 0
  for (const c of chunks) (bytes.set(c, at), (at += c.byteLength))
  return new TextDecoder().decode(bytes)
}

/**
 * The text of a local `file` (a Blob) as UTF-8, its byte order mark dropped
 * as `file.text()` drops it. Throws when the bytes are not UTF-8, as the
 * native checker refuses such a file, where `file.text()` would put U+FFFD
 * in place of the bad bytes.
 */
export async function readUtf8(file) {
  const bytes = new Uint8Array(await file.arrayBuffer())
  try {
    return new TextDecoder("utf-8", { fatal: true }).decode(bytes)
  } catch {
    throw new Error(`not valid UTF-8 (first bad byte at offset ${firstBadByte(bytes)})`)
  }
}

// The offset of the first byte not in valid UTF-8: the lossy text up to its
// first U+FFFD that the bytes do not spell out, measured in UTF-8 bytes.
function firstBadByte(bytes) {
  let at = 0
  for (const ch of new TextDecoder("utf-8", { ignoreBOM: true }).decode(bytes)) {
    const cp = ch.codePointAt(0)
    if (cp === 0xfffd && !(bytes[at] === 0xef && bytes[at + 1] === 0xbf && bytes[at + 2] === 0xbd)) return at
    at += cp < 0x80 ? 1 : cp < 0x800 ? 2 : cp < 0x10000 ? 3 : 4
  }
  return at
}

/** What to do on reopening a linked folder, given the last disk text, the buffer and the new disk text. */
export function refreshed({ disk, live, now }) {
  if (live === disk) return "take"
  if (now === disk) return "keep"
  return now === live ? "same" : "conflict"
}
