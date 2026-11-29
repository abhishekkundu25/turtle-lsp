// The RDF Toolbox page: one input (a set of files) and four tools over it.
// The engine (turtle-lsp as WebAssembly) runs in a worker; every change to
// the input is analysed again, and only the answer to the latest input is shown.
// A query the SPARQL tab runs goes to a second engine worker (query-run.js),
// made on the first Run, so that Cancel and the time limit can end it.
import { SETS } from "./samples.js"
import { $, esc } from "./dom.js"
import { lineStarts, offsetOf, lineAt, applyEdits } from "./text.js"
import { KNOWN, picked, walkDropped, admit, limitsNote, readUtf8 } from "./files.js"
import { createQueryRunner, Stopped, INFERRED, EXPORTS, inferredNote } from "./query-run.js"
import { exampleInput, whereShown, SETTINGS_FILE } from "./code-example.js"

const TOOLS = [
  { id: "format", name: "Format", glyph: "¶", job: "Lays the file out again. The graph (or the query's algebra) is checked to be the same before anything is shown." },
  { id: "validate", name: "Validate", glyph: "✓", job: "Every problem turtle-lsp finds in the RDF files, with its fixes." },
  { id: "shacl", name: "SHACL", glyph: "◆", job: "The data checked against the shapes in the input." },
  { id: "sparql", name: "SPARQL", glyph: "?", job: "Runs the query over the input's RDF files; its problems and fixes, and the query formatted." },
]
const DEBOUNCE_MS = 200
const SEVERITY = { 1: "Error", 2: "Warning", 3: "Info", 4: "Hint" }
// Problems listed at first, and added by each "Show more": a file with
// thousands would otherwise freeze the tab for seconds.
const PAGE = 500
// The input shows lines of this height; only the lines in view (and
// OVERSCAN more each side) are coloured and drawn.
const LINE_H = 19
const OVERSCAN = 60
const UNDO_STEPS = 20
// A query's time limit in seconds; the watchdog in query-run.js allows a grace past it.
const TIME_LIMIT_S = 30
const MAC = /Mac|iPhone|iPad/.test(navigator.platform)
const RUN_KEY = MAC ? "⌘Enter" : "Ctrl+Enter"
const plural = (n, what) => `${n.toLocaleString("en")} ${what}${n === 1 ? "" : "s"}`

// ---- state -------------------------------------------------------------------

const S = {
  // { name, text, origin }: `origin` is "sample" for a file of a sample set
  // the user has not changed, "own" for one they added or changed.
  files: [],
  current: null, // name of the file in the editor
  // The tool in the address (#validate), else the one a tool page opens on
  // (<html data-tool>, web/site), else Validate.
  tool: [location.hash.slice(1), document.documentElement.dataset.tool].find((id) => TOOLS.some((t) => t.id === id)) ?? "validate",
  // The settings the engine analyses with: a code example's turtle-lsp.json
  // (`?code=`), else none, the defaults.
  settings: null,
  // The code whose example was just opened: its first analysis shows it.
  focus: null,
  result: null, // the latest analysis: { files: [...], hasShapes }
  analysed: {}, // name -> the text the result is about
  currentLine: null, // { name, line } shown highlighted in the editor
  ms: null,
  shown: { validate: PAGE, shacl: PAGE, sparql: PAGE }, // problems listed per tool
  // Steps to take back: { kind: "texts", before, after }, file texts before
  // and after a fix or a formatting; { kind: "files", files }, the files a
  // removal took out (or that the user's files replaced), to put back.
  undo: [],
  queryShown: null, // the name of the query the SPARQL tab shows
  // The last run of each query, by its name: { query, files, reasoning,
  // running, answer, exports, exporting, flash }. `files` and `reasoning` are
  // what it ran over (an export asks again over the same); `answer` is the
  // engine's (or why there is none), kept while a new run goes; `exports`
  // holds the exported texts by format. One query runs at a time: running
  // another cancels it.
  runs: {},
}
// The input is the untouched sample: sample files only (some may be removed).
const untouchedSample = () => S.files.length > 0 && S.files.every((f) => f.origin === "sample")
const fileOf = (name) => S.files.find((f) => f.name === name)
const resultOf = (name) => S.result?.files.find((f) => f.name === name)
const isSparql = (name) => resultOf(name)?.kind === "sparql" || /\.(rq|ru|sparql)$/i.test(name)
// Whether the result still describes `name` as it is now.
const fresh = (name) => S.analysed[name] !== undefined && S.analysed[name] === fileOf(name)?.text
// Where each line of the file starts, worked out once per text.
function startsOf(f) {
  if (f.startsFor !== f.text) {
    f.starts = lineStarts(f.text)
    f.startsFor = f.text
  }
  return f.starts
}

// ---- the worker ------------------------------------------------------------------

let worker = null
let crashes = [] // when the worker died, the last minute
const pending = new Map()
let nextId = 0
function startWorker() {
  const w = (worker = new Worker(new URL("worker.js", import.meta.url), { type: "module" }))
  w.onmessage = ({ data }) => worker === w && received(data)
  w.onerror = w.onmessageerror = (e) => {
    e.preventDefault?.()
    died(w, e.message)
  }
}
function received(data) {
  const p = pending.get(data.id)
  pending.delete(data.id)
  if (!p) return
  if ("ok" in data) p.resolve(data)
  else {
    if (data.crashed) notify("The engine crashed on this input and was restarted. The results shown are from before.")
    p.reject(new Error(data.error))
  }
}
// A worker that failed to load or died answers nothing more: fail what waits
// on it and start another (the third death within a minute leaves the tools
// off until the page reloads).
function died(w, cause) {
  if (worker !== w) return
  w.terminate()
  worker = null
  // The page says so itself (below): what waited on the worker need not repeat it.
  for (const p of pending.values()) p.reject(Object.assign(new Error("the engine stopped" + (cause ? `: ${cause}` : "")), { reported: true }))
  pending.clear()
  const now = Date.now()
  crashes = [...crashes.filter((t) => now - t < 60_000), now]
  if (crashes.length >= 3) {
    notify(`The engine keeps stopping, so the tools are off. Reload the page to try again.${cause ? ` (${cause})` : ""}`)
    setBusy(false)
    return
  }
  notify(`The engine stopped${cause ? ` (${cause})` : ""} and was restarted.`)
  startWorker()
  schedule(true)
}
function ask(op, files, settings) {
  if (!worker) return Promise.reject(new Error("the engine is off"))
  const id = ++nextId
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject })
    worker.postMessage({ id, op, files, settings: settings ?? undefined })
  })
}

let timer = null
let analysing = false // one analysis runs at a time; the next one starts from the text of that moment
let again = false
function setBusy(busy) {
  document.body.dataset.busy = String(busy)
}
// Analyse the input after a pause in typing (now when `now`).
function schedule(now = false) {
  setBusy(true)
  clearTimeout(timer)
  timer = setTimeout(() => ((timer = null), analyse()), now ? 0 : DEBOUNCE_MS)
}
// What each result describes is checked against the text now (`fresh`), so a
// result for slightly older text is shown, and replaced when the next arrives.
async function analyse() {
  if (analysing) {
    again = true
    return
  }
  analysing = true
  try {
    do {
      again = false
      const snapshot = S.files.map((f) => ({ name: f.name, text: f.text }))
      try {
        const { ok, ms } = await ask("analyse", snapshot, S.settings)
        S.result = ok
        S.analysed = Object.fromEntries(snapshot.map((f) => [f.name, f.text]))
        S.ms = ms
        // An example opens on its code: the tab, the file and the line.
        const at = S.focus && whereShown(S.focus, ok)
        S.focus = null
        if (at) {
          S.tool = at.tool
          history.replaceState(null, "", `#${at.tool}`)
        }
        if (S.tool === "shacl" && !ok.hasShapes) S.tool = "validate"
        render()
        if (at) showLocation(at.file, at.range, { focus: false })
        document.body.dataset.ready = "true"
      } catch (e) {
        if (!e.reported) notify(`Analysis failed: ${e.message}`)
      }
    } while (again)
  } finally {
    analysing = false
    if (!timer && !again) setBusy(false)
  }
}

let notifyTimer
function notify(message) {
  const el = $("crash")
  el.textContent = message
  el.hidden = false
  clearTimeout(notifyTimer)
  notifyTimer = setTimeout(() => (el.hidden = true), 6000)
}

// ---- input -----------------------------------------------------------------------

function uniqueName(name) {
  if (!fileOf(name)) return name
  const [, stem, ext] = name.match(/^(.*?)(\.[^.]*)?$/)
  for (let k = 2; ; k++) if (!fileOf(`${stem}-${k}${ext ?? ""}`)) return `${stem}-${k}${ext ?? ""}`
}
// The user's files join the input; they replace an untouched sample, and
// Undo puts the sample back beside them.
function addFiles(list) {
  if (!list.length) return
  const replaced = untouchedSample() ? S.files : null
  if (replaced) {
    S.files = []
    dropRuns(replaced)
    pushUndo({ kind: "files", files: replaced, settings: S.settings })
    S.settings = null
  }
  let first
  for (const f of list) {
    const name = uniqueName(f.name)
    S.files.push({ name, text: f.text, origin: "own" })
    first ??= name
  }
  select(first)
  schedule(true)
  if (replaced) offerUndo(`Your file${list.length === 1 ? "" : "s"} replaced the sample.`)
}
function loadSample(key) {
  openInput(SETS[key].files)
}
// The input becomes `files` ({ name, text }), as a sample, analysed with
// `settings`; nothing of the input before stays, not even its undo steps.
function openInput(files, settings = null) {
  S.files = files.map((f) => ({ name: f.name, text: f.text, origin: "sample" }))
  S.settings = settings
  S.current = null
  S.result = null
  S.analysed = {}
  S.currentLine = null
  S.shown = { validate: PAGE, shacl: PAGE, sparql: PAGE }
  S.undo = []
  runner.cancel()
  S.runs = {}
  hideToast()
  renderUndo()
  select(S.files[0]?.name)
  schedule(true)
}
// Take `gone` (files of the input) out, with an Undo.
function removeFiles(gone, message) {
  if (!gone.length) return
  const out = new Set(gone)
  S.files = S.files.filter((f) => !out.has(f))
  dropRuns(gone)
  pushUndo({ kind: "files", files: gone, settings: S.settings })
  dropSettings()
  select(fileOf(S.current) ? S.current : S.files[0]?.name)
  schedule(true)
  offerUndo(message)
  // The button pressed is gone: the focus goes where the work goes on.
  ;(S.files.length ? $("editor") : $("empty-load")).focus()
}
// The answers of `gone` (files taken out of the input) go with them: a file
// that comes back by Undo, or a new one of the same name, has none.
function dropRuns(gone) {
  for (const { name } of gone) {
    const run = S.runs[name]
    if (!run) continue
    delete S.runs[name]
    if (run.running || run.exporting) runner.cancel()
  }
}
function select(name) {
  S.current = name ?? null
  const f = fileOf(name)
  const ed = $("editor")
  ed.value = f ? f.text : ""
  ed.disabled = !f
  ed.scrollTop = 0
  if (S.currentLine?.name !== name) S.currentLine = null
  renderInput()
  renderTool()
}
// Put `texts` ({ name: text }) into the files; the editor follows its file.
function applyTexts(texts) {
  for (const [name, text] of Object.entries(texts)) {
    const f = fileOf(name)
    if (f && f.text !== text) Object.assign(f, { text, origin: "own" })
  }
  if (S.current in texts) {
    const ed = $("editor")
    const { scrollTop } = ed
    ed.value = fileOf(S.current).text
    ed.scrollTop = scrollTop
  }
  renderInput()
  schedule(true)
}
// A fix or a formatting: replace file texts, and keep the old ones to undo.
function setTexts(texts) {
  const before = {}
  for (const [name, text] of Object.entries(texts)) if (fileOf(name) && fileOf(name).text !== text) before[name] = fileOf(name).text
  if (Object.keys(before).length) pushUndo({ kind: "texts", before, after: Object.fromEntries(Object.keys(before).map((name) => [name, texts[name]])) })
  applyTexts(texts)
}
function pushUndo(step) {
  S.undo.push(step)
  if (S.undo.length > UNDO_STEPS) S.undo.shift()
  // A notice's Undo is for the step before this one.
  hideToast()
  renderUndo()
}
// Take back the last step: a fix or a formatting, in the files it left as it
// made them; a removal, by putting the files back in front (a name taken
// since gets a number).
function undo() {
  const step = S.undo.pop()
  if (!step) return
  if (step.kind === "files") {
    step.files.forEach((f, i) => S.files.splice(i, 0, { ...f, name: uniqueName(f.name) }))
    if ("settings" in step) S.settings = step.settings
    renderUndo()
    select(fileOf(S.current) ? S.current : S.files[0].name)
    schedule(true)
    hideToast()
    return
  }
  hideToast()
  const texts = {}
  let kept = 0
  for (const [name, text] of Object.entries(step.before)) {
    if (fileOf(name)?.text === step.after[name]) texts[name] = text
    else kept++
  }
  applyTexts(texts)
  renderUndo()
  if (kept) notify(`${kept} file${kept === 1 ? " was" : "s were"} edited since and ${kept === 1 ? "was" : "were"} left as ${kept === 1 ? "it is" : "they are"}.`)
}
function renderUndo() {
  $("undo").disabled = !S.undo.length
}

// A notice of a step Undo takes back, with its own Undo button. It stays
// while the focus is in it.
let toastTimer
function offerUndo(message) {
  $("toast-msg").textContent = message
  $("toast").hidden = false
  clearTimeout(toastTimer)
  const later = () => (toastTimer = setTimeout(() => ($("toast").contains(document.activeElement) ? later() : ($("toast").hidden = true)), 10_000))
  later()
}
function hideToast() {
  clearTimeout(toastTimer)
  const toast = $("toast")
  const focused = toast.contains(document.activeElement)
  toast.hidden = true
  if (focused) $(S.files.length ? "editor" : "empty-load").focus()
}
// The guess at a pasted text's syntax, for its name.
function pastedName(text) {
  const body = text.replace(/^\s*(#[^\n]*\n|\s+)*/g, "").replace(/^(\s*(PREFIX|BASE)\b[^\n]*\n)*/gi, "")
  // A JSON object opens with a key, an array with an object; TriG's graph
  // braces hold IRIs and prefixed names.
  if (/^\s*(\{\s*["}]|\[\s*[{\]])/.test(text)) return "pasted.jsonld"
  if (/^\s*(SELECT|CONSTRUCT|ASK|DESCRIBE|INSERT|DELETE|WITH|LOAD|CLEAR|DROP|CREATE|ADD|MOVE|COPY)\b/i.test(body)) return "pasted.rq"
  if (/(^|\n)\s*(GRAPH\s+)?(<[^>]*>|[\w-]*:[\w.-]*|_:[\w.-]+)?\s*\{/i.test(body) && !/^\s*@?prefix\b/i.test(body)) return "pasted.trig"
  return "pasted.ttl"
}

// ---- highlighting -----------------------------------------------------------------

// Turtle, TriG, N-Triples, N-Quads and SPARQL tokens, enough to colour them.
const TOKEN =
  /(#[^\n]*)|("""[\s\S]*?"""|'''[\s\S]*?'''|"(?:[^"\\\n]|\\.)*"|'(?:[^'\\\n]|\\.)*')|(<[^<>"{}|^`\\\s]*>)|(@[a-zA-Z]+(?:-[a-zA-Z0-9]+)*)|([?$][A-Za-z_0-9·À-￿]+)|([+-]?(?:\d+\.\d*|\.\d+|\d+)(?:[eE][+-]?\d+)?)|((?:[A-Za-zÀ-￿][\w.·À-￿-]*)?:(?:[\wÀ-￿:%-](?:[\w.·À-￿:%-]*[\wÀ-￿:%-])?)?)|([A-Za-z_]+)/g
const KEYWORDS = new Set(
  "a true false PREFIX BASE SELECT DISTINCT REDUCED CONSTRUCT DESCRIBE ASK FROM NAMED WHERE GRAPH OPTIONAL UNION MINUS FILTER BIND VALUES SERVICE SILENT ORDER BY ASC DESC GROUP HAVING LIMIT OFFSET AS INSERT DELETE DATA WITH USING DEFAULT ALL LOAD CLEAR DROP CREATE ADD MOVE COPY INTO TO UNDEF NOT IN EXISTS".split(" ")
)
const CLASSES = ["", "t-com", "t-str", "t-iri", "t-lang", "t-var", "t-num", "t-pn", "t-kw"]
const MAX_COLOURED = 300_000

// The HTML of lines `from` up to `to` of `text` (`starts`: its line starts),
// with `marks` ({ start, end, sev } offsets into `text`) and line `current`.
// Only these lines are coloured; empty gaps above and below keep the height
// of the lines left out, so the scroll bar and the scroll position stay true.
function highlight(text, starts, marks, current, from, to) {
  const base = starts[from] ?? text.length
  const stop = to < starts.length ? starts[to] : text.length
  const part = text.slice(base, stop)
  const tok = new Uint8Array(part.length)
  if (part.length <= MAX_COLOURED) {
    for (const m of part.matchAll(TOKEN)) {
      let k = m.slice(1).findIndex((g) => g !== undefined) + 1
      if (k === 4 && /^@(prefix|base)$/i.test(m[0])) k = 8
      if (k === 8 && !KEYWORDS.has(m[0]) && !KEYWORDS.has(m[0].toUpperCase())) k = 0
      tok.fill(k, m.index, m.index + m[0].length)
    }
  }
  const sev = new Uint8Array(part.length)
  for (const m of marks) {
    const a = Math.max(0, m.start - base)
    sev.fill(m.sev, a, Math.max(a, m.end - base, m.start - base + 1))
  }
  let html = `<div class="gap"></div>`
  for (let i = from; i < to; i++) {
    const s = starts[i] - base
    const e = (i + 1 < starts.length ? starts[i + 1] - 1 : text.length) - base
    let line = ""
    for (let j = s; j < e; ) {
      let k = j + 1
      while (k < e && tok[k] === tok[j] && sev[k] === sev[j]) k++
      const cls = [CLASSES[tok[j]], sev[j] ? `mk s${sev[j]}` : ""].filter(Boolean).join(" ")
      const piece = esc(part.slice(j, k))
      line += cls ? `<span class="${cls}">${piece}</span>` : piece
      j = k
    }
    html += `<div class="line${current === i ? " current" : ""}" data-n="${i + 1}">${line || " "}</div>`
  }
  return html + `<div class="gap"></div>`
}

// Line diff: the common head and tail kept, the middle compared line by line
// when small enough, else shown as replaced.
function lineDiff(a, b) {
  const A = a.split("\n"), B = b.split("\n")
  let h = 0
  while (h < A.length && h < B.length && A[h] === B[h]) h++
  let t = 0
  while (t < A.length - h && t < B.length - h && A[A.length - 1 - t] === B[B.length - 1 - t]) t++
  const a2 = A.slice(h, A.length - t), b2 = B.slice(h, B.length - t)
  const out = A.slice(0, h).map((x, i) => ({ k: " ", x, n: i + 1 }))
  if (a2.length * b2.length <= 4_000_000) {
    const n = a2.length, m = b2.length
    const L = Array.from({ length: n + 1 }, () => new Uint32Array(m + 1))
    for (let i = n - 1; i >= 0; i--) for (let j = m - 1; j >= 0; j--) L[i][j] = a2[i] === b2[j] ? L[i + 1][j + 1] + 1 : Math.max(L[i + 1][j], L[i][j + 1])
    let i = 0, j = 0
    while (i < n || j < m) {
      if (i < n && j < m && a2[i] === b2[j]) out.push({ k: " ", x: b2[j++], n: h + j }), i++
      else if (j < m && (i === n || L[i][j + 1] > L[i + 1][j])) out.push({ k: "+", x: b2[j++], n: h + j })
      else out.push({ k: "-", x: a2[i++], n: null })
    }
  } else {
    for (const x of a2) out.push({ k: "-", x, n: null })
    b2.forEach((x, j) => out.push({ k: "+", x, n: h + j + 1 }))
  }
  const base = h + b2.length
  A.slice(A.length - t).forEach((x, i) => out.push({ k: " ", x, n: base + i + 1 }))
  return out
}
function diffHtml(a, b, context = 3) {
  const d = lineDiff(a, b)
  const keep = d.map((x) => x.k !== " ")
  const show = d.map((_, i) => keep.slice(Math.max(0, i - context), i + context + 1).some(Boolean))
  let html = ""
  let gap = false
  d.forEach((x, i) => {
    if (!show[i]) {
      if (!gap) html += `<div class="gap"><span class="no"></span><span class="tx">⋯</span></div>`
      gap = true
      return
    }
    gap = false
    const cls = x.k === "+" ? "add" : x.k === "-" ? "del" : ""
    html += `<div class="${cls}"><span class="no">${x.n ?? ""}</span><span class="tx">${esc(x.k === " " ? " " : x.k)} ${esc(x.x)}</span></div>`
  })
  const added = d.filter((x) => x.k === "+").length, removed = d.filter((x) => x.k === "-").length
  return { html: `<div class="diff">${html}</div>`, added, removed }
}

// ---- rendering ---------------------------------------------------------------------

const rdfFiles = () => (S.result?.files ?? []).filter((f) => f.kind !== "sparql")
const sparqlFiles = () => (S.result?.files ?? []).filter((f) => f.kind === "sparql")
const shaclOf = (f) => f.diagnostics.filter((d) => d.code === "shacl-violation")
const problemsOf = (f) => f.diagnostics.filter((d) => d.code !== "shacl-violation")
const fixable = (files) => files.reduce((n, f) => n + problemsOf(f).filter((d) => d.fixes.some((x) => x.preferred)).length, 0)

function counts() {
  const files = S.result?.files ?? []
  return {
    format: files.filter((f) => f.format?.status === "changed").length,
    validate: rdfFiles().reduce((n, f) => n + problemsOf(f).length, 0),
    shacl: files.reduce((n, f) => n + shaclOf(f).length, 0),
    sparql: sparqlFiles().reduce((n, f) => n + f.diagnostics.length, 0),
  }
}

function render() {
  const t0 = performance.now()
  renderTabs()
  renderInput()
  renderTool()
  $("timing").textContent = S.ms == null ? "" : `analysed in ${Math.max(1, Math.round(S.ms))} ms`
  // How long the page took to draw the latest result (the engine's time is in the footer).
  document.body.dataset.renderMs = String(Math.round(performance.now() - t0))
}

function renderTabs() {
  const c = counts()
  const tools = TOOLS.filter((t) => t.id !== "shacl" || S.result?.hasShapes)
  $("note").hidden = Boolean(S.result?.hasShapes) || !S.result
  $("tabs").innerHTML = tools
    .map((t) => {
      const n = c[t.id]
      const cls = t.id === "format" ? "" : n ? "bad" : "ok"
      const badge = t.id !== "format" && !n ? "✓" : n
      return `<button class="tab" role="tab" id="tab-${t.id}" aria-selected="${S.tool === t.id}" aria-controls="tool" tabindex="${S.tool === t.id ? 0 : -1}" data-tool="${t.id}"><span class="g" aria-hidden="true">${t.glyph}</span><span>${t.name}</span><span class="count ${cls}">${badge}</span></button>`
    })
    .join("")
}

function renderInput() {
  const samples = S.files.filter((f) => f.origin === "sample").length
  const n = S.files.length
  $("input-stat").textContent = !n
    ? "no files"
    : `${untouchedSample() ? plural(n, "sample file") : plural(n, "file")}${samples && samples < n ? ` (${samples} from the sample)` : ""}, shared by every tool`
  $("files").innerHTML = S.files
    .map((f) => {
      const r = fresh(f.name) ? resultOf(f.name) : null
      const n = r ? r.diagnostics.length : null
      const badge = n == null ? "" : `<span class="n${n ? "" : " ok"}" title="${n} problem${n === 1 ? "" : "s"}">${n || "✓"}</span>`
      const sample = f.origin === "sample"
      return `<span class="fchip${f.name === S.current ? " on" : ""}${sample ? " sample" : ""}"${sample ? ` title="From the sample"` : ""}><button class="nm" data-file="${esc(f.name)}">${esc(f.name)}</button>${badge}<button class="x" data-remove="${esc(f.name)}" aria-label="Remove ${esc(f.name)}">×</button></span>`
    })
    .join("")
  $("remove-samples").hidden = !samples
  $("remove-all").hidden = !n
  $("empty-input").hidden = n > 0
  $("editor-wrap").hidden = !n
  renderSettings()
  renderEditor()
}
// An example's settings go with the last of its files as it came.
function dropSettings() {
  if (!S.files.some((f) => f.origin === "sample")) S.settings = null
}
// Says so when the engine does not analyse with the defaults.
function renderSettings() {
  let el = $("settings-note")
  if (!S.settings && !el) return
  if (!el) {
    el = Object.assign(document.createElement("p"), { id: "settings-note", className: "note" })
    $("note").after(el)
  }
  el.hidden = !S.settings
  el.textContent = S.settings ? `Analysed with the example's ${SETTINGS_FILE}: ${JSON.stringify(S.settings)}` : ""
}

// The lines drawn in the input: those in view and OVERSCAN more each side.
let drawn = null // { name, from, to }
function viewLines(count) {
  const ed = $("editor")
  const top = Math.floor(ed.scrollTop / LINE_H)
  const rows = Math.ceil((ed.clientHeight || 600) / LINE_H) + 1
  return { top, rows, from: Math.max(0, top - OVERSCAN), to: Math.min(count, top + rows + OVERSCAN) }
}

function renderEditor() {
  const f = fileOf(S.current)
  const hl = $("hl")
  if (!f) {
    hl.innerHTML = ""
    drawn = null
    return
  }
  const starts = startsOf(f)
  const { from, to } = viewLines(starts.length)
  const marks = []
  if (fresh(f.name)) {
    // The marks on the lines drawn only.
    for (const d of resultOf(f.name).diagnostics) {
      if (d.range.end.line < from || d.range.start.line >= to) continue
      marks.push({ start: offsetOf(starts, f.text, d.range.start), end: offsetOf(starts, f.text, d.range.end), sev: d.severity ?? 1 })
    }
    marks.sort((a, b) => b.sev - a.sev)
  }
  const line = S.currentLine?.name === f.name ? S.currentLine.line : null
  hl.innerHTML = highlight(f.text, starts, marks, line, from, to)
  hl.firstChild.style.height = `${from * LINE_H}px`
  hl.lastChild.style.height = `${(starts.length - to) * LINE_H}px`
  drawn = { name: f.name, from, to, count: starts.length }
  syncScroll()
}
// Scrolling far enough that the lines in view near the edge of what is drawn
// draws the next lines.
let scrollFrame = null
function onScroll() {
  syncScroll()
  if (scrollFrame || !drawn) return
  scrollFrame = requestAnimationFrame(() => {
    scrollFrame = null
    if (!drawn) return
    const { top, rows } = viewLines(drawn.count)
    const edge = OVERSCAN / 2
    if ((drawn.from > 0 && top < drawn.from + edge) || (drawn.to < drawn.count && top + rows > drawn.to - edge)) renderEditor()
  })
}
function syncScroll() {
  $("hl").scrollTop = $("editor").scrollTop
  $("hl").scrollLeft = $("editor").scrollLeft
}

// A problem, with where it is, its source line and its fixes.
function problemHtml(name, d, di, { message = true } = {}) {
  const f = fileOf(name)
  const lineText = f ? lineAt(f.text, startsOf(f), d.range.start.line) : ""
  const fixes = d.fixes
    .map((x, fi) => `<button class="ibtn sm${x.preferred ? " pri" : ""}" data-fix="${esc(name)}" data-d="${di}" data-f="${fi}">${esc(x.title)}</button>`)
    .join("")
  return `<div class="problem s${d.severity ?? 1}"><div class="meta"><button class="loc" data-loc="${esc(name)}" data-line="${d.range.start.line}" data-ch="${d.range.start.character}" data-eline="${d.range.end.line}" data-ech="${d.range.end.character}">${esc(name)}:${d.range.start.line + 1}</button><span>${SEVERITY[d.severity] ?? ""}</span><span class="code">${esc(d.code ?? "")}</span></div>${message ? `<p class="msg">${esc(d.message)}</p>` : ""}${lineText.trim() ? `<pre class="src">${esc(lineText.trim())}</pre>` : ""}${fixes ? `<div class="fixes">${fixes}</div>` : ""}</div>`
}
// The button that lists more of a tool's problems.
const moreButton = (tool, hidden) => (hidden ? `<p class="more"><button class="ibtn" data-more="${tool}">Show ${Math.min(PAGE, hidden)} more</button><span class="stat">${hidden} not shown</span></p>` : "")
// The problems of `files` (results), each list under its file name, at most
// `limit` of them; `hidden` is how many matching problems were left out.
function problemList(files, filter, limit) {
  let html = ""
  let shown = 0
  let hidden = 0
  for (const f of files) {
    let head = false
    f.diagnostics.forEach((d, i) => {
      if (!filter(d)) return
      if (shown >= limit) return void hidden++
      if (!head) (html += `<h3 class="group mono">${esc(f.name)}</h3>`), (head = true)
      html += problemHtml(f.name, d, i)
      shown++
    })
  }
  return { html, hidden }
}

function formatHtml(name, { applyLabel = "Apply formatting" } = {}) {
  const r = resultOf(name)
  const f = fileOf(name)
  if (!r || !f || !r.format) return `<p class="empty">No formatting for this file.</p>`
  const guarantee = r.format.guarantee[0].toUpperCase() + r.format.guarantee.slice(1)
  if (r.format.status === "refused") return `<p class="refused">Not formatted: ${esc(r.format.reason)}</p>`
  if (r.format.status === "unchanged") return `<div class="thd"><b>Already formatted</b><span class="guar">${esc(guarantee)}</span></div>`
  const d = diffHtml(f.text, r.format.text)
  return `<div class="thd"><span class="guar">${esc(guarantee)}</span><span class="stat">+${d.added} −${d.removed} lines</span><span class="sp"></span><button class="ibtn pri" data-format="${esc(name)}">${applyLabel}</button><button class="ibtn" data-copy="${esc(name)}">Copy</button></div>${d.html}`
}

function renderTool() {
  const t = TOOLS.find((x) => x.id === S.tool)
  $("tool-title").textContent = `${t.glyph} ${t.name}`
  $("tool-job").textContent = t.job
  const body = $("tool")
  const keep = body.dataset.tool === S.tool ? body.scrollTop : 0
  body.dataset.tool = S.tool
  body.setAttribute("aria-labelledby", `tab-${S.tool}`)
  body.setAttribute("role", "tabpanel")
  const list = $("tool-list")
  S.queryShown = S.tool === "sparql" ? selectedQuery() : null
  renderRun()
  if (!S.files.length) {
    $("tool-stat").textContent = ""
    list.innerHTML = `<p class="empty">The input is empty. Add files to it, or load the sample.</p>`
    return
  }
  if (!S.result) {
    list.innerHTML = `<p class="empty">Analysing…</p>`
    return
  }
  let stat = ""
  let html = ""
  if (S.tool === "format") {
    const name = S.current
    stat = name ?? ""
    const changed = S.result.files.filter((f) => f.format?.status === "changed")
    const all = changed.length > 1 ? `<div class="thd"><span class="stat">${changed.length} files would change</span><span class="sp"></span><button class="ibtn" data-format-all>Apply to all ${changed.length} files</button></div>` : ""
    html = name ? all + formatHtml(name) : `<p class="empty">No input.</p>`
  } else if (S.tool === "validate") {
    const files = rdfFiles()
    const n = files.reduce((k, f) => k + problemsOf(f).length, 0)
    const fixes = fixable(files)
    stat = "all RDF files"
    const list = problemList(files, (d) => d.code !== "shacl-violation", S.shown.validate)
    html =
      `<div class="thd"><b>${n} problem${n === 1 ? "" : "s"}</b><span class="stat">in ${files.filter((f) => problemsOf(f).length).length} of ${files.length} files</span><span class="sp"></span>${fixes ? `<button class="ibtn pri" data-fix-all="rdf">Apply all ${fixes} fixes</button>` : ""}</div>` +
      (list.html || `<p class="empty">No problems.</p>`) +
      moreButton("validate", list.hidden)
  } else if (S.tool === "shacl") {
    stat = "data × shapes"
    const groups = new Map() // message -> [[file name, diagnostic, its index]]
    for (const f of S.result.files) {
      f.diagnostics.forEach((d, i) => {
        if (d.code !== "shacl-violation") return
        if (!groups.has(d.message)) groups.set(d.message, [])
        groups.get(d.message).push([f.name, d, i])
      })
    }
    const n = [...groups.values()].reduce((k, g) => k + g.length, 0)
    html = `<div class="thd"><b>${n} violation${n === 1 ? "" : "s"}</b><span class="stat">of ${groups.size} constraint${groups.size === 1 ? "" : "s"}</span></div>`
    let room = S.shown.shacl
    for (const [message, items] of groups) {
      if (room <= 0) break
      html += `<h3 class="group">${esc(message)}</h3>` + items.slice(0, room).map(([name, d, i]) => problemHtml(name, d, i, { message: false })).join("")
      room -= items.length
    }
    if (!n) html += `<p class="empty">The data conforms to the shapes.</p>`
    html += moreButton("shacl", Math.max(0, n - S.shown.shacl))
  } else {
    const queries = sparqlFiles()
    const q = queries.find((f) => f.name === S.queryShown)
    if (!S.queryShown) {
      html = `<p class="empty">No queries in the input. Paste a query, open a .rq or .ru file, or load the “Queries only” sample.</p>`
    } else if (!q) {
      html = `<p class="empty">Analysing…</p>`
    } else {
      stat = q.name
      const fixes = fixable(queries)
      const list = problemList([q], () => true, S.shown.sparql)
      html =
        (isUpdate(q.name) ? `<p class="run-update">${esc(q.name)} is a SPARQL update: the Toolbox checks and formats updates, but does not run them.</p>` : "") +
        `<div class="thd"><b>${q.diagnostics.length} problem${q.diagnostics.length === 1 ? "" : "s"}</b><span class="stat">in ${esc(q.name)}${queries.length > 1 ? ` (${queries.length} queries in the input)` : ""}</span><span class="sp"></span>${fixes ? `<button class="ibtn" data-fix-all="sparql">Apply all ${fixes} fixes</button>` : ""}</div>` +
        (list.html || `<p class="empty">No problems.</p>`) +
        moreButton("sparql", list.hidden) +
        `<h3 class="group">Formatted</h3>` +
        formatHtml(q.name)
    }
  }
  $("tool-stat").textContent = stat
  list.innerHTML = html
  body.scrollTop = keep
}

// ---- running a query -------------------------------------------------------------------

const isQuery = (name) => /\.(rq|sparql)$/i.test(name ?? "")
const isUpdate = (name) => /\.ru$/i.test(name ?? "")
const runner = createQueryRunner()
// The query the SPARQL tab shows: the file in the editor when it is SPARQL, else the first.
function selectedQuery() {
  const names = S.files.map((f) => f.name).filter(isSparql)
  return names.includes(S.current) ? S.current : (names[0] ?? null)
}
// What makes the run's answer out of date, or "".
function staleness(run) {
  const now = new Map(S.files.map((f) => [f.name, f.text]))
  const edited = run.files.length !== S.files.length || run.files.some((f) => now.get(f.name) !== f.text)
  if (edited) return "The input changed since this ran. Run the query again to update the answer."
  if (run.reasoning !== $("inferred").value) return "The Inferred choice changed since this ran. Run the query again to update the answer."
  return ""
}

// The run bar and the answer, for the query the SPARQL tab shows. The answer
// is drawn again only when it is another one, so a render keeps the focus,
// the open menu and the table's scroll.
let drawnAnswer = null
function renderRun() {
  const name = S.queryShown
  const shown = isQuery(name)
  $("run").hidden = !shown
  if (!shown) return closeMenu()
  const run = S.runs[name] ?? null
  const running = Boolean(run?.running)
  const button = $("run-btn")
  button.innerHTML = running ? `<span aria-hidden="true">■</span> Cancel` : `<span aria-hidden="true">▶</span> Run`
  button.classList.toggle("pri", !running)
  button.title = running ? "Stop the query" : `Run ${name} (${RUN_KEY})`
  const a = run?.answer
  const formats = !running && a && EXPORTS[a.kind]
  for (const id of ["run-copy", "run-download"]) $(id).disabled = !formats || Boolean(run.exporting)
  if (formats) $("run-copy").title = `Copy the answer as ${formats[0].label}`
  if (!formats) closeMenu()
  const view = a ? viewOf(a, run.query) : { status: "", html: `<p class="empty">Run the query to see its answer here (${RUN_KEY} runs it too).</p>` }
  const ms = a?.elapsedMs == null ? "" : ` · ${Math.round(a.elapsedMs).toLocaleString("en")} ms`
  $("run-status").textContent = running ? "Running…" : run?.exporting ? `Preparing ${run.exporting}…` : (run?.flash ?? view.status + ms)
  const note = inferredNote(a?.inferred)
  $("run-note").textContent = note
  $("run-note").hidden = !note || running
  const stale = run && !running && a ? staleness(run) : ""
  $("run-stale").textContent = stale
  $("run-stale").hidden = !stale
  const out = $("run-out")
  out.classList.toggle("stale", Boolean(stale))
  if (running) out.setAttribute("aria-busy", "true")
  else out.removeAttribute("aria-busy")
  const key = a ?? name
  if (drawnAnswer !== key) {
    drawnAnswer = key
    out.innerHTML = view.html
    out.scrollTop = out.scrollLeft = 0
  }
}

// An answer as the run shows it: the line in the run bar and the HTML below,
// made once per answer.
const views = new WeakMap()
function viewOf(a, query) {
  if (!views.has(a)) views.set(a, answerView(a, query))
  return views.get(a)
}
function answerView(a, query) {
  if (a.kind === "select") {
    if (!a.total) return { status: "0 rows", html: `<p class="empty">No rows match.</p>` }
    const status = a.rows.length < a.total ? `first ${a.rows.length.toLocaleString("en")} of ${plural(a.total, "row")} shown` : plural(a.total, "row")
    const head = a.variables.map((v) => `<th scope="col">?${esc(v)}</th>`).join("")
    const rows = a.rows.map((r) => `<tr>${r.map((c) => (c == null ? `<td class="unbound" title="unbound"></td>` : `<td>${esc(c)}</td>`)).join("")}</tr>`).join("")
    return { status, html: `<table class="run-table"><thead><tr>${head}</tr></thead><tbody>${rows}</tbody></table>` }
  }
  if (a.kind === "ask") return { status: "ASK", html: `<p class="run-bool ${a.boolean ? "yes" : "no"}"><b>${a.boolean ? "Yes" : "No"}</b> <span>the pattern ${a.boolean ? "matches" : "does not match"} the input</span></p>` }
  if (a.kind === "construct") {
    if (!a.total) return { status: "0 triples", html: `<p class="empty">No triples.</p>` }
    const status = a.shown < a.total ? `first ${a.shown.toLocaleString("en")} of ${plural(a.total, "triple")} shown` : plural(a.total, "triple")
    return { status, html: `<pre class="run-turtle" aria-label="Constructed graph (Turtle)">${esc(a.turtle)}</pre>` }
  }
  if (a.kind === "stopped") return { status: a.status, html: `<p class="run-stopped">${esc(a.message)}</p>` }
  const at = a.line != null ? { line: a.line - 1, character: Math.max(0, (a.column ?? 1) - 1) } : null
  const where = at ? `<button class="loc" data-loc="${esc(query)}" data-line="${at.line}" data-ch="${at.character}" data-eline="${at.line}" data-ech="${at.character}" title="Show it in the input">${esc(query)}:${a.line}:${a.column}</button> ` : ""
  return { status: "error", html: `<p class="run-error">${where}<span class="msg">${esc(a.message)}</span></p>` }
}

// Run the query the SPARQL tab shows over the input as it is now.
async function runQuery() {
  const name = S.queryShown
  if (!isQuery(name) || S.runs[name]?.running) return
  closeMenu()
  const reasoning = $("inferred").value
  const files = S.files.map(({ name, text }) => ({ name, text }))
  const run = { query: name, files, reasoning, running: true, answer: S.runs[name]?.answer ?? null, exports: {}, exporting: null, flash: null }
  S.runs[name] = run
  renderRun()
  let answer
  try {
    answer = await runner.run({ op: "query", files, query: name, reasoning, timeout: TIME_LIMIT_S })
  } catch (e) {
    // A crash or a run past the limit with inferred triples: likely theirs.
    const hint = reasoning === "off" ? "" : " Inferred triples can take more time or memory than this tab has: try Inferred off."
    if (e instanceof Stopped) answer = { kind: "stopped", status: e.status, message: e.message + (e.status === "stopped" ? hint : "") }
    else answer = { kind: "error", message: e.crashed && hint ? `${e.message}.${hint}` : e.message, line: null, column: null }
  }
  if (S.runs[name] !== run) return
  run.running = false
  run.answer = answer
  renderRun()
  // A syntax error: its line in the input, the caret there too when the input has the focus.
  if (answer.kind === "error" && answer.line != null && fileOf(name)) {
    const at = { line: answer.line - 1, character: Math.max(0, (answer.column ?? 1) - 1) }
    showLocation(name, { start: at, end: at }, { focus: document.activeElement === $("editor") })
  }
}

// The answer of `run` in `fmt` (an EXPORTS entry): the engine runs the query
// again over what the answer is about, so a stale answer exports what it shows.
async function exported(run, fmt) {
  if (run.exports[fmt.format] !== undefined) return run.exports[fmt.format]
  run.exporting = fmt.label
  renderRun()
  try {
    const a = await runner.run({ op: "query", files: run.files, query: run.query, reasoning: run.reasoning, timeout: TIME_LIMIT_S, export: fmt.format })
    if (typeof a.export !== "string") throw new Error(a.message ?? "the engine gave no export")
    return (run.exports[fmt.format] = a.export)
  } finally {
    run.exporting = null
    renderRun()
  }
}
const stemOf = (name) => name.replace(/^.*\//, "").replace(/\.[^.]*$/, "")
async function downloadAnswer(fmt) {
  const run = S.runs[S.queryShown]
  try {
    save(await exported(run, fmt), `${stemOf(run.query)}.${fmt.ext}`, fmt.type)
  } catch (e) {
    if (!(e instanceof Stopped)) notify(`The answer was not exported: ${e.message}`)
  }
}
async function copyAnswer() {
  const run = S.runs[S.queryShown]
  const fmt = EXPORTS[run.answer.kind][0]
  const text = exported(run, fmt)
  try {
    // Given the text to come, the clipboard keeps the click's permission
    // while the engine runs (Safari asks for that).
    if (navigator.clipboard?.write && window.ClipboardItem) await navigator.clipboard.write([new ClipboardItem({ "text/plain": text.then((t) => new Blob([t], { type: "text/plain" })) })])
    else await navigator.clipboard.writeText(await text)
    run.flash = `Copied as ${fmt.label}`
    renderRun()
    setTimeout(() => ((run.flash = null), renderRun()), 2500)
  } catch (e) {
    const why = await text.then(() => e, (x) => x)
    if (!(why instanceof Stopped)) notify(why === e ? "Copying is not allowed here; use Download instead." : `The answer was not copied: ${why.message}`)
  }
}

// The Download menu: a button and its formats, by mouse or keyboard
// (arrows, Home, End; Escape closes it).
function openMenu() {
  const formats = EXPORTS[S.runs[S.queryShown]?.answer?.kind]
  if (!formats) return
  const menu = $("run-formats")
  menu.innerHTML = formats.map((f, i) => `<button role="menuitem" tabindex="-1" data-export="${i}">${f.label} <span class="ext">.${f.ext}</span></button>`).join("")
  menu.hidden = false
  $("run-download").setAttribute("aria-expanded", "true")
  menu.firstChild.focus()
}
function closeMenu(focusButton = false) {
  const menu = $("run-formats")
  if (menu.hidden) return
  menu.hidden = true
  $("run-download").setAttribute("aria-expanded", "false")
  if (focusButton) $("run-download").focus()
}

// ---- actions -------------------------------------------------------------------------

// Show `range` of file `name` in the input, its line marked; with `focus`,
// the caret goes there too (and a phone scrolls to the input).
function showLocation(name, range, { focus = true } = {}) {
  if (S.current !== name) select(name)
  const ed = $("editor")
  const f = fileOf(name)
  const starts = startsOf(f)
  if (focus) {
    ed.focus({ preventScroll: true })
    ed.setSelectionRange(offsetOf(starts, f.text, range.start), offsetOf(starts, f.text, range.end))
  }
  ed.scrollTop = Math.max(0, range.start.line * LINE_H - ed.clientHeight / 3)
  S.currentLine = { name, line: range.start.line }
  renderEditor()
  if (focus && window.matchMedia("(max-width: 760px)").matches) $("editor-wrap").scrollIntoView({ block: "center" })
}

function applyFix(name, di, fi) {
  const fix = resultOf(name)?.diagnostics[di]?.fixes[fi]
  if (!fix) return
  // A fix is about the text it was computed for.
  if (!Object.keys(fix.edits).every(fresh)) return schedule(true)
  const texts = {}
  for (const [file, edits] of Object.entries(fix.edits)) texts[file] = applyEdits(fileOf(file).text, edits)
  setTexts(texts)
}

// Fix the SPARQL or the RDF files, with the others as context: the fixes
// are the ones analysis showed, which knew every file.
async function fixAll(which) {
  const names = new Set((which === "sparql" ? sparqlFiles() : rdfFiles()).map((f) => f.name))
  const files = S.files.map((f) => ({ name: f.name, text: f.text, context: !names.has(f.name) }))
  const sent = Object.fromEntries(files.map((f) => [f.name, f.text]))
  setBusy(true)
  try {
    const { ok } = await ask("fix_all", files, S.settings)
    // A result is about the text sent: a file edited meanwhile is left as it is.
    const texts = {}
    let stale = 0
    for (const f of ok.files) {
      if (f.text === sent[f.name]) continue
      if (fileOf(f.name)?.text === sent[f.name]) texts[f.name] = f.text
      else stale++
    }
    setTexts(texts)
    if (stale) notify(`${stale} file${stale === 1 ? " was" : "s were"} edited while the fixes were computed and ${stale === 1 ? "was" : "were"} left as ${stale === 1 ? "it is" : "they are"}. Apply the fixes again.`)
  } catch (e) {
    notify(`Fixing failed: ${e.message}`)
    schedule(true)
  }
}

function applyFormat(names) {
  const texts = {}
  for (const name of names) {
    const r = resultOf(name)
    if (r?.format?.status === "changed" && fresh(name)) texts[name] = r.format.text
  }
  setTexts(texts)
}

function download() {
  const f = fileOf(S.current)
  if (f) save(f.text, f.name)
}
// Give the user `text` as a file named `name`.
function save(text, name, type = "text/plain") {
  const url = URL.createObjectURL(new Blob([text], { type }))
  const a = Object.assign(document.createElement("a"), { href: url, download: name })
  a.click()
  setTimeout(() => URL.revokeObjectURL(url), 1000)
}

// Files chosen or dropped, each with its path in the folder it came from
// (a bare name for a single file). From a folder only RDF and SPARQL files
// are taken, named by their path below the folder.
async function readFiles(entries, skippedBefore = 0) {
  const fromFolder = (e) => e.path.includes("/")
  const wanted = entries.filter((e) => !fromFolder(e) || KNOWN.test(e.file.name))
  const { take, skipped: refused } = admit(wanted, { have: 0, onlyKnown: false })
  const skipped = skippedBefore + entries.length - wanted.length + refused
  const named = take.map(({ file, path }) => ({ file, name: fromFolder({ path }) ? path.slice(path.indexOf("/") + 1) : file.name }))
  named.sort((a, b) => a.name.localeCompare(b.name))
  const unread = []
  const read = await Promise.all(
    named.map(({ file, name }) =>
      readUtf8(file).then(
        (text) => ({ name, text }),
        (e) => void unread.push(`${name} not read: ${e.message}`)
      )
    )
  )
  addFiles(read.filter(Boolean))
  const notes = []
  if (unread.length) notes.push(unread.length > 3 ? `${unread.slice(0, 3).join(", ")} and ${unread.length - 3} more not read` : unread.join(", "))
  if (skipped) notes.push(`${skipped} file${skipped === 1 ? "" : "s"} skipped: ${limitsNote()}`)
  if (notes.length) notify(`${notes.join(". ")}.`)
}
async function readDropped(items) {
  const { entries, skipped } = await walkDropped(items)
  return readFiles(entries, skipped)
}

// ---- wiring ---------------------------------------------------------------------------

// Open tool `id`; the SPARQL tab puts a query in the editor.
function showTool(id) {
  S.tool = id
  history.replaceState(null, "", `#${S.tool}`)
  renderTabs()
  const query = sparqlFiles()[0]
  if (S.tool === "sparql" && query && !isSparql(S.current)) select(query.name)
  else renderTool()
}

function wire() {
  $("sample").innerHTML = Object.entries(SETS).map(([k, s]) => `<option value="${k}">${esc(s.label)}</option>`).join("")
  $("sample").addEventListener("change", (e) => loadSample(e.target.value))
  $("empty-load").addEventListener("click", () => {
    loadSample($("sample").value)
    $("editor").focus()
  })
  $("remove-samples").addEventListener("click", () => {
    const gone = S.files.filter((f) => f.origin === "sample")
    removeFiles(gone, `Removed ${plural(gone.length, "sample file")}.`)
  })
  $("remove-all").addEventListener("click", () => removeFiles([...S.files], `Removed ${plural(S.files.length, "file")}.`))
  $("toast-undo").addEventListener("click", undo)
  $("toast-close").addEventListener("click", hideToast)
  $("toast").addEventListener("keydown", (e) => e.key === "Escape" && hideToast())

  $("tabs").addEventListener("click", (e) => {
    const b = e.target.closest("[data-tool]")
    if (b) showTool(b.dataset.tool)
  })
  $("tabs").addEventListener("keydown", (e) => {
    if (e.key !== "ArrowLeft" && e.key !== "ArrowRight") return
    const tabs = [...$("tabs").querySelectorAll("[role=tab]")]
    const i = tabs.findIndex((t) => t.dataset.tool === S.tool)
    const next = tabs[(i + (e.key === "ArrowRight" ? 1 : tabs.length - 1)) % tabs.length]
    next.click()
    $("tabs").querySelector(`[data-tool="${next.dataset.tool}"]`).focus()
  })

  $("files").addEventListener("click", (e) => {
    const pick = e.target.closest("[data-file]")
    if (pick) return select(pick.dataset.file)
    const rm = e.target.closest("[data-remove]")
    if (!rm) return
    dropRuns(S.files.filter((f) => f.name === rm.dataset.remove))
    S.files = S.files.filter((f) => f.name !== rm.dataset.remove)
    dropSettings()
    if (S.current === rm.dataset.remove) select(S.files[0]?.name)
    else renderInput()
    schedule(true)
  })

  const ed = $("editor")
  ed.addEventListener("input", () => {
    const f = fileOf(S.current)
    if (!f) return
    f.text = ed.value
    f.origin = "own"
    S.currentLine = null
    renderEditor()
    renderRun()
    schedule()
  })
  ed.addEventListener("scroll", onScroll)

  $("tool").addEventListener("click", (e) => {
    const b = e.target.closest("button")
    if (!b) return
    const d = b.dataset
    if (d.loc !== undefined) {
      showLocation(d.loc, { start: { line: +d.line, character: +d.ch }, end: { line: +d.eline, character: +d.ech } })
    } else if (d.more !== undefined) {
      S.shown[d.more] += PAGE
      renderTool()
    } else if (d.fix !== undefined) applyFix(d.fix, +d.d, +d.f)
    else if (d.fixAll !== undefined) fixAll(d.fixAll)
    else if (d.format !== undefined) applyFormat([d.format])
    else if (d.formatAll !== undefined) applyFormat(S.result.files.map((f) => f.name))
    else if (d.copy !== undefined) navigator.clipboard?.writeText(resultOf(d.copy)?.format?.text ?? "").catch(() => notify("Copying is not allowed here; select the text instead."))
  })

  $("inferred").innerHTML = INFERRED.map(([v, l]) => `<option value="${v}">${esc(l)}</option>`).join("")
  $("inferred").addEventListener("change", renderRun)
  $("run-btn").addEventListener("click", () => (S.runs[S.queryShown]?.running ? runner.cancel() : runQuery()))
  $("run-copy").addEventListener("click", copyAnswer)
  $("run-download").addEventListener("click", () => ($("run-formats").hidden ? openMenu() : closeMenu()))
  $("run-formats").addEventListener("click", (e) => {
    const item = e.target.closest("[data-export]")
    if (!item) return
    closeMenu(true)
    downloadAnswer(EXPORTS[S.runs[S.queryShown].answer.kind][+item.dataset.export])
  })
  $("run-formats").addEventListener("keydown", (e) => {
    const items = [...$("run-formats").children]
    const i = items.indexOf(document.activeElement)
    const to = { ArrowDown: i + 1, ArrowUp: i - 1 + items.length, Home: 0, End: items.length - 1 }[e.key]
    if (to !== undefined) {
      e.preventDefault()
      items[to % items.length].focus()
    } else if (e.key === "Escape") {
      e.preventDefault()
      closeMenu(true)
    } else if (e.key === "Tab") closeMenu()
  })
  document.addEventListener("pointerdown", (e) => !e.target.closest?.(".menu") && closeMenu())
  // Ctrl/Cmd+Enter runs the SPARQL tab's query, or, from another tab, the
  // query in the editor.
  document.addEventListener("keydown", (e) => {
    if (e.key !== "Enter" || !(e.ctrlKey || e.metaKey) || e.altKey || e.shiftKey || e.target.closest?.("#paste-box")) return
    if (S.tool !== "sparql") {
      if (!isQuery(S.current)) return
      showTool("sparql")
    }
    if (!isQuery(S.queryShown)) return
    e.preventDefault()
    runQuery()
  })

  $("paste").addEventListener("click", () => {
    $("paste-box").hidden = !$("paste-box").hidden
    if (!$("paste-box").hidden) $("paste-text").focus()
  })
  $("paste-cancel").addEventListener("click", () => ($("paste-box").hidden = true))
  $("paste-add").addEventListener("click", () => {
    const text = $("paste-text").value
    if (!text.trim()) return
    $("paste-text").value = ""
    $("paste-box").hidden = true
    addFiles([{ name: pastedName(text), text }])
  })
  $("open").addEventListener("click", () => $("picker").click())
  $("open-folder").addEventListener("click", () => $("folder-picker").click())
  for (const id of ["picker", "folder-picker"]) {
    $(id).addEventListener("change", (e) => {
      readFiles(picked(e.target.files))
      e.target.value = ""
    })
  }
  $("download")?.addEventListener("click", download)
  $("undo").addEventListener("click", undo)

  const pane = document.querySelector(".pane.input")
  pane.addEventListener("dragover", (e) => {
    e.preventDefault()
    pane.classList.add("drop")
  })
  pane.addEventListener("dragleave", () => pane.classList.remove("drop"))
  pane.addEventListener("drop", (e) => {
    e.preventDefault()
    pane.classList.remove("drop")
    const items = e.dataTransfer?.items
    if (items?.length && items[0].webkitGetAsEntry) readDropped(items)
    else if (e.dataTransfer?.files?.length) readFiles(picked(e.dataTransfer.files))
  })
}

// The example of the code named by `?code=` (a code page's "Try it"), from
// the engine; the starter sample when the code has none the browser can hold.
async function loadCode(code) {
  let example = null
  try {
    example = exampleInput((await ask("codes")).ok.codes.find((c) => c.code === code)?.example)
  } catch {}
  // The user added files (or removed them again) while the example loaded: theirs stay.
  if (S.files.length || S.undo.length) return notify(`The example of “${code}” was not opened: the input changed while it loaded.`)
  if (!example) {
    loadSample("starter")
    notify(`The Toolbox has no example for the code “${code}”, so it opened the sample.`)
    return
  }
  openInput(example.files, example.settings)
  S.focus = code
}

wire()
startWorker()
ask("version").then(({ ok }) => ($("version").textContent = `turtle-lsp ${ok.version}`), () => {})
// What the page opens on: a code's example (?code=), the example of a tool
// page (its <template data-file> elements, web/site), or the starter sample.
const askedCode = new URLSearchParams(location.search).get("code")
const pageExample = [...document.querySelectorAll("template[data-file]")].map((t) => ({ name: t.dataset.file, text: t.content.textContent }))
if (askedCode) loadCode(askedCode)
else if (pageExample.length) openInput(pageExample)
else loadSample("starter")
