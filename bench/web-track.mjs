// Benchmark of the browser's document tracking: `track` of web/app/lsp-host.js,
// which the page (editor-lsp.js) and the engine's worker each run on every
// didChange to keep a copy of the open documents. No server and no browser:
// the pure function in Node.
//
//   node bench/web-track.mjs [--host PATH] [--runs N] [--lines N] [--edits N] [--changes N]
//
//   --host PATH     the lsp-host.js to measure (default web/app/lsp-host.js), e.g.
//                   the base commit's: git show e45b2821:web/app/lsp-host.js > /tmp/x/lsp-host.js
//                   (outside the repository; it must import nothing that is not beside it)
//   --runs N        runs, each on a fresh copy of the document (default 3). At the
//                   default sizes one run of e45b2821's host takes about 20 s
//                   (each change scans the text from its start), so keep
//                   runs x sizes under the two-minute cap of a run.
//   --lines N       lines of the document (default 100,000)
//   --edits N       keystrokes on its last line (default 200)
//   --changes N     ranged changes of the Replace All (default 10,000)
//
// Prints one JSON object a line: first { meta }, then a row a measure,
// { id, name, n, p50, max, notes } with times in ms over the n runs. Each run
// checks the tracked text against the text built here without `track`; a
// difference is a problem: it is printed and the exit status is 1, as a
// `track` that applied nothing would look fast.
import os from "node:os"
import path from "node:path"
import { fileURLToPath, pathToFileURL } from "node:url"

const here = path.dirname(fileURLToPath(import.meta.url))

function parseArgs(argv) {
  const a = { host: path.join(here, "..", "web", "app", "lsp-host.js"), runs: 3, lines: 100_000, edits: 200, changes: 10_000 }
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]
    const value = () => {
      const v = argv[++i]
      if (v === undefined) throw new Error(`${arg} needs a value`)
      return v
    }
    if (arg === "--host") a.host = value()
    else if (arg === "--runs") a.runs = Number(value())
    else if (arg === "--lines") a.lines = Number(value())
    else if (arg === "--edits") a.edits = Number(value())
    else if (arg === "--changes") a.changes = Number(value())
    else throw new Error(`unknown argument ${arg}`)
  }
  for (const k of ["runs", "lines", "edits", "changes"])
    if (!(Number.isInteger(a[k]) && a[k] > 0)) throw new Error(`--${k} must be a positive integer`)
  if (a.changes > a.lines) throw new Error("--changes must be at most --lines")
  return a
}

const args = parseArgs(process.argv.slice(2))
const host = path.resolve(args.host)
const { track } = await import(pathToFileURL(host).href)
if (typeof track !== "function") throw new Error(`${host} exports no track function`)

const sorted = (xs) => [...xs].sort((a, b) => a - b)
const rank = (xs, p) => sorted(xs)[Math.max(0, Math.ceil((p / 100) * xs.length) - 1)]
const round2 = (x) => Math.round(x * 100) / 100

const problems = []
const out = (o) => console.log(JSON.stringify(o))

// Line i of the document; `value` is what the Replace All replaces.
const line = (i) => `ex:s${i} ex:p "value ${i}" .`
const lines = Array.from({ length: args.lines }, (_, i) => line(i))
const text = lines.join("\n")
const uri = "file:///bench/big.ttl"

// A fresh state with the document open, as `track` keeps it.
function opened() {
  const state = { open: new Map(), config: null }
  track(state, "textDocument/didOpen", { textDocument: { uri, languageId: "turtle", version: 1, text } })
  return state
}

function check(id, state, want) {
  const got = state.open.get(uri)?.text
  if (got === want) return
  const at = got === undefined ? 0 : [...want].findIndex((c, i) => got[i] !== c)
  problems.push(`${id}: the tracked text differs from the expected one (from offset ${at})`)
}

// Keystrokes at the end of the last line, one didChange each.
function lastLine(state) {
  const last = args.lines - 1
  let character = lines[last].length
  let version = 1
  const t = performance.now()
  for (let k = 0; k < args.edits; k++) {
    const range = { start: { line: last, character }, end: { line: last, character } }
    track(state, "textDocument/didChange", { textDocument: { uri, version: ++version }, contentChanges: [{ range, text: "x" }] })
    character++
  }
  return performance.now() - t
}

// One Replace All: `value` -> `amount` on `changes` lines spread over the
// document, in one didChange whose ranges are in descending order and do not
// overlap. Each range is in the text the changes before it left, which a
// change later in the document does not move.
const step = Math.floor(args.lines / args.changes)
const replaced = new Set(Array.from({ length: args.changes }, (_, k) => k * step))
function replaceAll(state) {
  const contentChanges = []
  for (let k = args.changes - 1; k >= 0; k--) {
    const i = k * step
    const character = lines[i].indexOf("value")
    contentChanges.push({ range: { start: { line: i, character }, end: { line: i, character: character + 5 } }, text: "amount" })
  }
  const t = performance.now()
  track(state, "textDocument/didChange", { textDocument: { uri, version: 2 }, contentChanges })
  return performance.now() - t
}

const measures = [
  {
    id: "web-track-last-line",
    name: `${args.edits} keystrokes on the last line of a ${args.lines}-line document`,
    run: lastLine,
    want: text + "x".repeat(args.edits),
    notes: (p50) => `${round2((p50 / args.edits) * 1000)} us a keystroke at the p50`,
  },
  {
    id: "web-track-replace-all",
    name: `one Replace All of ${args.changes} changes in a ${args.lines}-line document`,
    run: replaceAll,
    want: lines.map((l, i) => (replaced.has(i) ? l.replace("value", "amount") : l)).join("\n"),
    notes: (p50) => `${round2((p50 / args.changes) * 1000)} us a change at the p50`,
  },
]

out({
  meta: {
    date: new Date().toISOString(),
    host,
    runs: args.runs,
    lines: args.lines,
    bytes: text.length,
    edits: args.edits,
    changes: args.changes,
    node: process.version,
    platform: `${process.platform}-${process.arch}`,
    load1: round2(os.loadavg()[0]),
  },
})
for (const m of measures) {
  const samples = []
  for (let r = 0; r < args.runs; r++) {
    const state = opened()
    samples.push(m.run(state))
    check(m.id, state, m.want)
  }
  const p50 = rank(samples, 50)
  out({ id: m.id, name: m.name, n: samples.length, p50: round2(p50), max: round2(Math.max(...samples)), notes: m.notes(p50) })
}
for (const p of problems) console.error(`PROBLEM: ${p}`)
if (problems.length) process.exitCode = 1
