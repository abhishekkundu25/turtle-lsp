// Keeping the editor's workspace: which tab may write it, and what to write.
//
// Only one tab owns the workspace (`claim`); a second tab shows what was
// kept but never writes, so two tabs cannot overwrite each other. The owner
// writes only what changed: the files touched since the last write (with the
// revision it last saw of each) and the layout when that was touched.
//
// The store is the one place that knows both: whether this tab may write
// (`ownership`) and how much of its work is kept (`state`).

import * as db from "./store.js"

export const LOCK = "rdf-editor-workspace"

/**
 * Take the workspace for this tab. `owner: false` means another tab has it;
 * this tab waits, and `onOwn` runs when it gets the workspace: the other tab
 * went, or handed it over. `ask()` asks the owner to hand it over: the owner
 * runs `onLose({ asked: true })`, which resolves to whether it wrote what was
 * waiting and stopped writing. Then it answers "handed-over" and this tab
 * takes the workspace; else it keeps it and answers "refused", and `ask()`
 * resolves to false. An owner that does not answer in `wait` ms loses the
 * workspace anyway: it gets `onLose({ asked: false })` and must not write,
 * since this tab may have read the workspace already.
 * Where locks do not exist the tab owns the workspace, as before.
 * @returns {Promise<{ owner: boolean, ask: () => Promise<boolean> }>}
 */
export function claim({ locks = globalThis.navigator?.locks, name = LOCK, onOwn = () => {}, onLose = async () => true, wait = 3000 } = {}) {
  if (!locks?.request) return Promise.resolve({ owner: true, ask: async () => true })
  const channel = new BroadcastChannel(name)
  let owner = false
  let handing = false // answering a "hand-over"
  let queued = null // aborts this tab's place in the queue
  let answered = () => {}
  const hold = () => new Promise(() => {})
  // A held lock that ends is stolen (`ask` in another tab): this tab owns
  // nothing now. One that never held it was only taken out of the queue.
  function request(options) {
    let mine = false
    const take = () => ((mine = owner = true), (queued = null), onOwn(), hold())
    locks.request(name, options, take).catch(() => mine && lose())
  }
  async function lose() {
    if (!owner) return
    owner = false
    await onLose({ asked: false })
    queue()
  }
  function queue() {
    queued = new AbortController()
    request({ signal: queued.signal })
  }
  channel.onmessage = async ({ data }) => {
    if (data === "hand-over" && owner && !handing) {
      handing = true
      const done = await onLose({ asked: true })
      handing = false
      if (done && owner) ((owner = false), queue())
      channel.postMessage(done ? "handed-over" : "refused")
    } else if (data === "handed-over" || data === "refused") answered(data)
  }
  async function ask() {
    if (owner) return true
    const answer = new Promise((r) => (answered = r))
    channel.postMessage("hand-over")
    const reply = await Promise.race([answer, new Promise((r) => setTimeout(r, wait))])
    answered = () => {}
    if (owner) return true
    if (reply === "refused") return false
    queued?.abort()
    request({ steal: true })
    return true
  }
  return new Promise((resolve) => {
    locks
      .request(name, { ifAvailable: true }, (lock) => {
        if (!lock) return (queue(), resolve({ owner: false, ask }))
        owner = true
        resolve({ owner: true, ask })
        return hold()
      })
      .catch(() => (owner ? lose() : resolve({ owner: true, ask })))
  })
}

/**
 * @typedef {object} Source what the store writes, asked for at write time
 * @property {(path: string) => ({ text: string, disk?: string | null } | null)} file a file now, or null if it is gone
 * @property {() => object} layout the layout record (folders, tabs, settings...)
 */

/**
 * `ownership`: "owner" writes; "releasing" writes what waits for another tab
 * and takes no edits from the editor; "reader" writes nothing.
 * `state`, from the facts: "readonly" (a reader), "saving", "error" (the last
 * write was refused), "conflict" (files someone else changed meanwhile: their
 * text here is not kept, until the workspace is read again or a later write
 * of them succeeds), "pending" or "clean".
 * @param {object} o
 * @param {Source} o.source
 * @param {string} [o.name] the database name
 * @param {number} [o.version] the database version
 * @param {number} [o.delay] ms after the last change before writing
 * @param {number} [o.maxWait] ms after the first change at the latest
 * @param {(state: "clean" | "pending" | "saving" | "error" | "conflict" | "readonly") => void} [o.onState]
 * @param {(ownership: "owner" | "releasing" | "reader") => void} [o.onOwnership]
 */
export function createWorkspaceStore({ source, name = db.NAME, version = db.VERSION, delay = 300, maxWait = 2000, onState = () => {}, onOwnership = () => {} }) {
  const revs = new Map() // path -> the revision last read or written
  const dirty = new Set()
  const sending = new Set() // the files of the write under way
  const conflicts = new Set()
  let layoutDirty = false
  let failed = false
  let ownership = "owner"
  let state = "clean"
  let timer = null
  let first = 0 // when the oldest unwritten change was made
  let writing = null

  const waiting = () => dirty.size > 0 || layoutDirty
  const kept = () => !failed && !conflicts.size
  function update() {
    const s = ownership === "reader" ? "readonly" : writing ? "saving" : failed ? "error" : conflicts.size ? "conflict" : waiting() ? "pending" : "clean"
    if (s === state) return
    state = s
    onState(s)
  }
  function own(o) {
    if (o !== ownership) ((ownership = o), onOwnership(o))
    if (o === "reader") clearTimeout(timer)
    update()
  }
  const arm = () => {
    clearTimeout(timer)
    const wait = Math.max(0, Math.min(delay, first + maxWait - Date.now()))
    timer = setTimeout(flush, wait)
  }
  const changed = () => {
    if (!first) first = Date.now()
    arm()
    update()
  }

  /** The kept workspace as `{ files: [{ path, text, disk }], ...layout }`, or null. What this tab had not kept goes. */
  async function load() {
    const kept = await db.readAll(name, version)
    revs.clear()
    dirty.clear()
    conflicts.clear()
    layoutDirty = failed = false
    first = 0
    clearTimeout(timer)
    update()
    if (!kept) return null
    for (const f of kept.files) revs.set(f.path, f.rev ?? 1)
    const { pending, ...layout } = kept.layout
    if (pending) {
      for (const f of [...pending.put, ...pending.del]) {
        revs.set(f.path, f.rev)
        dirty.add(f.path)
      }
      kept.files = kept.files.filter((f) => !dirty.has(f.path)).concat(pending.put)
      layoutDirty = true
      changed()
    }
    return { ...layout, files: kept.files.map(({ path, text, disk }) => ({ path, text, disk })) }
  }

  // One transaction with what changed now. A refused write keeps its changes
  // waiting; a conflict keeps the files of the write as conflicts (nothing of
  // it was written).
  async function write(leaving) {
    const paths = [...dirty]
    const withLayout = layoutDirty
    const put = []
    const del = []
    for (const path of paths) {
      const f = source.file(path)
      if (f) put.push({ path, text: f.text, disk: f.disk, rev: revs.get(path) ?? 0 })
      else if (revs.has(path)) del.push({ path, rev: revs.get(path) })
    }
    // A page that is going away cannot wait for revision checks. Keep the
    // batch with the layout and let the next owner run those checks.
    if (leaving && paths.length && kept()) {
      const tx = (await db.open(name, version)).transaction("meta", "readwrite")
      tx.objectStore("meta").put({ ...source.layout(), pending: { put, del } }, "layout")
      tx.commit()
      return
    }
    const req = { put, del, layout: withLayout ? source.layout() : undefined }
    dirty.clear()
    layoutDirty = false
    first = 0
    for (const p of paths) sending.add(p)
    let result
    try {
      writing = db.write(req, name, version)
      update()
      result = await writing
    } finally {
      writing = null
      for (const p of paths) sending.delete(p)
      if (!result) {
        failed = true
        for (const p of paths) dirty.add(p)
        layoutDirty ||= withLayout
        update()
      }
    }
    failed = !result.ok
    if (!result.ok) for (const p of paths) dirty.add(p)
    else if (result.conflicts.length) for (const p of paths) conflicts.add(p)
    else {
      for (const [path, rev] of result.revs) revs.set(path, rev)
      for (const { path } of del) revs.delete(path)
      for (const p of paths) conflicts.delete(p)
    }
    if (!result.ok || result.conflicts.length) layoutDirty ||= withLayout
    // Changes made meanwhile wait for their turn.
    if (ownership !== "reader" && result.ok && waiting()) ((first ||= Date.now()), arm())
    update()
  }

  /** Write what changed now; whether everything written so far is kept. */
  async function flush(leaving = false) {
    clearTimeout(timer)
    if (ownership === "reader") return false
    if (writing) {
      await writing
      return waiting() ? flush() : kept()
    }
    if (waiting()) await write(leaving)
    return kept()
  }

  /**
   * Another tab takes the workspace: write everything that waits, also what
   * comes in meanwhile, then write nothing. Whether all of it is kept; if not,
   * this tab owns the workspace again, with what it did not keep.
   */
  async function release() {
    if (ownership !== "owner") return false
    own("releasing")
    while (ownership === "releasing" && (waiting() || writing) && (await flush()));
    const done = ownership === "releasing" && kept() && !waiting()
    if (ownership === "releasing") own(done ? "reader" : "owner")
    return done
  }

  return {
    load,
    flush,
    release,
    /** The text or `disk` of `path` changed, or the file was made or removed. */
    touch(path) {
      if (ownership === "reader") return
      dirty.add(path)
      changed()
    },
    /** Folders, tabs, settings... changed. */
    touchLayout() {
      if (ownership === "reader") return
      layoutDirty = true
      changed()
    },
    /** A tab that does not own the workspace never writes; what it had not kept stays listed in `unsaved`. */
    setReadOnly(on) {
      own(on ? "reader" : "owner")
      if (!on && waiting()) arm()
    },
    get state() {
      return state
    },
    get ownership() {
      return ownership
    },
    /** Whether the editor may change the workspace. */
    get writable() {
      return ownership === "owner"
    },
    get conflicts() {
      return [...conflicts]
    },
    /** Leaving would lose changes. An owner's pending write can still flush on pagehide. */
    get atRisk() {
      return !kept() || (!this.writable && this.unsaved.length > 0)
    },
    /** The files whose text here is not kept: waiting, being written, refused or in conflict. */
    get unsaved() {
      return [...new Set([...dirty, ...sending, ...conflicts])]
    },
  }
}
