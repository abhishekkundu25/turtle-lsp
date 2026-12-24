// Performance benchmark: drives the built server over stdio like an editor, and
// the `check` command like a CI job.
//
//   npm run build && node bench/perf.mjs [subjects=5000] [files=200] [options]
//
//   --json PATH     also write every row to PATH (see "Results file" below)
//   --scale N       multiply the stress scenarios' sizes by N (env BENCH_SCALE).
//                   Only for a quick local look: the sample counts stay the same
//                   but numbers at another scale are not comparable.
//   --only A,B      run only these scenarios (env BENCH_ONLY)
//   --list          print the scenario names and stop
//
//   node bench/perf.mjs --compare BASE.json CURRENT.json [--max-ratio 1.5] [--gate]
//
// compares two results files: it prints every row present in both and marks a
// gated row (a keystroke row's p50) that is more than --max-ratio times the
// base (default 1.5). It reports only and exits 0: shared runners are too
// noisy for a wall-clock gate. With --gate it exits 1 when a gated row is over
// the ratio. Files taken at different scales or on different platforms are not
// compared as a gate. --report-only is the default and still accepted.
//
// Statistics. Every row has n samples. p95 is reported only when n >= 20 (the
// nearest-rank p95); with fewer samples the table shows the maximum instead and
// the JSON has p95 = null, because the p95 of fewer than 20 samples is the
// maximum. Rows with n = 1 are one-off events (a cold start, a first open).
//
// Results file (--json). { schema: 1, meta: {...}, rows: [...], problems: [...] }
// where a row is { id, name, n, p50, p95, max, rssMb, gate, notes } (times in
// ms; null where the row has no such figure) and a problem is a scenario that
// threw or an expectation that failed (a stress scenario that did not exercise
// what its name says, such as a document that produced no diagnostics). Any
// problem makes the run exit 1; the file is still written.
//
// Timing is noisy on shared machines (meta.load1 is the 1-minute load average
// at the start). Do not set thresholds from one run.
//
// Memory is the server's resident set size, read from /proc on Linux, from `ps`
// on macOS and other Unix systems, and from `tasklist` on Windows. Where none of
// those works the memory figures are null.
import fs from "node:fs"
import os from "node:os"
import path from "node:path"
import { execFileSync, spawnSync } from "node:child_process"
import { fileURLToPath } from "node:url"

const here = path.dirname(fileURLToPath(import.meta.url))

// ---- arguments

function parseArgs(argv) {
  const a = { positional: [], scale: Number(process.env.BENCH_SCALE ?? 1), only: process.env.BENCH_ONLY, maxRatio: 1.5 }
  for (let i = 0; i < argv.length; i++) {
    const arg = argv[i]
    const value = () => {
      const v = argv[++i]
      if (v === undefined) throw new Error(`${arg} needs a value`)
      return v
    }
    if (arg === "--json") a.json = value()
    else if (arg === "--scale") a.scale = Number(value())
    else if (arg === "--only") a.only = value()
    else if (arg === "--list") a.list = true
    else if (arg === "--compare") a.compare = [value(), value()]
    else if (arg === "--max-ratio") a.maxRatio = Number(value())
    else if (arg === "--report-only") a.gate = false
    else if (arg === "--gate") a.gate = true
    else if (arg.startsWith("--")) throw new Error(`unknown option ${arg}`)
    else a.positional.push(arg)
  }
  if (!(a.scale > 0)) throw new Error("--scale must be a positive number")
  if (!(a.maxRatio > 0)) throw new Error("--max-ratio must be a positive number")
  return a
}

// ---- statistics

const sorted = (xs) => [...xs].sort((a, b) => a - b)
// Nearest rank: the smallest sample with at least p percent of the samples at or below it.
const rank = (xs, p) => sorted(xs)[Math.max(0, Math.ceil((p / 100) * xs.length) - 1)]
const round1 = (x) => (x == null ? null : Math.round(x * 10) / 10)
const MIN_FOR_P95 = 20

// ---- results file comparison

function compare(basePath, currentPath, { maxRatio, gate }) {
  const base = JSON.parse(fs.readFileSync(basePath, "utf8"))
  const cur = JSON.parse(fs.readFileSync(currentPath, "utf8"))
  const lines = []
  const out = (s) => {
    console.log(s)
    lines.push(s)
  }
  const why = []
  if (base.schema !== cur.schema) why.push(`schema ${base.schema} vs ${cur.schema}`)
  if (base.meta?.scale !== cur.meta?.scale) why.push(`scale ${base.meta?.scale} vs ${cur.meta?.scale}`)
  if (base.meta?.platform !== cur.meta?.platform) why.push(`platform ${base.meta?.platform} vs ${cur.meta?.platform}`)
  if (base.meta?.params?.subjects !== cur.meta?.params?.subjects || base.meta?.params?.files !== cur.meta?.params?.files)
    why.push("different subjects/files arguments")
  const baseRows = new Map(base.rows.map((r) => [r.id, r]))
  out(`### Benchmark against ${base.meta?.commit?.slice(0, 7) ?? "the base"} (${base.meta?.date ?? "unknown date"})`)
  out("")
  out(`Gate: the p50 of a keystroke row over ${maxRatio}x the base, where the base is at least 1 ms. Shared runners are noisy.`)
  out("")
  out("| row | base p50 ms | now p50 ms | ratio | |")
  out("|---|---:|---:|---:|---|")
  let failed = 0
  for (const r of cur.rows) {
    const b = baseRows.get(r.id)
    if (!b || b.p50 == null || r.p50 == null) continue
    const ratio = b.p50 > 0 ? r.p50 / b.p50 : NaN
    const over = r.gate && b.p50 >= 1 && ratio > maxRatio
    if (over) failed++
    out(`| ${r.name} | ${b.p50} | ${r.p50} | ${Number.isFinite(ratio) ? ratio.toFixed(2) : "-"} | ${over ? "OVER" : r.gate ? "gated" : ""} |`)
  }
  for (const [id, b] of baseRows) if (!cur.rows.some((r) => r.id === id)) out(`| ${b.name} | ${b.p50} | (missing) | | |`)
  out("")
  if (why.length) {
    out(`Not compared as a gate: ${why.join("; ")}.`)
    failed = 0
  }
  out(failed ? `${failed} gated row(s) over ${maxRatio}x${gate ? "" : " (report only)"}.` : "No gated row over the ratio.")
  if (process.env.GITHUB_STEP_SUMMARY) fs.appendFileSync(process.env.GITHUB_STEP_SUMMARY, lines.join("\n") + "\n")
  return gate && failed ? 1 : 0
}

const args = parseArgs(process.argv.slice(2))
if (args.compare) process.exit(compare(args.compare[0], args.compare[1], args))

// ---- the benchmark

const { positionOf, serverPath, serverEnv, startServer, uriOf } = await import("../test/lsp-client.mjs")
const { bigJsonLd } = await import("./jsonld-gen.mjs")

const SUBJECTS = Number(args.positional[0] ?? 5000)
const FILES = Number(args.positional[1] ?? 200)
const SCALE = args.scale
const scaled = (n) => Math.max(1, Math.round(n * SCALE))

const rows = []
const problems = []
const problem = (msg) => {
  problems.push(msg)
  console.error(`PROBLEM: ${msg}`)
}
const expect = (cond, msg) => {
  if (!cond) problem(msg)
}

// record(id, name, samples, { notes, rssMb, gate }): one row of timings in ms.
function record(id, name, samples, { notes = "", rssMb = null, gate = false } = {}) {
  const n = samples.length
  rows.push({
    id,
    name,
    n,
    p50: round1(rank(samples, 50)),
    p95: n >= MIN_FOR_P95 ? round1(rank(samples, 95)) : null,
    max: round1(Math.max(...samples)),
    rssMb,
    gate,
    notes,
  })
}
// A row that is only a memory figure.
const recordRss = (id, name, rssMb, notes = "") =>
  rows.push({ id, name, n: 1, p50: null, p95: null, max: null, rssMb, gate: false, notes })

// Resident memory of a process in MB, or null where this system cannot say.
function rssMb(pid) {
  try {
    let kib
    if (process.platform === "linux") {
      kib = Number(/^VmRSS:\s+(\d+)/m.exec(fs.readFileSync(`/proc/${pid}/status`, "utf8"))?.[1])
    } else if (process.platform === "win32") {
      // "Image Name","PID","Session Name","Session#","Mem Usage" with "12,345 K".
      const csv = execFileSync("tasklist", ["/FI", `PID eq ${pid}`, "/FO", "CSV", "/NH"], { encoding: "utf8" })
      kib = Number(/"([\d,.\s]+) K"\s*$/m.exec(csv)?.[1].replace(/\D/g, ""))
    } else {
      kib = Number(execFileSync("ps", ["-o", "rss=", "-p", String(pid)], { encoding: "utf8" }).trim())
    }
    return Number.isFinite(kib) && kib > 0 ? Math.round(kib / 1024) : null
  } catch {
    return null
  }
}

async function withDir(prefix, fn) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), prefix))
  try {
    return await fn(dir)
  } finally {
    fs.rmSync(dir, { recursive: true, force: true })
  }
}

// A started server whose initial index has been merged (workspace/symbol waits
// for it), stopped at the end however `fn` ends. `s.indexMs` is that wait.
// `options` go to startServer (capabilities, initializationOptions).
async function withServer(cwd, fn, options = {}) {
  const s = await startServer({ cwd, ...options })
  try {
    const t = performance.now()
    await s.request("workspace/symbol", { query: "" })
    s.indexMs = performance.now() - t
    return await fn(s)
  } finally {
    await s.stop().catch((e) => problem(`stopping the server: ${e.message}`))
  }
}

// n timings of `step(i)`, in ms.
async function time(n, step) {
  const samples = []
  for (let i = 0; i < n; i++) {
    const t = performance.now()
    await step(i)
    samples.push(performance.now() - t)
  }
  return samples
}

const WAIT = 120000
// The keystroke `from` -> `to` at the first occurrence of `from`, sent as one
// ranged change, as editors send them (the server syncs incrementally). The
// documents are ASCII with \n line ends, so a string index is the UTF-16 column.
// Returns the new text.
function typeAt(s, uri, doc, from, to) {
  const k = keystroke(doc, from, to)
  s.edit(uri, k.range, to)
  return k.text
}

// The range of the first occurrence of `from` in `doc`, and the text with
// `to` in its place.
function keystroke(doc, from, to) {
  const at = doc.indexOf(from)
  if (at < 0) throw new Error(`not found: ${from}`)
  let line = 0
  for (let i = doc.indexOf("\n"); i >= 0 && i < at; i = doc.indexOf("\n", i + 1)) line++
  const character = at - (doc.lastIndexOf("\n", at - 1) + 1)
  const range = { start: { line, character }, end: { line, character: character + from.length } }
  return { range, text: doc.slice(0, at) + to + doc.slice(at + from.length) }
}

// `n` keystrokes in `doc`, open in `s` as `uri`: keystroke `i` is
// `step(i)` = [from, to] as in typeAt. Each is timed from the change sent to
// its diagnostics; the search for its position, which in a big document can
// cost as much as a quick keystroke, is done before the clock starts.
// Returns the samples and the text after the last.
async function keystrokes(s, uri, doc, n, step) {
  const samples = []
  for (let i = 0; i < n; i++) {
    const [from, to] = step(i)
    const k = keystroke(doc, from, to)
    const t = performance.now()
    s.edit(uri, k.range, to)
    await s.diagnosticsFor(uri, WAIT)
    samples.push(performance.now() - t)
    doc = k.text
  }
  return { samples, doc }
}

const header = `@prefix ex: <http://example.org/> .
@prefix foaf: <http://xmlns.com/foaf/0.1/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix schema: <https://schema.org/> .
`
// Four triples per subject.
function bigDoc(n, tag = "") {
  let out = header
  for (let i = 0; i < n; i++) {
    out += `
ex:p${tag}${i} a foaf:Person ;
    foaf:name "Person ${i}" ;
    rdfs:comment """A longer
multi-line description ${i}""" ;
    foaf:knows ex:p${tag}${(i + 1) % n} .
`
  }
  return out
}

// A deterministic stream of numbers, so the data is the same on every run.
function prng(seed) {
  let a = seed >>> 0
  return () => {
    a = (a + 0x6d2b79f5) >>> 0
    let t = a
    t = Math.imul(t ^ (t >>> 15), t | 1)
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61)
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296
  }
}

const personShape = (extra = "") => `@prefix foaf: <http://xmlns.com/foaf/0.1/> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix ex: <http://example.org/> .
ex:PersonShape a sh:NodeShape ;
    sh:targetClass foaf:Person ;
    sh:property [ sh:path foaf:name ; sh:minCount 1 ; sh:pattern "^Person [0-9]+$" ]${extra} .
`

// ---- scenarios

const SCENARIOS = []
const scenario = (name, about, run) => SCENARIOS.push({ name, about, run })

// The workspace most scenarios share: FILES files of 200 subjects and a big file.
let shared
const sharedWorkspace = () =>
  (shared ??= (() => {
    const ws = fs.mkdtempSync(path.join(os.tmpdir(), "turtle-bench-"))
    for (let f = 0; f < FILES; f++) fs.writeFileSync(path.join(ws, `f${f}.ttl`), bigDoc(200, `f${f}_`))
    const bigPath = path.join(ws, "big.ttl")
    const big = bigDoc(SUBJECTS)
    fs.writeFileSync(bigPath, big)
    return { ws, bigPath, big }
  })())
// One simple shape over every foaf:Person of the shared workspace.
function addShape(ws) {
  fs.writeFileSync(path.join(ws, "shapes.ttl"), personShape(" ;\n    sh:property [ sh:path foaf:knows ; sh:class foaf:Person ]"))
}

scenario("editing", "typing, completion, navigation, formatting and queries in a workspace of many files", async () => {
  const { ws, bigPath, big } = sharedWorkspace()
  const s = await startServer({ cwd: ws })
  try {
    record("initialize", `initialize (${FILES} files x 200 subjects in workspace)`, [s.initMs])
    const t0 = performance.now()
    await s.request("workspace/symbol", { query: "" })
    record("index-ready", "initial index merged (workspace/symbol answered)", [performance.now() - t0])

    const uri = uriOf(bigPath)
    s.open(uri, big)
    const t = performance.now()
    await s.diagnosticsFor(uri, WAIT)
    record("open", `didOpen -> diagnostics (${big.split("\n").length} lines)`, [performance.now() - t])

    // Simulated typing: one char appended to a line, sent as a ranged change, wait for diagnostics.
    let text = big
    const edits = await time(25, async (i) => {
      text = typeAt(s, uri, text, `"Person ${i}"`, `"Person ${i}x"`)
      await s.diagnosticsFor(uri, WAIT)
    })
    record("keystroke", "keystroke -> diagnostics", edits, { gate: true })
    recordRss("rss-indexed", "server RSS after indexing + open + edits", rssMb(s.proc.pid))

    // Completion at the end of the file, after text of different shapes.
    const compl = async (id, name, suffix, line = `ex:new a ${suffix}`) => {
      const doc = text + `\n${line}`
      s.change(uri, doc)
      await s.diagnosticsFor(uri, WAIT)
      const pos = { line: doc.split("\n").length - 1, character: line.length }
      let bytes = 0
      let count = 0
      const samples = await time(20, async () => {
        const res = await s.request("textDocument/completion", { textDocument: { uri }, position: pos })
        count = (Array.isArray(res) ? res : res.items).length
        bytes = JSON.stringify(res).length
      })
      record(id, name, samples, { notes: `${count} items, ${(bytes / 1024).toFixed(0)} KB` })
    }
    await compl("completion-prefixed", "completion after 'foaf:'", "foaf:")
    await compl("completion-empty", "completion at empty position", "")
    await compl("completion-predicate", "completion of a predicate, ranked by type", "foaf:Person ; ")
    await compl("completion-object", "completion of an object, ranked by range", "", "ex:new foaf:knows ")

    let defCount = 0
    const defs = await time(20, async () => {
      defCount = (await s.request("textDocument/definition", { textDocument: { uri }, position: { line: 5, character: 3 } })).length
    })
    record("definition", "definition of ex:p0", defs, { notes: `${defCount} locations` })

    let symCount = 0
    const syms = await time(20, async () => {
      symCount = (await s.request("textDocument/documentSymbol", { textDocument: { uri } })).length
    })
    record("document-symbol", "documentSymbol", syms, { notes: `${symCount} symbols` })

    let semCount = 0
    const sems = await time(20, async () => {
      semCount = (await s.request("textDocument/semanticTokens/full", { textDocument: { uri } })).data.length / 5
    })
    record("semantic-tokens", `semanticTokens/full (${text.split("\n").length} lines)`, sems, { notes: `${semCount} tokens` })

    // Labels for every term (the bench data has no opaque names), so there is work.
    s.notify("workspace/didChangeConfiguration", { settings: { turtle: { inlayHints: { labels: "all" } } } })
    await s.request("textDocument/inlayHint", { textDocument: { uri }, range: { start: { line: 0, character: 0 }, end: { line: 1, character: 0 } } })
    let hintCount = 0
    const hints = await time(20, async (i) => {
      const line = 1000 + i * 500
      const range = { start: { line, character: 0 }, end: { line: line + 100, character: 0 } }
      hintCount = (await s.request("textDocument/inlayHint", { textDocument: { uri }, range })).length
    })
    record("inlay-hint", "inlayHint (100-line range, labels: all)", hints, { notes: `${hintCount} hints` })

    // Formatting the whole big file (squashed onto fewer lines so there is work to do).
    s.change(uri, text.replaceAll(" ;\n    ", " ; "))
    await s.diagnosticsFor(uri, WAIT)
    let fmtEdits = 0
    const fmts = await time(20, async () => {
      fmtEdits = (await s.request("textDocument/formatting", { textDocument: { uri }, options: { tabSize: 4, insertSpaces: true } })).length
    })
    record("format", `format (${text.split("\n").length} lines)`, fmts, { notes: `${fmtEdits} edit(s)` })

    // Run query: a join over the whole workspace, answered off the main loop.
    const queryUri = uriOf(path.join(ws, "people.rq"))
    s.open(
      queryUri,
      "PREFIX foaf: <http://xmlns.com/foaf/0.1/>\nSELECT (COUNT(*) AS ?n) WHERE { ?p a foaf:Person ; foaf:knows ?q . ?q foaf:name ?name }\n",
      "sparql",
    )
    let summary = ""
    const queries = await time(20, async () => {
      summary = await s.request("workspace/executeCommand", { command: "turtle.runQuery", arguments: [queryUri] })
    })
    record("run-query", "run query (join over the workspace)", queries, { notes: String(summary) })
    recordRss("rss-end", "server RSS at the end", rssMb(s.proc.pid))
  } finally {
    await s.stop().catch((e) => problem(`stopping the server: ${e.message}`))
  }
})

// Saving validates in the background; typing must stay as fast as without a shape.
// `uri` is open in `s` with `doc`; `edit(text, k)` returns `text` with one more name
// that breaks the shape, so each save changes the results. Once no name is left
// (`edit` returns `text` as it was), the text goes back to `doc`, which drops the
// results, and the names are broken again: a timed save always waits for one new violation.
async function shaclRounds(s, uri, doc, edit, { id, label, saves = 20, typingRounds = 5, keystrokes = 4 }) {
  const isShacl = (d) => d.code === "shacl-violation"
  const saved = []
  const typing = []
  let text = doc
  let broken = 0
  let violations = 0
  const save = () => s.notify("textDocument/didSave", { textDocument: { uri } })
  const settled = async (since) => {
    for (;;) {
      violations = (await s.diagnosticsFor(uri, WAIT)).filter(isShacl).length
      if (violations === broken) return
      if (performance.now() - since > WAIT) throw new Error(`${id}: ${violations} SHACL violations, expected ${broken}`)
      await new Promise((r) => setTimeout(r, 2))
    }
  }
  const saveAndBreak = async (typed) => {
    let next = edit(text, broken)
    if (next === text) {
      // Replacing the whole text drops the stored SHACL results, so no save is
      // needed: an untimed one would still be validating when the timed one
      // starts, and the timed one would wait for it.
      text = doc
      broken = 0
      s.change(uri, text)
      violations = (await s.diagnosticsFor(uri, WAIT)).filter(isShacl).length
      if (violations !== 0) throw new Error(`${id}: ${violations} SHACL violations left after the reset`)
      next = edit(text, broken)
    }
    text = next
    broken++
    s.change(uri, text)
    await s.diagnosticsFor(uri, WAIT)
    const from = s.publications.length
    const t = performance.now()
    save()
    // Keystrokes while the validation runs.
    for (let k = 0; k < typed; k++) {
      const tk = performance.now()
      s.change(uri, `${text}\n# ${broken} ${k}\n`)
      await s.diagnosticsFor(uri, WAIT)
      typing.push(performance.now() - tk)
    }
    await settled(t)
    // When the answer arrived, not when `settled` next looked: its 2 ms wait
    // would round the time to its own ticks.
    const answer = s.publications.slice(from).find((p) => p.uri === uri && p.diagnostics.filter(isShacl).length === broken)
    return (answer?.at ?? performance.now()) - t
  }
  for (let i = 0; i < saves; i++) saved.push(await saveAndBreak(0))
  for (let i = 0; i < typingRounds; i++) await saveAndBreak(keystrokes)
  record(`${id}-save`, `didSave -> SHACL diagnostics (${label})`, saved, { notes: `${violations} violations at the end` })
  record(`${id}-typing`, `keystroke -> diagnostics while validating (${label})`, typing)
}

scenario("shacl", "didSave validation of the workspace against one shape, with typing during it", async () => {
  const { ws, big, bigPath } = sharedWorkspace()
  addShape(ws)
  await withServer(ws, async (s) => {
    const uri = uriOf(bigPath)
    s.open(uri, big)
    await s.diagnosticsFor(uri, WAIT)
    const triples = (FILES * 200 + SUBJECTS) * 4 + 6
    await shaclRounds(s, uri, big, (t, k) => t.replace(`"Person ${k}"`, `"Person ${k}x"`), {
      id: "shacl",
      label: `~${(triples / 1000).toFixed(0)}k triples, 1 shape`,
    })
  })
})

// JSON-LD next to Turtle of the same length (lines), in an empty workspace, so each
// format is measured on its own. Documents are opened unsaved; each open uses new
// IRIs and is closed after, so no open replaces another. The JSON-LD file has an
// inline @context only: no context is fetched, and after the first open,
// re-checking reuses what the server cached.
let openRatio
let jsonldKeystrokeP50
scenario("jsonld", "JSON-LD against Turtle of the same length", async () => {
  await withDir("turtle-bench-jsonld-", async (jws) => {
    await withServer(jws, async (s) => {
      const formats = {
        turtle: { ext: "ttl", lang: "turtle", make: (tag) => bigDoc(SUBJECTS, tag) },
        jsonld: { ext: "jsonld", lang: "jsonld", make: (tag) => bigJsonLd(30000, tag) },
      }
      const opens = { turtle: [], jsonld: [] }
      for (let round = 0; round < 20; round++) {
        for (const [f, spec] of Object.entries(formats)) {
          const doc = spec.make(`o${round}_`)
          const u = uriOf(path.join(jws, `open${round}.${spec.ext}`))
          s.open(u, doc, spec.lang)
          const t = performance.now()
          await s.diagnosticsFor(u, WAIT)
          opens[f].push(performance.now() - t)
          s.close(u)
        }
      }
      for (const [f, spec] of Object.entries(formats)) {
        let doc = spec.make("")
        record(`${f}-open`, `${f}: didOpen -> diagnostics (${doc.split("\n").length} lines, ${(doc.length / 1024).toFixed(0)} KB)`, opens[f])
        const u = uriOf(path.join(jws, `big.${spec.ext}`))
        s.open(u, doc, spec.lang)
        await s.diagnosticsFor(u, WAIT)
        const keys = await time(25, async (i) => {
          doc = typeAt(s, u, doc, `"Person ${i}"`, `"Person ${i}x"`)
          await s.diagnosticsFor(u, WAIT)
        })
        record(`${f}-keystroke`, `${f}: keystroke -> diagnostics`, keys, { gate: true })
        // Hover on the name property of a resource in the middle of the file.
        const pos = positionOf(doc, f === "jsonld" ? `"name": "Person 700"` : `foaf:name "Person ${Math.min(2500, SUBJECTS >> 1)}"`, 2)
        let found = "no hover"
        const hovers = await time(20, async () => {
          if (await s.request("textDocument/hover", { textDocument: { uri: u }, position: pos })) found = "hover"
        })
        record(`${f}-hover`, `${f}: hover on the name property`, hovers, { notes: found })
        if (f === "jsonld") {
          // Completion in a key in the middle of the file, and formatting it all.
          const at = positionOf(doc, `"name": "Person 700"`, 3)
          let items = 0
          const completions = await time(20, async () => {
            const res = await s.request("textDocument/completion", { textDocument: { uri: u }, position: at })
            items = (Array.isArray(res) ? res : (res?.items ?? [])).length
          })
          record("jsonld-completion", "jsonld: completion in a key", completions, { notes: `${items} items` })
          const fmts = await time(20, () =>
            s.request("textDocument/formatting", { textDocument: { uri: u }, options: { tabSize: 2, insertSpaces: true } }),
          )
          record("jsonld-format", "jsonld: format the whole file", fmts)
        }
        s.close(u)
      }
    })
  })
  const p50 = (id) => rows.find((r) => r.id === id)?.p50
  openRatio = p50("jsonld-open") / p50("turtle-open")
  jsonldKeystrokeP50 = p50("jsonld-keystroke")
})

// Indexed JSON-LD documents that each name one context file by a `file:` URL,
// every other one spelled with an escaped letter, and a Turtle file typed in:
// each keystroke asks which documents use the Turtle file as a context.
scenario("jsonld-contexts", "typing in Turtle beside 200 JSON-LD documents with file: contexts", async () => {
  const users = scaled(200)
  await withDir("turtle-bench-contexts-", async (dir) => {
    const ws = fs.realpathSync(dir)
    const ctxPath = path.join(ws, "ctx.jsonld")
    fs.writeFileSync(ctxPath, `{"@context": {"name": "http://example.org/name"}}\n`)
    const plain = uriOf(ctxPath)
    const escaped = plain.replace(/\/ctx\.jsonld$/, "/c%74x.jsonld")
    for (let i = 0; i < users; i++) {
      const at = i % 2 ? escaped : plain
      fs.writeFileSync(path.join(ws, `d${i}.jsonld`), `{"@context": "${at}", "@id": "http://example.org/d${i}", "name": "Doc ${i}"}\n`)
    }
    const file = path.join(ws, "data.ttl")
    let doc = bigDoc(50)
    fs.writeFileSync(file, doc)
    await withServer(ws, async (s) => {
      const u = uriOf(file)
      s.open(u, doc, "turtle")
      await s.diagnosticsFor(u, WAIT)
      const keys = await time(25, async (i) => {
        doc = typeAt(s, u, doc, `"Person ${i}"`, `"Person ${i}x"`)
        await s.diagnosticsFor(u, WAIT)
      })
      record("jsonld-contexts-keystroke", `Turtle keystroke -> diagnostics beside ${users} JSON-LD context users`, keys, {
        gate: true,
        notes: `the context lookup over ${users} recorded file: URLs, half of them escaped`,
      })
    })
  })
})

// A namespace of own terms that the workspace describes, and a document that
// uses a thousand misspellings of them: every one is flagged, and the first
// hundred get a "did you mean" search over all the namespace's terms.
scenario("near-miss", "1,000 near-miss IRIs against a 7,000-term namespace", async () => {
  const terms = scaled(7000)
  const uses = scaled(1000)
  const rand = prng(7)
  const letters = "abcdefghijklmnopqrstuvwxyz"
  const word = () => {
    let w = ""
    for (let i = 0; i < 9; i++) w += letters[Math.floor(rand() * 26)]
    return w
  }
  const names = new Set()
  while (names.size < terms) names.add(word())
  const list = [...names]
  // A word one substitution away from a term and not a term itself.
  const typo = (w) => {
    for (;;) {
      const i = 2 + Math.floor(rand() * (w.length - 2))
      const t = w.slice(0, i) + letters[Math.floor(rand() * 26)] + w.slice(i + 1)
      if (!names.has(t)) return t
    }
  }
  const prefixes = `@prefix v: <http://example.org/vocab#> .\n@prefix ex: <http://example.org/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n`
  const vocab = prefixes + list.map((w) => `v:${w} a rdfs:Class ; rdfs:label "${w}" .`).join("\n") + "\n"
  const document = (tag) =>
    prefixes + Array.from({ length: uses }, (_, i) => `ex:s${tag}${i} a v:${typo(list[(i * 7) % list.length])} .`).join("\n") + "\n"
  await withDir("turtle-bench-nearmiss-", async (ws) => {
    fs.writeFileSync(path.join(ws, "vocab.ttl"), vocab)
    await withServer(ws, async (s) => {
      recordRss("rss-nearmiss", `near-miss: server RSS after indexing a ${terms}-term namespace`, rssMb(s.proc.pid))
      let flagged = 0
      let fixed = 0
      let codes = {}
      // Each open is a new URI: the empty report a close sends could otherwise
      // be taken for the next open's.
      const opens = await time(20, async (i) => {
        const u = uriOf(path.join(ws, `uses${i}.ttl`))
        s.open(u, document(`o${i}_`))
        const d = await s.diagnosticsFor(u, WAIT)
        codes = Object.fromEntries(d.map((x) => x.code).map((c) => [c, d.filter((x) => x.code === c).length]))
        const own = d.filter((x) => x.code === "undescribed-term")
        flagged = own.length
        fixed = own.filter((x) => x.data?.replace).length
        s.close(u)
      })
      record("near-miss-open", `near-miss: didOpen -> diagnostics (${uses} IRIs vs ${terms} terms)`, opens, {
        notes: `${flagged} undescribed-term, ${fixed} with a suggestion`,
      })
      expect(flagged === uses, `near-miss: expected ${uses} undescribed-term diagnostics, got ${flagged} (${JSON.stringify(codes)})`)
      expect(fixed > 0, "near-miss: no diagnostic got a suggestion, so the search is not exercised")
      let doc = document("k_")
      const u = uriOf(path.join(ws, "uses.ttl"))
      s.open(u, doc)
      await s.diagnosticsFor(u, WAIT)
      const keys = await time(25, async (i) => {
        doc = typeAt(s, u, doc, `ex:sk_${i} a`, `ex:sk_${i}x a`)
        await s.diagnosticsFor(u, WAIT)
      })
      record("near-miss-keystroke", "near-miss: keystroke -> diagnostics", keys, { gate: true })
      s.close(u)
    })
  })
})

scenario("big-file", "a file over 2 MB: open and keystroke", async () => {
  const target = scaled(2_400_000)
  let n = Math.ceil(target / 140) // about 140 bytes per subject
  let doc = bigDoc(n)
  while (doc.length < target) doc = bigDoc((n = Math.ceil(n * 1.05)))
  await withDir("turtle-bench-bigfile-", async (ws) => {
    const file = path.join(ws, "huge.ttl")
    fs.writeFileSync(file, doc)
    await withServer(ws, async (s) => {
      const u = uriOf(file)
      s.open(u, doc)
      const t = performance.now()
      await s.diagnosticsFor(u, WAIT)
      const size = `${doc.split("\n").length} lines, ${(doc.length / 1024 / 1024).toFixed(1)} MB`
      record("big-file-open", `big file: didOpen -> diagnostics (${size})`, [performance.now() - t])
      const keys = await time(20, async (i) => {
        doc = typeAt(s, u, doc, `"Person ${i}"`, `"Person ${i}x"`)
        await s.diagnosticsFor(u, WAIT)
      })
      record("big-file-keystroke", `big file: keystroke -> diagnostics (${size})`, keys, { gate: true })
      recordRss("rss-big-file", "big file: server RSS after the edits", rssMb(s.proc.pid))
    })
  })
})

// An OWL Functional document as OWL API writes OBO edit files: per class a
// declaration, annotations (one annotated), a subclass axiom and, for one in
// four, an equivalence with a class expression.
function functionalDoc(n) {
  let out = `Prefix(:=<http://example.org/o#>)
Prefix(obo:=<http://purl.obolibrary.org/obo/>)
Prefix(oboInOwl:=<http://www.geneontology.org/formats/oboInOwl#>)
Prefix(rdfs:=<http://www.w3.org/2000/01/rdf-schema#>)
Prefix(xsd:=<http://www.w3.org/2001/XMLSchema#>)


Ontology(<http://example.org/o>
`
  for (let i = 0; i < n; i++) {
    const c = `obo:EX_${String(i).padStart(7, "0")}`
    const p = `obo:EX_${String(i >> 1).padStart(7, "0")}`
    out += `
# Class: ${c} (Class ${i})

AnnotationAssertion(Annotation(oboInOwl:hasDbXref "PMID:${i}") obo:IAO_0000115 ${c} "A class numbered ${i}.")
AnnotationAssertion(oboInOwl:hasExactSynonym ${c} "Synonym ${i}"@en)
AnnotationAssertion(rdfs:label ${c} "Class ${i}"@en)
SubClassOf(${c} ${p})
`
    if (i % 4 === 0) out += `EquivalentClasses(${c} ObjectIntersectionOf(${p} ObjectSomeValuesFrom(obo:BFO_0000050 ${p})))\n`
    out += `Declaration(Class(${c}))\n`
  }
  return out + ")\n"
}

scenario("big-functional", "an OWL Functional document over 1 MB: open and keystroke", async () => {
  const target = scaled(1_050_000)
  let n = Math.ceil(target / 330)
  let doc = functionalDoc(n)
  while (doc.length < target) doc = functionalDoc((n = Math.ceil(n * 1.05)))
  await withDir("turtle-bench-functional-", async (ws) => {
    const file = path.join(ws, "onto.ofn")
    fs.writeFileSync(file, doc)
    await withServer(ws, async (s) => {
      const u = uriOf(file)
      s.open(u, doc)
      const t = performance.now()
      await s.diagnosticsFor(u, WAIT)
      const size = `${n} classes, ${(doc.length / 1024 / 1024).toFixed(1)} MB`
      record("big-functional-open", `OWL Functional: didOpen -> diagnostics (${size})`, [performance.now() - t])
      const keys = await time(20, async (i) => {
        doc = typeAt(s, u, doc, `"Class ${i}"`, `"Class ${i}x"`)
        await s.diagnosticsFor(u, WAIT)
      })
      record("big-functional-keystroke", `OWL Functional: keystroke -> diagnostics (${size})`, keys, { gate: true })
      recordRss("rss-big-functional", "OWL Functional: server RSS after the edits", rssMb(s.proc.pid))
    })
  })
})

// The classes of functionalDoc as OWL API writes them in OWL/XML: prefixes,
// abbreviated IRIs, one element per line, indented.
function owlXmlDoc(n) {
  const cls = (iri) => `<Class abbreviatedIRI="${iri}"/>`
  let out = `<?xml version="1.0"?>
<Ontology xmlns="http://www.w3.org/2002/07/owl#"
     xml:base="http://example.org/o"
     ontologyIRI="http://example.org/o">
    <Prefix name="obo" IRI="http://purl.obolibrary.org/obo/"/>
    <Prefix name="oboInOwl" IRI="http://www.geneontology.org/formats/oboInOwl#"/>
    <Prefix name="rdfs" IRI="http://www.w3.org/2000/01/rdf-schema#"/>
`
  for (let i = 0; i < n; i++) {
    const c = `obo:EX_${String(i).padStart(7, "0")}`
    const p = `obo:EX_${String(i >> 1).padStart(7, "0")}`
    const assertion = (property, value, annotation = "") => `    <AnnotationAssertion>
${annotation}        <AnnotationProperty abbreviatedIRI="${property}"/>
        <AbbreviatedIRI>${c}</AbbreviatedIRI>
        ${value}
    </AnnotationAssertion>
`
    out += `

    <!-- ${c} (Class ${i}) -->

    <Declaration>
        ${cls(c)}
    </Declaration>
${assertion("obo:IAO_0000115", `<Literal>A class numbered ${i}.</Literal>`, `        <Annotation>
            <AnnotationProperty abbreviatedIRI="oboInOwl:hasDbXref"/>
            <Literal>PMID:${i}</Literal>
        </Annotation>
`)}${assertion("oboInOwl:hasExactSynonym", `<Literal xml:lang="en">Synonym ${i}</Literal>`)}${assertion("rdfs:label", `<Literal xml:lang="en">Class ${i}</Literal>`)}    <SubClassOf>
        ${cls(c)}
        ${cls(p)}
    </SubClassOf>
`
    if (i % 4 === 0)
      out += `    <EquivalentClasses>
        ${cls(c)}
        <ObjectIntersectionOf>
            ${cls(p)}
            <ObjectSomeValuesFrom>
                <ObjectProperty abbreviatedIRI="obo:BFO_0000050"/>
                ${cls(p)}
            </ObjectSomeValuesFrom>
        </ObjectIntersectionOf>
    </EquivalentClasses>
`
  }
  return out + "</Ontology>\n"
}

scenario("big-owlxml", "an OWL/XML document over 1 MB: open and keystroke", async () => {
  const target = scaled(1_050_000)
  let n = Math.ceil(target / 1100)
  let doc = owlXmlDoc(n)
  while (doc.length < target) doc = owlXmlDoc((n = Math.ceil(n * 1.05)))
  await withDir("turtle-bench-owlxml-", async (ws) => {
    const file = path.join(ws, "onto.owx")
    fs.writeFileSync(file, doc)
    await withServer(ws, async (s) => {
      const u = uriOf(file)
      s.open(u, doc, "xml")
      const t = performance.now()
      await s.diagnosticsFor(u, WAIT)
      const size = `${n} classes, ${(doc.length / 1024 / 1024).toFixed(1)} MB`
      record("big-owlxml-open", `OWL/XML: didOpen -> diagnostics (${size})`, [performance.now() - t])
      const keys = await time(20, async (i) => {
        doc = typeAt(s, u, doc, `>Class ${i}<`, `>Class ${i}x<`)
        await s.diagnosticsFor(u, WAIT)
      })
      record("big-owlxml-keystroke", `OWL/XML: keystroke -> diagnostics (${size})`, keys, { gate: true })
      recordRss("rss-big-owlxml", "OWL/XML: server RSS after the edits", rssMb(s.proc.pid))
    })
  })
})

// Four triples per class: what the label and definition checks and the
// workspace's term index work on, which instance data never reaches.
function vocabDoc(n) {
  let out = `${header}@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix skos: <http://www.w3.org/2004/02/skos/core#> .
`
  for (let i = 0; i < n; i++) {
    out += `
ex:C${i} a owl:Class ;
    rdfs:label "Class ${i}"@en ;
    skos:definition "A class numbered ${i}."@en ;
    rdfs:subClassOf ex:C${(i + 1) % n} .
`
  }
  return out
}

scenario("big-vocab", "a vocabulary over 2 MB: open and keystroke", async () => {
  const target = scaled(2_400_000)
  let n = Math.ceil(target / 140)
  let doc = vocabDoc(n)
  while (doc.length < target) doc = vocabDoc((n = Math.ceil(n * 1.05)))
  await withDir("turtle-bench-vocab-", async (ws) => {
    const file = path.join(ws, "vocab.ttl")
    fs.writeFileSync(file, doc)
    await withServer(ws, async (s) => {
      const u = uriOf(file)
      s.open(u, doc)
      const t = performance.now()
      await s.diagnosticsFor(u, WAIT)
      const size = `${n} classes, ${(doc.length / 1024 / 1024).toFixed(1)} MB`
      record("big-vocab-open", `big vocabulary: didOpen -> diagnostics (${size})`, [performance.now() - t])
      const keys = await time(20, async (i) => {
        doc = typeAt(s, u, doc, `"Class ${i}"`, `"Class ${i}x"`)
        await s.diagnosticsFor(u, WAIT)
      })
      record("big-vocab-keystroke", `big vocabulary: keystroke -> diagnostics (${size})`, keys, { gate: true })
    })
  })
})

// `m` subjects without a label, then `n` classes as in `vocabDoc` with a
// skos:prefLabel too: one class in 50 has the rdfs:label of the class before it
// (`duplicate-label` on both), one in 100 a second rdfs:label
// (`multiple-labels` on both). The unlabelled block comes first, so finding
// the text a keystroke edits is quick.
function labelledDoc(m, n) {
  let out = `${header}@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix skos: <http://www.w3.org/2004/02/skos/core#> .
`
  for (let i = 0; i < m; i++) {
    out += `
ex:d${i} a foaf:Person ;
    foaf:name "Person ${i}" ;
    foaf:knows ex:d${(i + 1) % m} .
`
  }
  for (let i = 0; i < n; i++) {
    const label = i % 50 === 1 ? i - 1 : i
    const second = i % 100 === 7 ? `\n    rdfs:label "Other ${i}"@en ;` : ""
    out += `
ex:C${i} a owl:Class ;
    rdfs:label "Class ${label}"@en ;${second}
    skos:prefLabel "Class number ${i}"@en ;
    skos:definition "A class numbered ${i}."@en ;
    rdfs:subClassOf ex:C${(i + 1) % n} .
`
  }
  return out
}

scenario("big-labels", "a labelled vocabulary over 2 MB: keystroke outside every label", async () => {
  const target = scaled(2_400_000)
  const m = 1000
  let n = Math.ceil(target / 200)
  let doc = labelledDoc(m, n)
  while (doc.length < target) doc = labelledDoc(m, (n = Math.ceil(n * 1.05)))
  await withDir("turtle-bench-labels-", async (ws) => {
    const file = path.join(ws, "labels.ttl")
    fs.writeFileSync(file, doc)
    await withServer(ws, async (s) => {
      const u = uriOf(file)
      s.open(u, doc)
      const first = await s.diagnosticsFor(u, WAIT)
      const codes = new Set(first.map((d) => d.code))
      expect(codes.has("duplicate-label") && codes.has("multiple-labels"), "big-labels: no label findings to keep")
      const size = `${n} classes and ${m} unlabelled subjects, ${(doc.length / 1024 / 1024).toFixed(1)} MB`
      // Each keystroke is in a name of the unlabelled block, two subjects or
      // more from the prefixes and far from the classes: the statements the
      // splice parses again hold no label, and the index's change set is
      // empty.
      const keys = await time(20, async (i) => {
        doc = typeAt(s, u, doc, `"Person ${i + 2}"`, `"Person ${i + 2}x"`)
        await s.diagnosticsFor(u, WAIT)
      })
      record("big-labels-keystroke", `big labelled vocabulary: keystroke outside every label -> diagnostics (${size})`, keys, {
        gate: true,
        notes: "the kept label findings brought up to date after an edit with no label in its window and an empty change set",
      })
    })
  })
})

// The memory budget of the command line: the peak
// memory of `format --check` and `check --no-shacl` on the big-file scenario's
// document, at most PEAK_BUDGET bytes per input byte, the median of three runs.
// The peak is mimalloc's peak committed memory, which it prints at exit when
// MIMALLOC_SHOW_STATS=1: the same figure on every system. The resident set from
// /usr/bin/time (`-l` on macOS, `-v` on Linux) is reported beside it but not
// checked, as Linux counts recently freed pages that macOS does not (about 40%
// more for the same commit). On 2026-10-23: 56.9 B per byte; 0.7.1 committed 88.4.
const PEAK_BUDGET = 64
const MIB = { B: 1, KiB: 2 ** 10, MiB: 2 ** 20, GiB: 2 ** 30 }
// Peak memory of one run of the command line, in bytes: { commit, rss }, each null
// when it cannot be read (rss without /usr/bin/time, on Windows).
function peakMemory(cwd, args) {
  const time = "/usr/bin/time"
  const flag = { darwin: "-l", linux: "-v" }[process.platform]
  const timed = flag && fs.existsSync(time)
  const r = spawnSync(timed ? time : serverPath, timed ? [flag, serverPath, ...args] : args, {
    cwd,
    env: { ...serverEnv(), MIMALLOC_SHOW_STATS: "1" },
    encoding: "utf8",
    maxBuffer: 1 << 30,
    timeout: 100000,
  })
  const err = r.stderr ?? ""
  const c = /peak commit:\s*([\d.]+)\s*(GiB|MiB|KiB|B)\b/.exec(err)
  const m =
    timed &&
    (process.platform === "darwin"
      ? /(\d+)\s+maximum resident set size/.exec(err)
      : /Maximum resident set size \(kbytes\):\s*(\d+)/.exec(err))
  return {
    commit: c ? Number(c[1]) * MIB[c[2]] : null,
    rss: m ? Number(m[1]) * (process.platform === "darwin" ? 1 : 1024) : null,
  }
}

scenario("big-file-peak", "peak memory of format --check and check --no-shacl on the big file", async () => {
  // The big-file scenario's document.
  const target = scaled(2_400_000)
  let n = Math.ceil(target / 140)
  let doc = bigDoc(n)
  while (doc.length < target) doc = bigDoc((n = Math.ceil(n * 1.05)))
  const bytes = Buffer.byteLength(doc)
  await withDir("turtle-bench-peak-", async (ws) => {
    fs.writeFileSync(path.join(ws, "huge.ttl"), doc)
    for (const [id, args] of [
      ["peak-format-big", ["format", "--check", "huge.ttl"]],
      ["peak-check-big", ["check", "--no-shacl", "huge.ttl"]],
    ]) {
      const name = `big file: peak memory of ${args.slice(0, -1).join(" ")} (${bytes} bytes)`
      const runs = [0, 1, 2].map(() => peakMemory(ws, args))
      const mb = (b) => (b / 1e6).toFixed(1)
      const rss = runs.every((r) => r.rss != null) ? rank(runs.map((r) => r.rss), 50) : null
      if (runs.some((r) => r.commit == null)) {
        problem(`${id}: mimalloc printed no peak commit (MIMALLOC_SHOW_STATS=1)`)
        continue
      }
      const peak = rank(runs.map((r) => r.commit), 50)
      const perByte = peak / bytes
      const notes =
        `${perByte.toFixed(1)} B committed per input byte (budget ${PEAK_BUDGET}); commit ${runs.map((r) => mb(r.commit)).join(", ")} MB` +
        (rss == null ? "; no resident figure on this system" : `; resident ${mb(rss)} MB, ${(rss / bytes).toFixed(1)} B per byte`)
      rows.push({ id, name, n: runs.length, p50: null, p95: null, max: null, rssMb: rss == null ? null : Math.round(rss / 1e5) / 10, gate: false, notes })
      expect(perByte <= PEAK_BUDGET, `${id}: ${perByte.toFixed(1)} B committed per input byte, over the budget of ${PEAK_BUDGET}`)
    }
  })
})

// Completion where a lot is described: the candidates for an object are the typed
// subjects of the workspace, for a predicate the properties of the subject's type.
// In Turtle, JSON-LD and SPARQL documents, after a prefixed name and after a word.
scenario("typed-completion", "typed completion over 40,000 described subjects", async () => {
  const subjects = scaled(40000)
  const perFile = 1000
  const header2 = `@prefix ex: <http://example.org/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n`
  await withDir("turtle-bench-typed-", async (ws) => {
    fs.writeFileSync(
      path.join(ws, "schema.ttl"),
      `${header2}@prefix owl: <http://www.w3.org/2002/07/owl#> .
ex:Widget a owl:Class ; rdfs:label "Widget" .
ex:Gadget a owl:Class ; rdfs:label "Gadget" .
ex:partOf a owl:ObjectProperty ; rdfs:domain ex:Widget ; rdfs:range ex:Widget ; rdfs:label "part of" .
ex:madeBy a owl:ObjectProperty ; rdfs:domain ex:Widget ; rdfs:range ex:Gadget ; rdfs:label "made by" .
ex:weight a owl:DatatypeProperty ; rdfs:domain ex:Widget ; rdfs:label "weight" .
`,
    )
    for (let f = 0; f * perFile < subjects; f++) {
      let out = header2
      for (let i = f * perFile; i < Math.min(subjects, (f + 1) * perFile); i++)
        out += `\nex:w${i} a ex:Widget ;\n    rdfs:label "Widget ${i}" ;\n    ex:partOf ex:w${(i + 1) % subjects} .\n`
      fs.writeFileSync(path.join(ws, `widgets${f}.ttl`), out)
    }
    await withServer(ws, async (s) => {
      record("typed-index", `typed completion: initial index of ${subjects} described subjects`, [s.indexMs])
      // Completion at the end of `line` in an unsaved document `head + line +
      // tail`; `want` is a label the answer must hold.
      const complete = async (id, name, line, { head = `${header2}\n`, tail = "", ext = "ttl", lang = "turtle", want } = {}) => {
        const u = uriOf(path.join(ws, `${id}.${ext}`))
        const doc = head + line + tail
        s.open(u, doc, lang)
        await s.diagnosticsFor(u, WAIT)
        const pos = positionAt(doc, head.length + line.length)
        let labels = []
        let bytes = 0
        const samples = await time(20, async () => {
          const res = await s.request("textDocument/completion", { textDocument: { uri: u }, position: pos })
          labels = (Array.isArray(res) ? res : (res?.items ?? [])).map((i) => i.label)
          bytes = JSON.stringify(res).length
        })
        record(id, name, samples, { notes: `${labels.length} items, ${(bytes / 1024).toFixed(0)} KB` })
        expect(labels.length > 0, `${name}: no completion items`)
        if (want) expect(labels.includes(want), `${name}: no item ${want} (${labels.slice(0, 10).join(", ")})`)
        s.close(u)
      }
      await complete("typed-object", "typed completion: object of ex:partOf (range ex:Widget)", "ex:fresh ex:partOf ")
      await complete("typed-predicate", "typed completion: predicate of an ex:Widget", "ex:fresh a ex:Widget ; ")
      // A word, not a prefixed name: every described subject is a candidate,
      // its IRI shortened with each of the document's prefixes (A2-14).
      const more = Array.from({ length: 40 }, (_, i) => `@prefix ns${i}: <http://example.org/ns${i}/> .\n`).join("")
      await complete("typed-object-word", "typed completion: a word as object of ex:partOf, 40 more prefixes", "ex:fresh ex:partOf w1", {
        head: `${header2}${more}\n`,
        want: "ex:w1",
      })
      // JSON-LD keys: the candidates are the workspace's terms in a namespace,
      // of which only the three properties fit a key (A2-15).
      const jsonld = (context) => ({ head: `{\n  "@context": ${context},\n  "@id": "http://example.org/fresh",\n  "`, tail: "\n}\n", ext: "jsonld", lang: "jsonld" })
      await complete("typed-jsonld-prefixed", "typed completion: JSON-LD key ex: over the ex: namespace", "ex:", {
        ...jsonld(`{"ex": "http://example.org/"}`),
        want: "ex:partOf",
      })
      await complete("typed-jsonld-word", "typed completion: JSON-LD key word w under @vocab", "w", {
        ...jsonld(`{"@vocab": "http://example.org/", "ex": "http://example.org/"}`),
        want: "weight",
      })
      // A word in a SPARQL query, in an object (A2-14's order in SPARQL).
      await complete("typed-sparql-word", "typed completion: SPARQL word as object of ex:partOf", "w1", {
        head: "PREFIX ex: <http://example.org/>\nSELECT * WHERE { ?s ex:partOf ",
        tail: " }\n",
        ext: "rq",
        lang: "sparql",
        want: "ex:w1",
      })
      recordRss("rss-typed", "typed completion: server RSS", rssMb(s.proc.pid))
    })
  })
})

// The classes of a vocabulary in RDF/XML, as OWL API writes them: per class a
// label, a comment and a superclass, and for one in four a restriction.
function rdfXmlDoc(n) {
  const c = (i) => `http://example.org/o#C${String(i).padStart(7, "0")}`
  let out = `<?xml version="1.0"?>
<rdf:RDF xmlns="http://example.org/o#"
     xml:base="http://example.org/o"
     xmlns:owl="http://www.w3.org/2002/07/owl#"
     xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
     xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#">
    <owl:Ontology rdf:about="http://example.org/o"/>
    <owl:ObjectProperty rdf:about="http://example.org/o#partOf"/>
`
  for (let i = 0; i < n; i++) {
    const restriction =
      i % 4 === 0
        ? `        <rdfs:subClassOf>
            <owl:Restriction>
                <owl:onProperty rdf:resource="http://example.org/o#partOf"/>
                <owl:someValuesFrom rdf:resource="${c(i >> 1)}"/>
            </owl:Restriction>
        </rdfs:subClassOf>
`
        : ""
    out += `

    <!-- ${c(i)} (Class ${i}) -->

    <owl:Class rdf:about="${c(i)}">
        <rdfs:subClassOf rdf:resource="${c(i >> 1)}"/>
${restriction}        <rdfs:comment>A class numbered ${i}.</rdfs:comment>
        <rdfs:label xml:lang="en">Class ${i}</rdfs:label>
    </owl:Class>
`
  }
  return out + "</rdf:RDF>\n"
}

// The LSP position of byte `offset` of an ASCII text with \n line ends.
function positionAt(text, offset) {
  const before = text.slice(0, offset).split("\n")
  return { line: before.length - 1, character: before[before.length - 1].length }
}

// Completion in OWL/XML and RDF/XML documents of the big-file size, beside
// files that describe many subjects. In OWL/XML at a full IRI value, whose
// answer walks every described term of the workspace for its namespace; in
// RDF/XML at an element name where a node element goes, whose answer also
// scans on to the end tag that closes the element it is in (`</rdf:RDF>`).
// Each at the end of the document, where the cursor reads all the text before
// it, and in the middle, where the RDF/XML scan reads the half after it. In the
// middle of the RDF/XML document the open tag makes the parse read the rest as
// its content, so fewer classes are described there and fewer items offered.
scenario("xml-completion", "completion in OWL/XML and RDF/XML documents over 2 MB, at the end and in the middle", async () => {
  const target = scaled(2_400_000)
  const subjects = scaled(40000)
  const perFile = 1000
  const sized = (make, perClass) => {
    let n = Math.ceil(target / perClass)
    let doc = make(n)
    while (doc.length < target) doc = make((n = Math.ceil(n * 1.05)))
    return { n, doc }
  }
  const owx = sized(owlXmlDoc, 1100)
  const rdf = sized(rdfXmlDoc, 300)
  const header2 = `@prefix ex: <http://example.org/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n`
  await withDir("turtle-bench-xmlcomp-", async (ws) => {
    for (let f = 0; f * perFile < subjects; f++) {
      let out = header2
      for (let i = f * perFile; i < Math.min(subjects, (f + 1) * perFile); i++)
        out += `\nex:w${i} a ex:Widget ;\n    rdfs:label "Widget ${i}" .\n`
      fs.writeFileSync(path.join(ws, `widgets${f}.ttl`), out)
    }
    await withServer(ws, async (s) => {
      // `line` put into `doc` at `at` (the end: before its last line; the
      // middle: before the class comment there), completed at the end of
      // `typed` in it.
      const complete = async (id, name, file, { n, doc }, at, line, typed) => {
        const where = at === "end" ? doc.lastIndexOf("</") : doc.indexOf(`<!-- `, Math.floor(doc.length / 2))
        const text = doc.slice(0, where) + line + doc.slice(where)
        const offset = where + line.indexOf(typed) + typed.length
        const u = uriOf(path.join(ws, file))
        s.open(u, text, "xml")
        await s.diagnosticsFor(u, WAIT)
        const position = positionAt(text, offset)
        let items = 0
        let bytes = 0
        const samples = await time(20, async () => {
          const res = await s.request("textDocument/completion", { textDocument: { uri: u }, position })
          items = (Array.isArray(res) ? res : (res?.items ?? [])).length
          bytes = JSON.stringify(res).length
        })
        const size = `${n} classes, ${(text.length / 1024 / 1024).toFixed(1)} MB`
        record(id, `${name} (${size})`, samples, {
          notes: `${items} items, ${(bytes / 1024).toFixed(0)} KB; cursor at byte ${offset} of ${text.length}; ${subjects} described subjects beside`,
        })
        expect(items > 0, `${id}: no completion items`)
        s.close(u)
      }
      const owxLine = `    <SubClassOf>\n        <Class abbreviatedIRI="obo:EX_0000001"/>\n        <Class IRI="http://purl.obolibrary.org/obo/EX_00001"/>\n    </SubClassOf>\n`
      const owxTyped = `IRI="http://purl.obolibrary.org/obo/EX_00001`
      await complete("owx-completion", "OWL/XML: IRI value completion at the end", "end.owx", owx, "end", owxLine, owxTyped)
      await complete("owx-completion-middle", "OWL/XML: IRI value completion in the middle", "middle.owx", owx, "middle", owxLine, owxTyped)
      const rdfLine = `    <C00001\n`
      await complete("rdfxml-completion", "RDF/XML: element name completion at the end", "end.rdf", rdf, "end", rdfLine, "<C00001")
      await complete("rdfxml-completion-middle", "RDF/XML: element name completion in the middle", "middle.rdf", rdf, "middle", rdfLine, "<C00001")
      recordRss("rss-xml-completion", "XML completion: server RSS", rssMb(s.proc.pid))
    })
  })
})

// The RDF/XML document of xml-completion at the big-file size: RDF/XML is not
// spliced, so every keystroke parses the whole file and builds the IRI of
// every element and attribute name again (A4-2).
scenario("big-rdfxml", "an RDF/XML document over 2 MB: open and keystroke", async () => {
  const target = scaled(2_400_000)
  let n = Math.ceil(target / 300)
  let doc = rdfXmlDoc(n)
  while (doc.length < target) doc = rdfXmlDoc((n = Math.ceil(n * 1.05)))
  await withDir("turtle-bench-rdfxml-", async (ws) => {
    const file = path.join(ws, "onto.rdf")
    fs.writeFileSync(file, doc)
    await withServer(ws, async (s) => {
      const u = uriOf(file)
      s.open(u, doc, "xml")
      const t = performance.now()
      await s.diagnosticsFor(u, WAIT)
      const size = `${n} classes, ${(doc.length / 1024 / 1024).toFixed(1)} MB`
      record("big-rdfxml-open", `RDF/XML: didOpen -> diagnostics (${size})`, [performance.now() - t])
      const keys = await keystrokes(s, u, doc, 20, (i) => [`>Class ${i}<`, `>Class ${i}x<`])
      const rss = rssMb(s.proc.pid)
      // Read as RDF/XML: a symbol per class at least.
      const symbols = (await s.request("textDocument/documentSymbol", { textDocument: { uri: u } }))?.length ?? 0
      expect(symbols >= n, `big-rdfxml: ${symbols} document symbols for ${n} classes, so the file was not read as RDF/XML`)
      record("big-rdfxml-keystroke", `RDF/XML: keystroke -> diagnostics (${size})`, keys.samples, { gate: true, notes: `${symbols} symbols` })
      recordRss("rss-big-rdfxml", "RDF/XML: server RSS after the edits", rss)
    })
  })
})

// The big-file document inside one TriG graph block, typed in past its 64th
// statement, where the splice looked for the block's indentation only in the
// first 64 (A1-9). The parse path is read from a second server with
// TURTLE_LSP_CHECK_INCREMENTAL=1 (which also parses each edit in full, so it is
// not the timed one): Fallback(Unsure) before the fix, Spliced after.
scenario("big-trig", "the big file inside one TriG graph block: open and keystroke past statement 64", async () => {
  const target = scaled(2_400_000)
  let n = Math.ceil(target / 140)
  while (bigDoc(n).length < target) n = Math.ceil(n * 1.05)
  // At least 64 statements of the block before the first one typed in.
  n = Math.max(n, 200)
  const body = bigDoc(n).slice(header.length).replace(/^(?=.)/gm, "    ")
  let doc = `${header}\nex:g {${body}}\n`
  const first = n >> 1
  expect(first > 64, `big-trig: the keystrokes start at statement ${first}, not past 64`)
  const step = (i) => [`"Person ${first + i}"`, `"Person ${first + i}x"`]
  await withDir("turtle-bench-trig-big-", async (ws) => {
    const file = path.join(ws, "big.trig")
    fs.writeFileSync(file, doc)
    const size = `${n} statements in one block, ${(doc.length / 1024 / 1024).toFixed(1)} MB`
    // How the first keystrokes are parsed, on a server that logs it.
    let paths = []
    const check = "TURTLE_LSP_CHECK_INCREMENTAL"
    const was = process.env[check]
    process.env[check] = "1"
    try {
      await withServer(ws, async (s) => {
        const u = uriOf(file)
        s.open(u, doc, "trig")
        const errors = (await s.diagnosticsFor(u, WAIT)).filter((d) => d.severity === 1).length
        expect(errors === 0, `big-trig: ${errors} errors in the document`)
        // Every subject is in the graph block.
        const symbols = await s.request("textDocument/documentSymbol", { textDocument: { uri: u } })
        const inBlock = symbols?.find((x) => x.name === "ex:g" && x.detail === "graph")?.children?.length ?? 0
        expect(inBlock >= n, `big-trig: ${inBlock} of ${n} subjects in the graph block ex:g`)
        await keystrokes(s, u, doc, 3, step)
        // A request answered after the logs of the last keystroke.
        await s.request("textDocument/hover", { textDocument: { uri: u }, position: { line: 0, character: 0 } })
        const said = `incremental: ${u} `
        paths = s.logs.filter((m) => m.startsWith(said)).map((m) => m.slice(said.length))
      })
    } finally {
      if (was === undefined) delete process.env[check]
      else process.env[check] = was
    }
    const edited = paths.slice(-3)
    expect(
      edited.length === 3 && edited.every((p) => p === "Spliced" || p === "Fallback(Unsure)"),
      `big-trig: the keystrokes were not parsed as edits in a closed graph block past its 64th statement (${paths.join(", ") || "no parse logged"})`,
    )
    await withServer(ws, async (s) => {
      const u = uriOf(file)
      s.open(u, doc, "trig")
      const t = performance.now()
      await s.diagnosticsFor(u, WAIT)
      record("big-trig-open", `TriG: didOpen -> diagnostics (${size})`, [performance.now() - t])
      const keys = await keystrokes(s, u, doc, 20, step)
      record("big-trig-keystroke", `TriG: keystroke past statement 64 of the block -> diagnostics (${size})`, keys.samples, {
        gate: true,
        notes: `statement ${first} on; parse path ${[...new Set(edited)].join(", ")}`,
      })
    })
  })
})

scenario("trig-shacl", "200 TriG datasets and one shape: didSave validation and typing", async () => {
  const datasets = scaled(200)
  const per = 50
  const trig = (f) => {
    let out = `${header}\nex:g${f} {\n`
    for (let i = 0; i < per; i++)
      out += `  ex:d${f}_${i} a foaf:Person ;\n      foaf:name "Person ${i}" ;\n      foaf:knows ex:d${f}_${(i + 1) % per} .\n`
    return out + "}\n"
  }
  await withDir("turtle-bench-trig-", async (ws) => {
    for (let f = 0; f < datasets; f++) fs.writeFileSync(path.join(ws, `data${f}.trig`), trig(f))
    fs.writeFileSync(path.join(ws, "shapes.ttl"), personShape())
    await withServer(ws, async (s) => {
      record("trig-index", `TriG: initial index of ${datasets} datasets`, [s.indexMs])
      const file = path.join(ws, "data0.trig")
      const doc = fs.readFileSync(file, "utf8")
      const u = uriOf(file)
      s.open(u, doc, "trig")
      await s.diagnosticsFor(u, WAIT)
      await shaclRounds(s, u, doc, (t, k) => t.replace(`"Person ${k}"`, `"Person ${k}x"`), {
        id: "trig-shacl",
        label: `${datasets} TriG datasets, ${datasets * per * 3} triples, 1 shape`,
        saves: 20,
      })
      recordRss("rss-trig", "TriG: server RSS at the end", rssMb(s.proc.pid))
    })
  })
})

// A dataset that states a subclass of a target class, or a triple of a shape,
// can change the results of every focus node, the shared ones too: it is
// validated on all of them, the others only on the nodes they reach.
scenario("trig-shacl-widen", "TriG datasets over shared data, two of which state a subclass or a shape triple: didSave validation and typing", async () => {
  const datasets = scaled(50)
  const people = scaled(10000)
  const per = 50
  const trig = (f, extra = "") => {
    let out = `${header}\nex:g${f} {\n${extra}`
    for (let i = 0; i < per; i++) out += `  ex:d${f}_${i} a foaf:Person ;\n      foaf:name "Person ${i}" .\n`
    return out + "}\n"
  }
  await withDir("turtle-bench-trig-widen-", async (ws) => {
    let shared = header
    for (let i = 0; i < people; i++) shared += `ex:p${i} a foaf:Person ; foaf:name "Person ${i}" ; foaf:knows ex:p${(i + 1) % people} .\n`
    fs.writeFileSync(path.join(ws, "people.ttl"), shared)
    fs.writeFileSync(path.join(ws, "shapes.ttl"), personShape())
    fs.writeFileSync(path.join(ws, "data0.trig"), trig(0, "  ex:Student rdfs:subClassOf foaf:Person .\n"))
    fs.writeFileSync(path.join(ws, "data1.trig"), trig(1, '  ex:PersonShape rdfs:comment "a person" .\n'))
    for (let f = 2; f < datasets; f++) fs.writeFileSync(path.join(ws, `data${f}.trig`), trig(f))
    await withServer(ws, async (s) => {
      const file = path.join(ws, "data0.trig")
      const doc = fs.readFileSync(file, "utf8")
      const u = uriOf(file)
      s.open(u, doc, "trig")
      await s.diagnosticsFor(u, WAIT)
      await shaclRounds(s, u, doc, (t, k) => t.replace(`"Person ${k}"`, `"Person ${k}x"`), {
        id: "trig-shacl-widen",
        label: `${datasets} TriG datasets over ${people * 3} shared triples, 2 that widen`,
        saves: 10,
      })
    })
  })
})

scenario("document-symbol-rss", "memory after documentSymbol on a 100,000-triple file", async () => {
  const subjects = scaled(25000)
  const doc = bigDoc(subjects)
  await withDir("turtle-bench-symbols-", async (ws) => {
    const file = path.join(ws, "triples.ttl")
    fs.writeFileSync(file, doc)
    await withServer(ws, async (s) => {
      const u = uriOf(file)
      s.open(u, doc)
      await s.diagnosticsFor(u, WAIT)
      const before = rssMb(s.proc.pid)
      let count = 0
      let bytes = 0
      const samples = await time(20, async () => {
        const res = await s.request("textDocument/documentSymbol", { textDocument: { uri: u } })
        count = res.length
        bytes = JSON.stringify(res).length
      })
      const after = rssMb(s.proc.pid)
      record("symbols-100k", `documentSymbol (${subjects * 4} triples)`, samples, {
        rssMb: after,
        notes: `${count} symbols, ${(bytes / 1024 / 1024).toFixed(1)} MB response; RSS ${before ?? "?"} -> ${after ?? "?"} MB`,
      })
      recordRss("rss-symbols-before", "documentSymbol on a 100k-triple file: RSS before the first request", before)
      recordRss("rss-symbols-after", "documentSymbol on a 100k-triple file: RSS after 20 requests", after)
    })
  })
})

// The 100,000-triple document of document-symbol-rss with one SHACL-SPARQL
// shape at its end: requests on a small part of it. Range tokens for 60 lines
// scanned the whole file (A3-13); completion and hover outside any string
// scanned every triple for embedded queries first, and completion inside the
// shape's query found it by that scan (A2-12).
scenario("requests-100k", "range tokens, completion and hover in a 100,000-triple file", async () => {
  const subjects = scaled(25000)
  const blank = " ".repeat(16)
  const doc =
    bigDoc(subjects) +
    `
@prefix sh: <http://www.w3.org/ns/shacl#> .
ex:prefixes sh:declare [ sh:prefix "foaf" ; sh:namespace "http://xmlns.com/foaf/0.1/" ] .
ex:PersonShape a sh:NodeShape ;
    sh:targetClass foaf:Person ;
    sh:sparql [
        sh:prefixes ex:prefixes ;
        sh:select """
            SELECT $this WHERE {
                $this foaf:knows ?other .
${blank}
            }""" ] .
`
  const lines = doc.split("\n").length
  await withDir("turtle-bench-requests-", async (ws) => {
    const file = path.join(ws, "triples.ttl")
    fs.writeFileSync(file, doc)
    await withServer(ws, async (s) => {
      const u = uriOf(file)
      s.open(u, doc)
      await s.diagnosticsFor(u, WAIT)
      const size = `${subjects * 4} triples`
      // 60 lines at 20 places spread over the file, as a scroll asks.
      const counts = []
      const ranges = await time(20, async (i) => {
        const line = Math.floor(((i + 0.5) * Math.max(0, lines - 60)) / 20)
        const range = { start: { line, character: 0 }, end: { line: line + 60, character: 0 } }
        const res = await s.request("textDocument/semanticTokens/range", { textDocument: { uri: u }, range })
        counts.push((res?.data?.length ?? 0) / 5)
      })
      record("semantic-tokens-range-100k", `semanticTokens/range of 60 lines (${size})`, ranges, {
        notes: `${Math.min(...counts)}-${Math.max(...counts)} tokens a range`,
      })
      expect(Math.min(...counts) > 0, `semantic-tokens-range-100k: a range of 60 lines got no tokens`)
      expect(Math.max(...counts) <= 60 * 20, `semantic-tokens-range-100k: ${Math.max(...counts)} tokens for 60 lines, so not a range`)

      // A predicate in the middle of the file, outside any string, and the
      // query's empty line; found before the clock starts.
      const mid = `ex:p${subjects >> 1} a foaf:Person ;\n    foaf:na`
      const predicate = positionOf(doc, mid)
      const inName = positionOf(doc, mid, mid.length - 2)
      const inQuery = positionOf(doc, `?other .\n${blank}`)
      const labelsAt = async (position) => {
        const res = await s.request("textDocument/completion", { textDocument: { uri: u }, position })
        return (Array.isArray(res) ? res : (res?.items ?? [])).map((i) => i.label)
      }
      let outside = []
      const completions = await time(20, async () => {
        outside = await labelsAt(predicate)
      })
      record("completion-100k", `completion of a predicate outside any string (${size})`, completions, { notes: `${outside.length} items` })
      expect(outside.length > 0 && !outside.includes("OPTIONAL"), `completion-100k: no Turtle items outside the query (${outside.slice(0, 10).join(", ")})`)

      let hovered = null
      const hovers = await time(20, async () => {
        hovered = await s.request("textDocument/hover", { textDocument: { uri: u }, position: inName })
      })
      record("hover-100k", `hover on a predicate outside any string (${size})`, hovers, { notes: hovered ? "hover" : "no hover" })
      expect(hovered != null, "hover-100k: no hover on foaf:name")

      // Inside the shape's sh:select, at the end of the file.
      let inside = []
      const embedded = await time(20, async () => {
        inside = await labelsAt(inQuery)
      })
      record("embedded-completion-100k", `completion inside an sh:select query (${size})`, embedded, { notes: `${inside.length} items` })
      expect(inside.includes("OPTIONAL"), `embedded-completion-100k: no SPARQL keyword in the query (${inside.slice(0, 10).join(", ")})`)
    })
  })
})

// Reference lenses of a Turtle file beside 1,000 SPARQL files, which name its
// subjects: each codeLens/resolve counts the uses in the queries too, and
// checked every query file on disk for each lens (A8-14). With file watching
// (-watched: the client registers watchers) a stat per file; without
// (-walk) a walk of the folders as well.
scenario("lens-resolve", "codeLens then 100 resolves beside 1,000 SPARQL files, with and without file watching", async () => {
  const queries = scaled(1000)
  const subjects = 200
  const doc = bigDoc(subjects)
  await withDir("turtle-bench-lens-", async (ws) => {
    const file = path.join(ws, "data.ttl")
    fs.writeFileSync(file, doc)
    for (let f = 0; f < queries; f++) {
      const dir = path.join(ws, `q${f % 10}`)
      fs.mkdirSync(dir, { recursive: true })
      const query = `PREFIX ex: <http://example.org/>\nPREFIX foaf: <http://xmlns.com/foaf/0.1/>\nSELECT ?name WHERE { ex:p${f % subjects} foaf:name ?name }\n`
      fs.writeFileSync(path.join(dir, `q${f}.rq`), query)
    }
    for (const watched of [false, true]) {
      const id = watched ? "lens-resolve-watched" : "lens-resolve-walk"
      const capabilities = watched ? { workspace: { didChangeWatchedFiles: { dynamicRegistration: true } } } : {}
      await withServer(
        ws,
        async (s) => {
          const registered = s.serverRequests.some(
            (r) => r.method === "client/registerCapability" && r.params.registrations.some((g) => g.method === "workspace/didChangeWatchedFiles"),
          )
          expect(registered === watched, `${id}: the server ${registered ? "registered" : "did not register"} file watchers`)
          const u = uriOf(file)
          s.open(u, doc)
          await s.diagnosticsFor(u, WAIT)
          const lenses = await s.request("textDocument/codeLens", { textDocument: { uri: u } })
          expect(lenses.length >= 100, `${id}: ${lenses.length} lenses, fewer than the 100 to resolve`)
          // The first resolve reads and parses every query file: not timed.
          await s.request("codeLens/resolve", lenses[0])
          const titles = []
          const samples = await time(Math.min(100, lenses.length), async (i) => {
            titles[i] = (await s.request("codeLens/resolve", lenses[i]))?.command?.title ?? ""
          })
          // ex:p<k> has one use in the Turtle (ex:p<k-1> foaf:knows it); more are in the queries.
          const counts = titles.map((t) => Number(/^\d+/.exec(t)?.[0] ?? 0))
          expect(counts.some((c) => c > 1), `${id}: no lens counted a use in the SPARQL files (${titles.slice(0, 3).join(", ")})`)
          record(id, `codeLens/resolve beside ${queries} SPARQL files (${watched ? "file watching" : "no watchers: folders walked"})`, samples, {
            notes: `${lenses.length} lenses; first: ${titles[0]}`,
          })
        },
        { capabilities },
      )
    }
  })
})

// The command-line check, as a CI job runs it: wall time of a whole process.
function runCheck(cwd, extraArgs, runs) {
  let status = null
  let outBytes = 0
  const samples = []
  for (let i = 0; i < runs; i++) {
    const t = performance.now()
    const r = spawnSync(serverPath, ["check", "--root", cwd, ...extraArgs, cwd], {
      cwd,
      env: serverEnv(),
      encoding: "utf8",
      maxBuffer: 1 << 30,
      timeout: 100000,
    })
    samples.push(performance.now() - t)
    status = r.status ?? `signal ${r.signal}`
    outBytes = (r.stdout ?? "").length
  }
  return { samples, status, outBytes }
}

scenario("check-cli", "the check command over the shared workspace, SHACL included", async () => {
  const { ws } = sharedWorkspace()
  addShape(ws)
  const r = runCheck(ws, [], 10)
  record("check-workspace", `check: ${FILES + 2} files, ${(FILES * 200 + SUBJECTS) * 4} triples, 1 shape`, r.samples, {
    notes: `exit ${r.status}, ${r.outBytes} bytes of report`,
  })
  expect(r.status === 0, `check over the workspace: expected exit 0, got ${r.status}`)
})

// `check` where every `owl:imports` is an ontology of the workspace, in a tree
// of many folders and few files: the time is that of walking the folders. One
// walk finds the files; a second one, for catalogs, has nothing to find.
scenario("check-imports", "the check command over many folders, every import an ontology of the workspace", async () => {
  const folders = scaled(5000)
  await withDir("turtle-bench-check-imports-", async (ws) => {
    // 50 folders in each folder of the root.
    for (let i = 0; i < folders; i++) fs.mkdirSync(path.join(ws, `d${Math.floor(i / 50)}`, `e${i % 50}`), { recursive: true })
    const iri = (n) => `<http://example.org/onto${n}>`
    const imports = [[1, 2], [2], []]
    imports.forEach((of, n) => {
      const lines = [`${iri(n)} a owl:Ontology .`, ...of.map((m) => `${iri(n)} owl:imports ${iri(m)} .`)]
      fs.writeFileSync(path.join(ws, `onto${n}.ttl`), `@prefix owl: <http://www.w3.org/2002/07/owl#> .\n${lines.join("\n")}\n`)
    })
    const r = runCheck(ws, [], 20)
    record("check-imports", `check: ${folders} folders, ${imports.length} ontologies, ${imports.flat().length} imports between them`, r.samples, {
      notes: `exit ${r.status}, ${r.outBytes} bytes of report`,
    })
    expect(r.status === 0, `check-imports: expected exit 0, got ${r.status}`)
  })
})

// `format` rewriting every file of a tree, against `format --check` on the
// same tree. A write is one open, write and rename a file, with no sync
// (the rename is atomic; a power loss just after the run can lose the new
// text). The target is a writing run within WRITE_TARGET times the reading
// run: the row says how far it is, and the run does not fail on it (the
// files are written one after another; the reading run is parallel).
const WRITE_TARGET = 3
scenario("cli-format-write", "format rewriting 2,000 unformatted files, against format --check on the same tree", async () => {
  const files = scaled(2000)
  const runs = 5
  const fill = (ws) => {
    for (let i = 0; i < files; i++) fs.writeFileSync(path.join(ws, `f${i}.ttl`), `@prefix ex: <http://example.org/> .\nex:s${i} a ex:Thing ; ex:name "Thing ${i}" .\n`)
  }
  const format = (ws, extra = []) => {
    const t = performance.now()
    const r = spawnSync(serverPath, ["format", "--root", ws, ...extra, ws], { cwd: ws, env: serverEnv(), encoding: "utf8", maxBuffer: 1 << 30, timeout: 100000 })
    return { ms: performance.now() - t, status: r.status ?? `signal ${r.signal}` }
  }
  const spread = (samples) => `${round1(Math.min(...samples))} to ${round1(Math.max(...samples))} ms`
  const checks = []
  const writes = []
  // A new tree for each writing run: the run before left it formatted.
  for (let i = 0; i < runs; i++) {
    await withDir("turtle-bench-write-", async (ws) => {
      fill(ws)
      const check = format(ws, ["--check"])
      expect(check.status === 1, `cli-format-write: format --check on unformatted files: expected exit 1, got ${check.status}`)
      checks.push(check.ms)
      const write = format(ws)
      expect(write.status === 0, `cli-format-write: format: expected exit 0, got ${write.status}`)
      writes.push(write.ms)
      const after = format(ws, ["--check"])
      expect(after.status === 0, `cli-format-write: format --check after format: expected exit 0, got ${after.status}`)
    })
  }
  record("format-check-tree", `format --check: ${files} unformatted files`, checks, { notes: `${spread(checks)}` })
  const ratio = rank(writes, 50) / rank(checks, 50)
  record("format-write-tree", `format: ${files} unformatted files rewritten`, writes, {
    notes: `${ratio.toFixed(2)}x format --check (target ${WRITE_TARGET}x); ${spread(writes)}`,
  })
})

// Every line uses two prefixes the file never declares: two diagnostics a line,
// each with the candidates for its declaration looked up.
scenario("undeclared-prefix", "a 20,000-line file full of undeclared prefixes", async () => {
  const lines = scaled(20000)
  let doc = ""
  for (let i = 0; i < lines; i++) doc += `<http://example.org/s${i}> foaf:name "n${i}" ; rdfs:label "l${i}" .\n`
  await withDir("turtle-bench-prefix-", async (ws) => {
    const file = path.join(ws, "undeclared.ttl")
    fs.writeFileSync(file, doc)
    await withServer(ws, async (s) => {
      let count = 0
      const opens = await time(10, async (i) => {
        const o = uriOf(path.join(ws, `open${i}.ttl`))
        s.open(o, doc + `# ${i}\n`)
        count = (await s.diagnosticsFor(o, WAIT)).length
        s.close(o)
      })
      record("prefix-open", `undeclared prefixes: didOpen -> diagnostics (${lines} lines)`, opens, { notes: `${count} diagnostics` })
      expect(count >= lines, `undeclared prefixes: expected at least ${lines} diagnostics, got ${count}`)
      const u = uriOf(file)
      s.open(u, doc)
      await s.diagnosticsFor(u, WAIT)
      let text = doc
      const keys = await time(20, async (i) => {
        text = typeAt(s, u, text, `"n${i}"`, `"n${i}x"`)
        await s.diagnosticsFor(u, WAIT)
      })
      record("prefix-keystroke", `undeclared prefixes: keystroke -> diagnostics (${lines} lines)`, keys, { gate: true })
      recordRss("rss-prefix", "undeclared prefixes: server RSS at the end", rssMb(s.proc.pid))
    })
    // Every problem, as before the concise format's default cap.
    const r = runCheck(ws, ["--no-shacl", "--max-problems", "0"], 3)
    record("check-prefix", `check: ${lines}-line undeclared-prefix file`, r.samples, {
      notes: `exit ${r.status}, ${(r.outBytes / 1024).toFixed(0)} KB of report`,
    })
    expect(r.status === 1, `check over the undeclared-prefix file: expected exit 1, got ${r.status}`)
  })
})

// ---- run

if (args.list) {
  for (const sc of SCENARIOS) console.log(`${sc.name.padEnd(20)} ${sc.about}`)
  process.exit(0)
}
const only = args.only ? new Set(args.only.split(",")) : null
for (const o of only ?? []) {
  if (SCENARIOS.some((sc) => sc.name === o)) continue
  console.error(`unknown scenario ${o}; --list shows them`)
  process.exit(2)
}

const started = new Date()
const load1 = os.loadavg()[0]
try {
  for (const sc of SCENARIOS) {
    if (only && !only.has(sc.name)) continue
    // A scenario that throws is a problem, not the end of the run: the others still
    // run, and the temporary folders are removed on the way out.
    try {
      await sc.run()
    } catch (e) {
      problem(`scenario ${sc.name}: ${e.stack ?? e}`)
    }
  }
} finally {
  if (shared) fs.rmSync(shared.ws, { recursive: true, force: true })
}

let commit = process.env.GITHUB_SHA
if (!commit) {
  try {
    commit = execFileSync("git", ["rev-parse", "HEAD"], { cwd: here, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim()
  } catch {}
}
const meta = {
  date: started.toISOString(),
  commit: commit ?? null,
  platform: `${process.platform}-${process.arch}`,
  node: process.version,
  cpus: os.cpus().length,
  load1: Math.round(load1 * 100) / 100,
  scale: SCALE,
  params: { subjects: SUBJECTS, files: FILES },
  scenarios: only ? [...only] : SCENARIOS.map((sc) => sc.name),
}

console.log(`\nturtle-lsp perf (${SUBJECTS} subjects in big.ttl, ${FILES} workspace files; scale ${SCALE}; load ${meta.load1} on ${meta.cpus} cpus)\n`)
console.table(
  rows.map((r) => ({
    metric: r.name,
    n: r.n,
    "p50 ms": r.p50 ?? "",
    "p95 ms": r.p95 ?? (r.max == null ? "" : `max ${r.max}`),
    "RSS MB": r.rssMb ?? "",
    notes: r.notes,
  })),
)
// The JSON-LD budgets (docs/specs/jsonld.md); tests/jsonld_budget.rs asserts
// them on the engine in release builds.
if (openRatio !== undefined)
  console.log(`JSON-LD budgets: open ${openRatio.toFixed(2)}x Turtle (budget 3x); keystroke p50 ${jsonldKeystrokeP50} ms (budget 10 ms)`)
if (rows.some((r) => r.id.startsWith("rss-")) && rows.every((r) => r.rssMb == null)) console.log("RSS is not readable on this system: the memory figures are empty.")

if (args.json) {
  fs.mkdirSync(path.dirname(path.resolve(args.json)), { recursive: true })
  fs.writeFileSync(args.json, JSON.stringify({ schema: 1, meta, rows, problems }, null, 2) + "\n")
  console.log(`wrote ${args.json}`)
}
if (problems.length) {
  console.error(`\n${problems.length} problem(s):\n${problems.map((p) => `  ${p.split("\n")[0]}`).join("\n")}`)
  process.exitCode = 1
}
