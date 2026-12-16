// The browser entry's read budget (src/web/budget.ts): which workspace files
// are read, decided from their sizes before any is read, and how many reads
// run at once.
import { test } from "node:test"
import assert from "node:assert/strict"
import { CHUNK, CONCURRENCY, choose, gather, mapBounded } from "../src/web/budget.ts"
import { URI } from "vscode-uri"
import { minimatch } from "minimatch"
import { CONTEXT_GLOB, contextRefs, isContextFile, spelled, withContexts } from "../src/web/contexts.ts"

const MB = 1024 * 1024
const ROOM = { files: 2000, bytes: 50 * MB }

/** A fake disk: `sizes` by name (a missing name fails its stat), with every stat and read recorded. */
function disk(sizes, { unreadable = [] } = {}) {
  const log = []
  let inFlight = 0
  let peak = 0
  const io = {
    async size(uri) {
      log.push(["size", uri])
      if (!(uri in sizes)) throw new Error("no such file")
      return sizes[uri]
    },
    async read(uri) {
      log.push(["read", uri])
      peak = Math.max(peak, ++inFlight)
      await new Promise((resolve) => setTimeout(resolve, 1))
      inFlight--
      return unreadable.includes(uri) ? undefined : { text: uri, bytes: sizes[uri] }
    },
  }
  return { io, log, reads: () => log.filter(([op]) => op === "read").map(([, uri]) => uri), peak: () => peak }
}

async function run(uris, d, room = ROOM) {
  const batches = []
  const tally = await gather(uris, d.io, room, async (batch) => {
    batches.push(batch.map((f) => f.uri))
  })
  return { tally, batches }
}

test("choose: files are taken in order while they fit, a too-large one is skipped and a later small one still fits", () => {
  assert.deepEqual(choose([10, 100, 20, undefined, 5], { files: 10, bytes: 40 }), { read: [0, 2, 4], tooBig: 1, tooMany: 0, unreadable: 1 })
})

test("choose: past the file count, the rest are counted too many", () => {
  assert.deepEqual(choose([1, 1, 1, 1], { files: 2, bytes: 100 }), { read: [0, 1], tooBig: 0, tooMany: 2, unreadable: 0 })
})

test("a file over the remaining budget is never read", async () => {
  const d = disk({ "a.ttl": 10 * MB, "dump.nt": 60 * MB, "b.ttl": 1 * MB })
  const { tally } = await run(["a.ttl", "dump.nt", "b.ttl"], d)
  assert.ok(!d.reads().includes("dump.nt"))
  assert.deepEqual(tally, { read: 2, tooBig: 1, tooMany: 0, unreadable: 0 })
})

test("every size is known before the first read, and no read is made past the budget", async () => {
  // 200 files of 1 MB: only 50 fit in 50 MB, so only 50 are read (the chunk of 200 is never read whole).
  const sizes = Object.fromEntries(Array.from({ length: 200 }, (_, i) => [`f${i}.ttl`, MB]))
  const d = disk(sizes)
  const { tally } = await run(Object.keys(sizes), d)
  const firstRead = d.log.findIndex(([op]) => op === "read")
  assert.equal(d.log.slice(firstRead).filter(([op]) => op === "size").length, 0)
  assert.equal(d.reads().length, 50)
  assert.deepEqual(tally, { read: 50, tooBig: 150, tooMany: 0, unreadable: 0 })
})

test("at most 2,000 files are read, the rest counted past the file limit", async () => {
  const sizes = Object.fromEntries(Array.from({ length: 2100 }, (_, i) => [`f${i}.ttl`, 10]))
  const d = disk(sizes)
  const { tally, batches } = await run(Object.keys(sizes), d)
  assert.equal(d.reads().length, 2000)
  assert.deepEqual(tally, { read: 2000, tooBig: 0, tooMany: 100, unreadable: 0 })
  assert.ok(batches.every((b) => b.length <= CHUNK))
  assert.equal(batches.flat().length, 2000)
})

test("reads never run more than CONCURRENCY at once", async () => {
  const sizes = Object.fromEntries(Array.from({ length: 300 }, (_, i) => [`f${i}.ttl`, 10]))
  const d = disk(sizes)
  await run(Object.keys(sizes), d)
  assert.equal(d.reads().length, 300)
  assert.ok(d.peak() <= CONCURRENCY, `peak ${d.peak()} > ${CONCURRENCY}`)
  assert.ok(d.peak() > 1, "reads run concurrently")
})

test("mapBounded keeps the order and the bound", async () => {
  let inFlight = 0
  let peak = 0
  const out = await mapBounded([5, 1, 3, 2, 4], 2, async (n) => {
    peak = Math.max(peak, ++inFlight)
    await new Promise((resolve) => setTimeout(resolve, n))
    inFlight--
    return n * 10
  })
  assert.deepEqual(out, [50, 10, 30, 20, 40])
  assert.equal(peak, 2)
})

test("a stat failure counts as unreadable and the file is not read", async () => {
  const d = disk({ "a.ttl": 10 })
  const { tally } = await run(["a.ttl", "gone.ttl"], d)
  assert.deepEqual(d.reads(), ["a.ttl"])
  assert.deepEqual(tally, { read: 1, tooBig: 0, tooMany: 0, unreadable: 1 })
})

test("a read failure (not UTF-8) counts as unreadable", async () => {
  const d = disk({ "a.ttl": 10, "latin1.ttl": 10 }, { unreadable: ["latin1.ttl"] })
  const { tally, batches } = await run(["a.ttl", "latin1.ttl"], d)
  assert.deepEqual(batches, [["a.ttl"]])
  assert.deepEqual(tally, { read: 1, tooBig: 0, tooMany: 0, unreadable: 1 })
})

test("a file larger when read than its stat said, past what is left, is dropped as too big", async () => {
  const d = disk({ "a.ttl": 10 })
  d.io.size = async () => 10
  d.io.read = async () => ({ text: "x", bytes: 1000 })
  const { tally, batches } = await run(["a.ttl"], d, { files: 10, bytes: 100 })
  assert.deepEqual(batches, [])
  assert.deepEqual(tally, { read: 0, tooBig: 1, tooMany: 0, unreadable: 0 })
})

test("a watched change uses the room left: a file that no longer fits is not read", async () => {
  const d = disk({ "a.ttl": 5 * MB })
  const { tally } = await run(["a.ttl"], d, { files: 1, bytes: 4 * MB })
  assert.deepEqual(d.reads(), [])
  assert.deepEqual(tally, { read: 0, tooBig: 1, tooMany: 0, unreadable: 0 })
})

// The JSON-LD contexts a document names (src/web/contexts.ts), read through
// a fake workspace: `files` by URI, under the folder W.
const W = "vscode-test-web://mount"
function workspace(files) {
  const log = []
  const io = {
    async size(uri) {
      if (!(uri in files)) throw new Error("no such file")
      return Buffer.byteLength(files[uri])
    },
    async read(uri) {
      log.push(uri)
      return { text: files[uri], bytes: Buffer.byteLength(files[uri]) }
    },
  }
  return { io, reads: () => log }
}
const contexts = (files, doc, room = ROOM, sent = () => false) => {
  const w = workspace(files)
  return withContexts(contextRefs(files[doc], doc), w.io, room, [W], sent).then((found) => ({ found, reads: w.reads() }))
}

test("a JSON context that a document names is read with it, within the budget", async () => {
  const files = {
    [`${W}/a.jsonld`]: '{ "@context": "ctx.json", "@id": "urn:a", "label": "A" }',
    [`${W}/ctx.json`]: '{ "@context": { "label": "urn:p" } }',
    [`${W}/package.json`]: '{ "name": "x" }',
  }
  const { found, reads } = await contexts(files, `${W}/a.jsonld`)
  assert.deepEqual(found.files.map((f) => [f.uri, f.text]), [[`${W}/ctx.json`, files[`${W}/ctx.json`]]])
  assert.deepEqual(reads, [`${W}/ctx.json`])
  assert.equal(found.read, 1)
  // One already sent is named, and not read again.
  const again = await contexts(files, `${W}/a.jsonld`, ROOM, (uri) => uri === `${W}/ctx.json`)
  assert.deepEqual([again.found.files, again.reads, again.found.named], [[], [], [`${W}/ctx.json`]])
})

test("a context's own @import is followed once, and a cycle ends", async () => {
  const files = {
    [`${W}/a.jsonld`]: '{ "@context": ["one.json", "one.json#x"], "@id": "urn:a" }',
    [`${W}/one.json`]: '{ "@context": { "@import": "two.json", "a": "urn:a" } }',
    [`${W}/two.json`]: '{ "@context": { "@import": "one.json", "b": "urn:b" } }',
  }
  const { found, reads } = await contexts(files, `${W}/a.jsonld`)
  assert.deepEqual(reads, [`${W}/one.json`, `${W}/two.json`])
  assert.deepEqual(found.files.map((f) => f.uri), reads)
})

test("a context past the budget is counted with the skipped files", async () => {
  const files = {
    [`${W}/a.jsonld`]: '{ "@context": ["small.json", "big.json", "third.json", "fourth.json"] }',
    [`${W}/small.json`]: '{ "@context": {} }',
    [`${W}/big.json`]: `{ "@context": { "x": "${"y".repeat(100)}" } }`,
    [`${W}/third.json`]: '{ "@context": {} }',
    [`${W}/fourth.json`]: '{ "@context": {} }',
  }
  // Two files and 50 bytes: big.json is past the bytes, fourth.json past the files.
  const { found, reads } = await contexts(files, `${W}/a.jsonld`, { files: 2, bytes: 50 })
  assert.deepEqual(reads, [`${W}/small.json`, `${W}/third.json`])
  assert.deepEqual([found.read, found.tooBig, found.tooMany, found.unreadable], [2, 1, 1, 0])
})

test("the browser sends every local file a document's contexts reach, and only those", async () => {
  const doc = `${W}/data/a.jsonld`
  // Each shape of reference, the document's text, and the files read for it, by name under W.
  const cases = [
    ["a string", { "@context": "ctx.json" }, ["data/ctx.json"]],
    ["an array", { "@context": ["ctx.json", { "x": "urn:x" }, "other.json"] }, ["data/ctx.json", "data/other.json"]],
    ["a nested object with @context", { "@graph": [{ "@context": "ctx.json", "@id": "urn:n" }] }, ["data/ctx.json"]],
    ["@import", { "@context": { "@import": "ctx.json" } }, ["data/ctx.json"]],
    ["a relative path up one folder", { "@context": "../shared.json" }, ["shared.json"]],
    ["a URL outside the workspace", { "@context": ["https://schema.org/", "file:///etc/ctx.json"] }, []],
    ["a missing file", { "@context": "missing.json" }, []],
    ["text that is not JSON", "@prefix ex: <http://example.org/> .", []],
    ["a value that is not a string", { "@context": 3, "x": "ctx.json" }, []],
    ["JSON nested deeper than the call stack", `${"[".repeat(100000)}{ "@context": "ctx.json" }${"]".repeat(100000)}`, ["data/ctx.json"]],
    // Named as written, read under the URI VS Code gives the file (its
    // watcher's and findFiles' spelling): every character but a letter, a
    // digit, -._~ and / escaped.
    ["names VS Code escapes", { "@context": ["a@b.json", "a+b.json", "a[1].json", "a!b.json", "a%40b.json"] }, ["data/a%40b.json", "data/a%2Bb.json", "data/a%5B1%5D.json", "data/a%21b.json"]],
    ["an upper-case .JSON", { "@context": "CTX.JSON" }, ["data/CTX.JSON"]],
  ]
  const disk = {
    [`${W}/data/ctx.json`]: '{ "@context": {} }',
    [`${W}/data/other.json`]: '{ "@context": {} }',
    [`${W}/shared.json`]: '{ "@context": {} }',
    [`${W}/package.json`]: "{}",
    [`${W}/data/a%40b.json`]: '{ "@context": {} }',
    [`${W}/data/a%2Bb.json`]: '{ "@context": {} }',
    [`${W}/data/a%5B1%5D.json`]: '{ "@context": {} }',
    [`${W}/data/a%21b.json`]: '{ "@context": {} }',
    [`${W}/data/CTX.JSON`]: '{ "@context": {} }',
  }
  for (const [name, text, expected] of cases) {
    const files = { ...disk, [doc]: typeof text === "string" ? text : JSON.stringify(text) }
    const { found, reads } = await contexts(files, doc)
    assert.deepEqual(reads, expected.map((f) => `${W}/${f}`), name)
    assert.deepEqual(found.files.map((f) => f.uri), reads, name)
  }
})

test("a context VS Code spells otherwise is one file: a .jsonld context already sent is not read again, and it is named as the watcher names it", async () => {
  const files = {
    [`${W}/a.jsonld`]: '{ "@context": ["a@b.jsonld", "c+d.json"] }',
    [`${W}/a%40b.jsonld`]: '{ "@context": {} }',
    [`${W}/c%2Bd.json`]: '{ "@context": {} }',
  }
  const { found, reads } = await contexts(files, `${W}/a.jsonld`, ROOM, (uri) => uri === `${W}/a%40b.jsonld`)
  assert.deepEqual(reads, [`${W}/c%2Bd.json`])
  assert.deepEqual(found.named.sort(), [`${W}/a%40b.jsonld`, `${W}/c%2Bd.json`])
})

test("a context's URI is spelled as VS Code spells it", () => {
  const names = ["a@b.json", "a+b.json", "a[1].json", "a!b.json", "CTX.JSON", "a b.json", "é.json", "a(1)*'.json", "a&b=c;d,e$:.json", "a%40b.json", "a~b-c_d.json", "sub/x.json"]
  for (const base of ["vscode-test-web://mount/data/a.jsonld", "vscode-vfs://github/owner/repo/a.jsonld", "file:///w/a.jsonld"]) {
    for (const name of names) {
      const href = new URL(name, base).href
      assert.equal(spelled(href), URI.parse(href).toString(), `${base} ${name}`)
    }
  }
})

test("the context watcher reports every name read as a context, in any letter case, and no other", () => {
  for (const name of ["ctx.json", "CTX.JSON", "a.Json", "a@b.jSoN", "a.jsonld", "a.json.bak", "json", "a.ttl"]) {
    assert.equal(minimatch(`w/sub/${name}`, CONTEXT_GLOB), isContextFile(name), name)
  }
})
