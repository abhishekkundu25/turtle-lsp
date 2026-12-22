// The command line: `turtle-lsp check` and `turtle-lsp format`, run as a user
// runs them, on folders written by each test. Only stdout, stderr, the exit
// code and file contents are asserted.
import { test } from "node:test"
import assert from "node:assert/strict"
import { spawn, spawnSync } from "node:child_process"
import crypto from "node:crypto"
import http from "node:http"
import fs from "node:fs"
import path from "node:path"
import { pathToFileURL } from "node:url"
import { serverPath, tempDir } from "./lsp-client.mjs"

const PREFIXES = `@prefix ex: <http://example.org/> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix rdf: <http://www.w3.org/1999/02/22-rdf-syntax-ns#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
`
const SHAPES = `ex:PersonShape a sh:NodeShape ;
    sh:targetClass ex:Person ;
    sh:property [ sh:path ex:name ; sh:minCount 1 ] .

ex:Person a rdfs:Class .

ex:name a rdf:Property .
`
const CLEAN = `ex:bob a ex:Person ;
    ex:name "Bob" .
`

// A workspace with `files` ({relative path: text}); removed after the test.
function workspace(t, files) {
  const ws = tempDir("turtle-cli-")
  t.after(() => fs.rmSync(ws, { recursive: true, force: true }))
  fs.mkdirSync(path.join(ws, ".cache"))
  for (const [name, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(ws, name)), { recursive: true })
    fs.writeFileSync(path.join(ws, name), text)
  }
  return ws
}

// Runs the binary in `cwd` (default: the workspace) with a private import cache.
function run(ws, args, { cwd = ws, cache = path.join(ws, ".cache"), env = {} } = {}) {
  const r = spawnSync(serverPath, args, {
    cwd,
    encoding: "utf8",
    timeout: 60000,
    env: { ...process.env, TURTLE_LSP_CACHE_DIR: cache, NO_COLOR: "1", ...env },
  })
  return { code: r.status, out: r.stdout, err: r.stderr, lines: r.stdout.split("\n").filter(Boolean) }
}

const read = (ws, name) => fs.readFileSync(path.join(ws, name), "utf8")

// ---- check ----

test("check: a clean folder exits 0 with no output", (t) => {
  const ws = workspace(t, { "prefixes.ttl": PREFIXES, "shapes.ttl": SHAPES, "data/people.ttl": CLEAN, "q.rq": "SELECT * WHERE { ?s ?p ?o }\n" })
  const r = run(ws, ["check"])
  assert.equal(r.code, 0, r.err)
  assert.equal(r.out, "")
  assert.equal(r.err, "")
})

test("check: a syntax error exits 1 at its line and column, summary on stderr", (t) => {
  const ws = workspace(t, { "prefixes.ttl": PREFIXES, "data/broken.ttl": "ex:a ex:b ex:c .\nex:d ex:e ex:f\n" })
  const r = run(ws, ["check"])
  assert.equal(r.code, 1)
  assert.deepEqual(r.lines, ["data/broken.ttl:2:11: error[syntax] Expected '.' to end the statement"])
  assert.equal(r.err.trim(), "1 error, 0 warnings in 1 file")
})

test("check: every syntax error is reported, past the editor's 1,000 (text, --format json and the summary)", (t) => {
  let text = ""
  for (let i = 0; i < 1500; i++) text += `<http://e/s${i}> <http://e/p> <http://e/o${i}> . <http://e/t${i}> <http://e/p> .\n`
  const ws = workspace(t, { "broken.ttl": text })
  const r = run(ws, ["check", "--max-problems", "0"])
  assert.equal(r.code, 1)
  assert.equal(r.lines.length, 1500)
  assert.ok(r.lines.every((l, i) => l.startsWith(`broken.ttl:${i + 1}:`) && l.endsWith("error[syntax] Expected an object, found '.'")), r.lines.slice(0, 3).join("\n"))
  assert.equal(r.err.trim(), "1500 errors, 0 warnings in 1 file")
  const json = JSON.parse(run(ws, ["check", "--format", "json"]).out)
  const problems = json.files[0].diagnostics
  assert.equal(problems.length, 1500)
  assert.ok(problems.every((p) => p.code === "syntax" && !p.message.endsWith("not shown")))
  assert.deepEqual(problems[1499].range.start.line, 1500)
})

test("check: an undeclared prefix suggests its declaration", (t) => {
  const ws = workspace(t, { "a.ttl": "<http://x/a> foaf:name \"A\" .\n" })
  const r = run(ws, ["check"])
  assert.equal(r.code, 1)
  assert.equal(r.lines.length, 1)
  assert.match(r.lines[0], /^a\.ttl:1:14: error\[undeclared-prefix\] .*@prefix foaf: <http:\/\/xmlns\.com\/foaf\/0\.1\/>/)
})

// B1/S9/B1-S9-1: the prefix file is named exactly prefixes.ttl. A volume
// that ignores letter case (macOS, Windows) opens Prefixes.ttl for that
// name; it supplies no prefixes there either, as on Linux.
test("check gives the same result for Prefixes.ttl on every platform", (t) => {
  const ws = workspace(t, { "Prefixes.ttl": "@prefix ex: <http://example.org/> .\n", "a.ttl": "ex:a ex:p ex:b .\n" })
  const r = run(ws, ["check", "--no-shacl"])
  assert.equal(r.code, 1)
  assert.deepEqual(r.lines, [
    "Prefixes.ttl:1:1: hint[unused-prefix] Prefix 'ex:' is never used",
    "a.ttl:1:1: error[undeclared-prefix] Undeclared prefix 'ex:' (add @prefix ex: <http://example.org/>)",
    "a.ttl:1:6: error[undeclared-prefix] Undeclared prefix 'ex:' (add @prefix ex: <http://example.org/>)",
    "a.ttl:1:11: error[undeclared-prefix] Undeclared prefix 'ex:' (add @prefix ex: <http://example.org/>)",
  ])
  // The control: the exact name supplies them.
  const exact = workspace(t, { "prefixes.ttl": "@prefix ex: <http://example.org/> .\n", "a.ttl": "ex:a ex:p ex:b .\n" })
  assert.equal(run(exact, ["check", "--no-shacl"]).out, "")
})

test("check: a SHACL violation is reported at the triple's line", (t) => {
  const ws = workspace(t, { "prefixes.ttl": PREFIXES, "shapes.ttl": SHAPES, "data/people.ttl": `${CLEAN}\nex:alice a ex:Person .\n` })
  const r = run(ws, ["check"])
  assert.equal(r.code, 1)
  assert.equal(r.lines.length, 1, r.out)
  assert.match(r.lines[0], /^data\/people\.ttl:4:1: error\[shacl-violation\] .*ex:alice/)
  // sh:Warning keeps its severity: a warning, so the check passes.
  fs.writeFileSync(path.join(ws, "shapes.ttl"), SHAPES.replace("sh:minCount 1", "sh:minCount 1 ; sh:severity sh:Warning"))
  const w = run(ws, ["check"])
  assert.equal(w.code, 0)
  assert.match(w.lines[0], /^data\/people\.ttl:4:1: warning\[shacl-violation\]/)
})

test("check: a violation on a literal focus node fails the data file", (t) => {
  // A literal has no description, so its result went to the constraint in
  // the shapes file: `check` of the data files showed nothing and passed.
  const ws = workspace(t, {
    "prefixes.ttl": PREFIXES,
    "shapes.ttl": 'ex:CodeShape a sh:NodeShape ;\n    sh:targetObjectsOf ex:code ;\n    sh:pattern "^[a-z]+$" .\n',
    "data.ttl": 'ex:a ex:code "ok" , "BAD1" .\n',
    "d.nt": '<http://example.org/b> <http://example.org/code> "BAD2" .\n',
  })
  const r = run(ws, ["check", "--select", "shacl-violation", "data.ttl", "d.nt"])
  assert.equal(r.code, 1, r.out)
  assert.equal(r.lines.length, 2, r.out)
  assert.match(r.lines.find((l) => l.startsWith("data.ttl")), /^data\.ttl:1:21: error\[shacl-violation\] .*BAD1/)
  assert.match(r.lines.find((l) => l.startsWith("d.nt")), /^d\.nt:1:50: error\[shacl-violation\] .*BAD2/)
})

test("check: a TriG dataset that mentions a violating node does not repeat its violations", (t) => {
  const ex = "@prefix ex: <http://example.org/> .\n"
  const sparql = `ex:PersonShape sh:sparql [ sh:message "no ex:bad" ; sh:select "SELECT $this ?value WHERE { $this <http://example.org/bad> ?value }" ] .\n`
  const ws = workspace(t, {
    "prefixes.ttl": PREFIXES,
    "shapes.ttl": SHAPES + sparql,
    "data/people.ttl": "ex:alice a ex:Person ;\n    ex:bad 1 .\n",
    "unrelated.trig": `${ex}ex:g { ex:bob ex:name "Bob" . }\n`,
    "mentions.trig": `${ex}ex:g { ex:carol ex:knows ex:alice . ex:alice ex:nick "Al" . }\n`,
  })
  const r = run(ws, ["check"])
  const shacl = r.lines.filter((l) => l.includes("shacl-violation")).sort()
  assert.deepEqual(shacl, [
    "data/people.ttl:1:1: error[shacl-violation] ex:name of ex:alice: expected at least 1 value(s)",
    "data/people.ttl:1:1: error[shacl-violation] no ex:bad",
  ], r.out)
  // A violation the dataset adds is reported in it.
  fs.writeFileSync(path.join(ws, "mentions.trig"), `${ex}ex:g { ex:alice ex:bad 2 . }\n`)
  const added = run(ws, ["check"]).lines.filter((l) => l.startsWith("mentions.trig") && l.includes("shacl-violation"))
  assert.deepEqual(added, ["mentions.trig:2:8: error[shacl-violation] no ex:bad"])
})

test("check: one file is checked with the workspace's prefixes and shapes as context", (t) => {
  const ws = workspace(t, {
    ".git/HEAD": "ref: refs/heads/main\n",
    "prefixes.ttl": PREFIXES,
    "shapes/person.ttl": SHAPES,
    "data/people.ttl": `${CLEAN}\nex:alice a ex:Person .\n`,
    "data/other.ttl": "ex:x ex:y foaf:z .\n",
  })
  // From a subfolder: the root is the folder with .git; only the named file is reported.
  const r = run(ws, ["check", "people.ttl"], { cwd: path.join(ws, "data") })
  assert.equal(r.code, 1)
  assert.equal(r.lines.length, 1, r.out)
  assert.match(r.lines[0], /^people\.ttl:4:1: error\[shacl-violation\]/)
  // --root names the root explicitly.
  const s = run(ws, ["check", "--root", ws, "data/people.ttl"], { cwd: ws })
  assert.match(s.lines[0], /^data\/people\.ttl:4:1: error\[shacl-violation\]/)
})

test("check: reasoning findings are reported when reasoning.diagnostics is on", (t) => {
  const cats = `@prefix ex: <http://example.org/> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
ex:Cat a owl:Class ; owl:disjointWith ex:Dog .
ex:Dog a owl:Class .
ex:tom a ex:Cat, ex:Dog .
`
  const ws = workspace(t, {
    ".git/HEAD": "ref: refs/heads/main\n",
    "turtle-lsp.json": JSON.stringify({ reasoning: { rules: "default", diagnostics: true } }),
    "cats.ttl": cats,
  })
  const r = run(ws, ["check"])
  assert.equal(r.code, 1, r.out + r.err)
  assert.equal(r.lines.length, 1, r.out)
  assert.match(r.lines[0], /^cats\.ttl:5:1: error\[turbowl\/cax-dw\] /)
  const selected = run(ws, ["check", "--select", "turbowl/cax-dw"])
  assert.equal(selected.code, 1, selected.err)
  assert.deepEqual(selected.lines, r.lines)
  // A run cut by its size limit says so once, as a warning no severity
  // filter hides, as a skipped SHACL run does.
  fs.writeFileSync(path.join(ws, "turtle-lsp.json"), JSON.stringify({ reasoning: { rules: "default", diagnostics: true, maxTriples: 1 } }))
  const cut = run(ws, ["check", "--min-severity", "error"])
  assert.equal(cut.code, 0, cut.err)
  assert.equal(cut.lines.length, 1, cut.out)
  assert.match(cut.lines[0], /^cats\.ttl:\d+:\d+: warning\[reasoning-skipped\] Reasoning skipped/)
  assert.equal(run(ws, ["check", "--max-warnings", "0"]).code, 1)
  // Reasoning off: nothing from it.
  fs.writeFileSync(path.join(ws, "turtle-lsp.json"), "{}")
  assert.deepEqual(run(ws, ["check"]).lines, [])
})

test("check: a context file's skipped SHACL run respects lint.ignore", (t) => {
  const ws = workspace(t, {
    ".git/HEAD": "ref: refs/heads/main\n",
    "turtle-lsp.json": JSON.stringify({ shacl: { maxTriples: 1 }, lint: { ignore: ["shacl-skipped"] } }),
    "shapes.ttl": "<http://example.org/S> a <http://www.w3.org/ns/shacl#NodeShape> .\n",
    "data.ttl": "<http://example.org/x> a <http://example.org/C> .\n",
  })
  const all = run(ws, ["check", "--format", "json", "--max-warnings", "0", "."])
  assert.equal(all.code, 0, all.out)
  const one = run(ws, ["check", "--format", "json", "--max-warnings", "0", "data.ttl"])
  assert.doesNotMatch(one.out, /shacl-skipped/)
  assert.equal(one.code, 0, one.out)
})

test("check: a folder check skips hidden folders, as the editor's indexing does; a file named in one is checked", (t) => {
  const ws = workspace(t, {
    "prefixes.ttl": PREFIXES,
    "shapes.ttl": SHAPES,
    "data/people.ttl": CLEAN,
    ".data/store.ttl": "ex:alice a ex:Person .\n",
  })
  const r = run(ws, ["check"])
  assert.equal(r.code, 0, r.out)
  const named = run(ws, ["check", ".data/store.ttl"])
  assert.equal(named.code, 1)
  assert.equal(named.lines.length, 1, named.out)
  assert.match(named.lines[0], /^\.data\/store\.ttl:1:1: error\[shacl-violation\] .*ex:alice/)
  assert.deepEqual(run(ws, ["check", ".data"]).lines, named.lines)
})

test("check: --max-warnings and --exit-zero", (t) => {
  const ws = workspace(t, { "prefixes.ttl": PREFIXES, "a.ttl": "<http://x/a> rdfs:labl \"a\" .\n" })
  const plain = run(ws, ["check"])
  assert.equal(plain.code, 0, "warnings alone pass")
  assert.match(plain.lines[0], /^a\.ttl:1:14: warning\[unknown-term\] .*Did you mean 'label'/)
  assert.equal(run(ws, ["check", "--max-warnings", "1"]).code, 0)
  assert.equal(run(ws, ["check", "--max-warnings=0"]).code, 1)
  fs.writeFileSync(path.join(ws, "b.ttl"), "ex:a ex:b\n")
  assert.equal(run(ws, ["check"]).code, 1)
  const z = run(ws, ["check", "--exit-zero"])
  assert.equal(z.code, 0)
  assert.equal(z.lines.length, 2)
})

test("check: a bad flag or a missing path exits 2 with a message on stderr", (t) => {
  const ws = workspace(t, { "a.ttl": CLEAN })
  for (const args of [["check", "--bogus"], ["check", "--format", "xml"], ["check", "--max-warnings", "x"], ["check", "missing.ttl"], ["format", "--fix"]]) {
    const r = run(ws, args)
    assert.equal(r.code, 2, args.join(" "))
    assert.equal(r.out, "")
    assert.match(r.err, /^turtle-lsp: /)
  }
  const h = run(ws, ["check", "--help"])
  assert.equal(h.code, 0)
  assert.match(h.out, /--max-warnings N/)
  // --unsafe-fixes names each kind of fix it adds: renames, label trims
  // (label-whitespace) and JSON-LD prefixes (jsonld-undefined-prefix).
  const unsafe = h.out.match(/ --unsafe-fixes [\s\S]*?\n  --/)[0].replace(/\s+/g, " ")
  for (const kind of ["renames", "label", "@context"]) assert.match(unsafe, new RegExp(kind), unsafe)
})

test("check: --fix applies the safe fixes, --unsafe-fixes the renames too", (t) => {
  const text = "<http://x/a> rdfs:labl \"a\" .\n"
  const ws = workspace(t, { "a.ttl": text })
  const r = run(ws, ["check", "--fix"])
  const fixed = read(ws, "a.ttl")
  assert.match(fixed, /^@prefix rdfs: <http:\/\/www\.w3\.org\/2000\/01\/rdf-schema#> \.\n/)
  assert.match(fixed, /rdfs:labl "a"/)
  assert.equal(r.code, 0, "the rename is left as a warning")
  assert.equal(r.lines.length, 1)
  assert.match(r.lines[0], /warning\[unknown-term\]/)
  assert.match(r.err, /Applied 1 fix in 1 file/)
  assert.doesNotMatch(r.err, /left/, "the rename needs --unsafe-fixes: this run cannot apply it")
  const u = run(ws, ["check", "--fix", "--unsafe-fixes"])
  assert.equal(u.code, 0)
  assert.equal(u.out, "")
  assert.match(read(ws, "a.ttl"), /rdfs:label "a"/)
  // Context files are never written.
  const ws2 = workspace(t, { "a.ttl": text, "b.ttl": text })
  run(ws2, ["check", "--fix", "a.ttl"])
  assert.equal(read(ws2, "b.ttl"), text)
  assert.notEqual(read(ws2, "a.ttl"), text)
})

test("check --fix --unsafe-fixes: a JSON-LD label is trimmed at its @value in one run; an @index with the same text stays", (t) => {
  const doc = (label) => `{"http://www.w3.org/2000/01/rdf-schema#label":{"@index":" X ","@value":"${label}"}}\n`
  const ws = workspace(t, { "a.jsonld": doc(" X ") })
  const r = run(ws, ["check", "--fix", "--unsafe-fixes"])
  assert.equal(read(ws, "a.jsonld"), doc("X"))
  assert.match(r.err, /Applied 1 fix in 1 file/)
  const again = run(ws, ["check", "--fix", "--unsafe-fixes"])
  assert.equal(read(ws, "a.jsonld"), doc("X"))
  assert.doesNotMatch(again.err, /Applied/)
})

// Its URI was written with the brackets as they are, which is not a URI:
// the file was checked, and no fix was offered for it.
test("check --fix: a file whose name a URI must escape is fixed too", (t) => {
  const ws = workspace(t, { "notes [draft]^2.ttl": "<http://example.org/a> rdfs:label \"a\" .\n" })
  const r = run(ws, ["check", "--fix"])
  assert.match(r.err, /Applied 1 fix in 1 file/)
  assert.equal(r.code, 0, r.out)
  assert.match(read(ws, "notes [draft]^2.ttl"), /^@prefix rdfs: /)
})

// Each declaration goes to the top of the file: a round took one of them,
// and the run stopped after 20 rounds without a word (S10-2).
test("check --fix: more than 20 fixes at one place are applied in one run", (t) => {
  const names = ["acl", "as", "bibo", "cc", "cnt", "csvw", "dash", "dcat", "dcterms", "doap", "dqv", "earl", "foaf", "gr", "hydra",
    "ldp", "oa", "org", "owl", "prov", "qb", "rdfs", "schema", "sh", "sioc", "skos", "sosa", "time", "vann", "void"]
  const text = names.map((p) => `<http://example.org/s> <http://example.org/p> ${p}:x .\n`).join("")
  const ws = workspace(t, { "a.ttl": text })
  const r = run(ws, ["check", "--fix", "--select", "undeclared-prefix"])
  assert.equal(r.code, 0, r.out)
  assert.match(r.err, /Applied 30 fixes in 1 file/)
  assert.doesNotMatch(r.err, /left/)
  const fixed = read(ws, "a.ttl")
  assert.deepEqual(fixed.split("\n").slice(0, 30).map((l) => l.split(" ")[1]), names.map((p) => `${p}:`))
  assert.ok(fixed.startsWith("@prefix acl: <http://www.w3.org/ns/auth/acl#> .\n@prefix as: <https://www.w3.org/ns/activitystreams#> .\n"))
  assert.ok(fixed.endsWith(`@prefix void: <http://rdfs.org/ns/void#> .\n${text}`))
  const again = run(ws, ["check", "--fix", "--select", "undeclared-prefix"])
  assert.doesNotMatch(again.err, /Applied/)
  assert.equal(read(ws, "a.ttl"), fixed)
})

// A JSON-LD context takes one new member per round, so the 20 rounds leave
// 5 of 25 undefined prefixes: the run says so, and the next one adds them.
test("check --fix: a run stopped by the round cap says how many fixable problems are left", (t) => {
  const names = ["acl", "as", "bibo", "cc", "cnt", "csvw", "dash", "dcat", "dcterms", "doap", "dqv", "earl", "foaf", "gr", "hydra",
    "ldp", "oa", "org", "owl", "qb", "rdfs", "schema", "sh", "sioc", "skos"]
  const doc = `{"@context": {"ex": "http://example.org/"}${names.map((p) => `, "${p}:x": 1`).join("")}}\n`
  const ws = workspace(t, { "a.jsonld": doc })
  const members = () => Object.keys(JSON.parse(read(ws, "a.jsonld"))["@context"]).length
  const r = run(ws, ["check", "--fix", "--unsafe-fixes", "--select", "jsonld-undefined-prefix"])
  assert.equal(r.code, 0, "warnings alone pass, as before")
  assert.match(r.err, /Applied 20 fixes in 1 file\n5 fixable problems left; run check --fix again\n/)
  assert.equal(members(), 21)
  assert.equal(r.lines.filter((l) => l.includes("warning[jsonld-undefined-prefix]")).length, 5)
  const again = run(ws, ["check", "--fix", "--unsafe-fixes", "--select", "jsonld-undefined-prefix"])
  assert.match(again.err, /Applied 5 fixes in 1 file/)
  assert.doesNotMatch(again.err, /left/)
  assert.equal(members(), 26)
  assert.equal(again.out, "")
})

// Offline, a remote context does not load: the prefix may be defined
// there. Each run wrote `"rdfs"` into the context 20 times (S10b-1).
// `--unsafe-fixes` keeps the test valid whether the JSON-LD prefix fix is
// safe or not.
test("check --fix: a JSON-LD file whose remote context is not loaded is left as it is", (t) => {
  const doc = `{"@context":"http://127.0.0.1:9/ctx.jsonld","rdfs:label":"x"}\n`
  const ws = workspace(t, { "a.jsonld": doc })
  for (let i = 0; i < 2; i++) {
    const r = run(ws, ["check", "--fix", "--unsafe-fixes"])
    assert.doesNotMatch(r.err, /Applied/)
    assert.match(r.out, /loading remote context failed/)
    assert.doesNotMatch(r.out, /jsonld-undefined-prefix/)
    assert.equal(read(ws, "a.jsonld"), doc)
  }
  // A context that loads still gets the prefix it lacks.
  const loaded = workspace(t, {
    "ctx.jsonld": `{"@context": {"ex": "http://example.org/"}}\n`,
    "a.jsonld": `{"@context": "ctx.jsonld", "rdfs:label": "x"}\n`,
  })
  const r = run(loaded, ["check", "--fix", "--unsafe-fixes"])
  assert.match(r.err, /Applied 1 fix in 1 file/)
  assert.equal(read(loaded, "a.jsonld"), `{"@context": ["ctx.jsonld", { "rdfs": "http://www.w3.org/2000/01/rdf-schema#" }], "rdfs:label": "x"}\n`)
})

test("check: columns count code points", (t) => {
  // "é" is 2 UTF-8 bytes and 1 UTF-16 unit; "😀" 4 bytes and 2 units.
  const ws = workspace(t, { "prefixes.ttl": PREFIXES, "a.ttl": "<http://x/é😀> rdfs:labl \"a\" .\n" })
  const r = run(ws, ["check"])
  assert.match(r.lines[0], /^a\.ttl:1:15: warning\[unknown-term\]/)
})

test("check: --select, --ignore and --no-shacl", (t) => {
  const ws = workspace(t, {
    "prefixes.ttl": PREFIXES,
    "shapes.ttl": SHAPES,
    "data.ttl": "ex:alice a ex:Person ; rdfs:labl \"A\" ; foaf:knows ex:alice .\n",
  })
  const codes = (r) => r.lines.map((l) => l.match(/\[([^\]]+)\]/)[1]).sort()
  assert.deepEqual(codes(run(ws, ["check"])), ["shacl-violation", "undeclared-prefix", "unknown-term"])
  assert.deepEqual(codes(run(ws, ["check", "--select", "unknown-term,shacl-violation"])), ["shacl-violation", "unknown-term"])
  const ignored = run(ws, ["check", "--ignore", "undeclared-prefix", "--ignore=shacl-violation"])
  assert.deepEqual(codes(ignored), ["unknown-term"])
  assert.equal(ignored.code, 0, "ignored errors do not fail the check")
  assert.deepEqual(codes(run(ws, ["check", "--no-shacl"])), ["undeclared-prefix", "unknown-term"])
})

// The fixes of a code the run leaves out of its report are not applied
// either (S10b-2).
test("check --fix: --ignore, --select and --min-severity limit the fixes", (t) => {
  const text = "@prefix keep: <http://keep/> .\n<http://example.org/s> rdfs:label \"a\" .\n"
  const declared = `@prefix keep: <http://keep/> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n<http://example.org/s> rdfs:label "a" .\n`
  for (const flags of [["--ignore", "unused-prefix"], ["--select", "undeclared-prefix"], ["--min-severity", "warning"]]) {
    const ws = workspace(t, { "a.ttl": text })
    const r = run(ws, ["check", "--fix", ...flags])
    assert.match(r.err, /Applied 1 fix in 1 file/, flags.join(" "))
    assert.equal(read(ws, "a.ttl"), declared, flags.join(" "))
  }
  const term = "@prefix foaf: <http://xmlns.com/foaf/0.1/> .\n<http://example.org/a> foaf:nam \"x\" .\n"
  const ws = workspace(t, { "a.ttl": term })
  const r = run(ws, ["check", "--fix", "--unsafe-fixes", "--ignore", "unknown-term"])
  assert.doesNotMatch(r.err, /Applied/)
  assert.equal(read(ws, "a.ttl"), term)
})

// Decision D3(b): a new prefix in a JSON-LD context changes what a compact
// IRI of a valid document means, so its fix is unsafe (S10b-8).
test("check --fix: a JSON-LD prefix is added only with --unsafe-fixes", (t) => {
  const doc = `{"@context": {"ex": "http://example.org/"}, "@id": "ex:a", "rdfs:label": "x"}\n`
  const ws = workspace(t, { "a.jsonld": doc })
  const safe = run(ws, ["check", "--fix"])
  assert.doesNotMatch(safe.err, /Applied/)
  assert.match(safe.out, /warning\[jsonld-undefined-prefix\]/)
  assert.equal(read(ws, "a.jsonld"), doc)
  const all = run(ws, ["check", "--fix", "--unsafe-fixes"])
  assert.match(all.err, /Applied 1 fix in 1 file/)
  assert.equal(read(ws, "a.jsonld"), `{"@context": {"rdfs": "http://www.w3.org/2000/01/rdf-schema#", "ex": "http://example.org/"}, "@id": "ex:a", "rdfs:label": "x"}\n`)
})

// The findings of `code` in `name` as (message, the text under the range),
// in report order: `--format json` columns count code points.
function findings(ws, name, code) {
  const chars = Array.from(read(ws, name))
  const starts = [0]
  chars.forEach((c, i) => c === "\n" && starts.push(i + 1))
  const at = (p) => starts[p.line - 1] + p.column - 1
  const report = JSON.parse(run(ws, ["check", "--select", code, "--format", "json"]).out)
  return report.files
    .filter((f) => f.path === name)
    .flatMap((f) => f.diagnostics)
    .map((d) => [d.message, chars.slice(at(d.range.start), at(d.range.end)).join("")])
}

// For each code with a fix: `--fix --unsafe-fixes --ignore <code>` applies
// the other fixes of the file and leaves that code's findings and the text
// under them.
test("check --fix: an ignored code keeps its findings and their text, for every code with a fix", (t) => {
  const keep = "@prefix keep: <http://keep/> .\n"
  const cases = [
    ["undeclared-prefix", { "a.ttl": `${keep}<http://example.org/s> foaf:name "a" .\n` }],
    ["unused-prefix", { "a.ttl": `${keep}<http://example.org/s> foaf:name "a" .\n` }],
    ["duplicate-prefix", { "a.ttl": "@prefix ex: <http://example.org/> .\n@prefix ex: <http://example.org/> .\nex:s ex:p foaf:x .\n" }],
    ["unknown-term", { "a.ttl": `@prefix foaf: <http://xmlns.com/foaf/0.1/> .\n${keep}<http://example.org/a> foaf:nam "x" .\n` }],
    ["undescribed-term", {
      "vocab.ttl": `${PREFIXES}ex:Person a rdfs:Class .\nex:Place a rdfs:Class .\nex:name a rdf:Property .\n`,
      "a.ttl": `@prefix ex: <http://example.org/> .\n${keep}ex:bob a ex:Persn .\n`,
    }],
    ["label-whitespace", { "a.ttl": `@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n${keep}<http://example.org/a> rdfs:label " a " .\n` }],
    ["jsonld-undefined-prefix", { "a.jsonld": `{"@context": {"label": "http://www.w3.org/2000/01/rdf-schema#label"}, "@id": "http://example.org/a", "label": " x ", "foaf:name": "y"}\n` }],
    ["undeclared-prefix", { "a.rq": "PREFIX keep: <http://keep/>\nSELECT * WHERE { ?s foaf:name ?o }\n" }],
    ["unused-prefix", { "a.rq": "PREFIX keep: <http://keep/>\nSELECT * WHERE { ?s foaf:name ?o }\n" }],
  ]
  for (const [code, files] of cases) {
    const name = Object.keys(files).at(-1)
    const ws = workspace(t, files)
    const before = findings(ws, name, code)
    assert.ok(before.length > 0, `${code} in ${name}`)
    const r = run(ws, ["check", "--fix", "--unsafe-fixes", "--ignore", code])
    assert.match(r.err, /Applied \d+ fix/, `${code} in ${name}: the other fixes are applied`)
    assert.deepEqual(findings(ws, name, code), before, `${code} in ${name}`)
  }
})

test("check: --max-diagnostics, --statistics and --format json", (t) => {
  const ws = workspace(t, { "a.ttl": "<http://x/a> foaf:a 1 .\n<http://x/b> foaf:b 2 .\n<http://x/c> foaf:c 3 .\n" })
  const capped = run(ws, ["check", "--max-diagnostics", "1"])
  assert.equal(capped.lines.length, 1)
  assert.match(capped.err, /3 errors/, "the summary counts everything")
  const stats = run(ws, ["check", "--statistics"])
  assert.match(stats.out, /3\s+undeclared-prefix/)
  const json = JSON.parse(run(ws, ["check", "--format", "json"]).out)
  assert.equal(json.version, 1)
  assert.equal(json.files[0].path, "a.ttl")
  assert.equal(json.files[0].diagnostics.length, 3)
  assert.deepEqual(json.files[0].diagnostics[0].range.start, { line: 1, column: 14 })
  const file = path.join(ws, "report.json")
  const o = run(ws, ["check", "--format=json", "--output-file", "report.json"])
  assert.equal(o.out, "")
  assert.equal(JSON.parse(fs.readFileSync(file, "utf8")).version, 1)
})

// SHA-256 of the URL, as hash_name in src/fetch.rs names cache files; a cache
// file starts with a line that names its URL.
function cacheName(url) {
  return crypto.createHash("sha256").update(url).digest("hex")
}
const cacheText = (url, text) => `# turtle-lsp cache for ${url}\n${text}`

test("check: owl:imports resolve from the import cache, offline", (t) => {
  const ws = workspace(t, {
    "d.ttl": `@prefix owl: <http://www.w3.org/2002/07/owl#> .
<http://ex.com/d> a owl:Ontology ; owl:imports <http://ex.com/onto> .
`,
  })
  const missing = run(ws, ["check"])
  assert.match(missing.out, /^d\.ttl:2:48: info\[unresolved-import\]/)
  const cache = path.join(ws, ".cache", "imports")
  fs.mkdirSync(cache, { recursive: true })
  fs.writeFileSync(
    path.join(cache, `${cacheName("http://ex.com/onto")}.ttl`),
    cacheText("http://ex.com/onto", "<http://ex.com/onto> a <http://www.w3.org/2002/07/owl#Ontology> .\n"),
  )
  const found = run(ws, ["check"])
  assert.equal(found.out, "")
  assert.equal(found.code, 0)
})

test("check: imports.unresolved in turtle-lsp.json keeps SHACL results at full severity", (t) => {
  const ws = workspace(t, {
    "d.ttl": `@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
@prefix ex: <http://example.org/> .
<http://ex.com/d> a owl:Ontology ; owl:imports <http://ex.com/onto> .
ex:S a sh:NodeShape ; sh:targetClass ex:P ;
    sh:property [ sh:path ex:kind ; sh:class ex:Kind ] .
ex:a a ex:P ; ex:kind ex:k .
`,
  })
  const shacl = (r) => r.lines.filter((l) => l.includes("shacl-violation"))
  const soft = run(ws, ["check"])
  assert.equal(shacl(soft).length, 1, soft.out)
  assert.match(shacl(soft)[0], /: warning\[shacl-violation\] .*\(may change once these imports resolve: http:\/\/ex\.com\/onto\)$/)
  fs.writeFileSync(path.join(ws, "turtle-lsp.json"), JSON.stringify({ imports: { unresolved: "ignore" } }))
  const full = run(ws, ["check"])
  assert.equal(full.code, 1, full.err)
  assert.equal(shacl(full).length, 1, full.out)
  assert.match(shacl(full)[0], /: error\[shacl-violation\] /)
  assert.doesNotMatch(shacl(full)[0], /imports/)
  // The import is still reported.
  assert.ok(full.lines.some((l) => /^d\.ttl:4:\d+: info\[unresolved-import\]/.test(l)), full.out)
})

// ---- format ----

const UNFORMATTED = `@prefix ex: <http://example.org/> .
ex:bob a ex:Person ; ex:name "Bob" .
`

test("format --check: exit 1, the files listed, nothing changed", (t) => {
  const ws = workspace(t, { "a.ttl": UNFORMATTED, "q.rq": "select * where { ?s ?p ?o }\n" })
  const r = run(ws, ["format", "--check"])
  assert.equal(r.code, 1)
  assert.deepEqual(r.lines, ["a.ttl", "q.rq"])
  assert.equal(read(ws, "a.ttl"), UNFORMATTED)
})

test("format --check: an empty JSON-LD file is formatted (exit 0)", (t) => {
  for (const text of ["", "  \n", "\ufeff"]) {
    const ws = workspace(t, { "empty.jsonld": text })
    const r = run(ws, ["format", "--check"])
    assert.equal(r.code, 0, `${JSON.stringify(text)}: ${r.out}${r.err}`)
    assert.equal(r.out, "")
    assert.equal(run(ws, ["format"]).code, 0)
    assert.equal(read(ws, "empty.jsonld"), text)
  }
})

test("format: writes the files, and a second run changes nothing", (t) => {
  const ws = workspace(t, { "a.ttl": UNFORMATTED })
  const r = run(ws, ["format"])
  assert.equal(r.code, 0, r.err)
  const once = read(ws, "a.ttl")
  assert.notEqual(once, UNFORMATTED)
  assert.equal(run(ws, ["format"]).code, 0)
  assert.equal(read(ws, "a.ttl"), once)
  const c = run(ws, ["format", "--check"])
  assert.equal(c.code, 0)
  assert.equal(c.out, "")
})

test("format --diff: a unified diff, nothing changed", (t) => {
  const ws = workspace(t, { "a.ttl": UNFORMATTED })
  const r = run(ws, ["format", "--diff"])
  assert.equal(r.code, 1)
  assert.equal(read(ws, "a.ttl"), UNFORMATTED)
  assert.match(r.out, /^--- a\/a\.ttl\n\+\+\+ b\/a\.ttl\n@@ -1,2 \+1,\d+ @@\n/)
  assert.match(r.out, /\n-ex:bob a ex:Person ; ex:name "Bob" \.\n/)
})

test("format: a file with syntax errors is left alone and reported (exit 2)", (t) => {
  const broken = "ex:a ex:b\n"
  const ws = workspace(t, { "prefixes.ttl": "@prefix ex: <http://example.org/> .\n", "a.ttl": UNFORMATTED, "b.ttl": broken })
  for (const args of [["format", "--check"], ["format"]]) {
    const r = run(ws, args)
    assert.equal(r.code, 2, args.join(" "))
    assert.match(r.err, /^b\.ttl: not formatted: the file has 1 syntax error/m)
    assert.equal(read(ws, "b.ttl"), broken)
  }
  assert.notEqual(read(ws, "a.ttl"), UNFORMATTED, "the other files are formatted")
})

// ---- turtle-lsp.json is untrusted ----

// Like `run`, for a test whose own process must answer requests meanwhile.
function runAsync(ws, args) {
  return new Promise((resolve) => {
    const p = spawn(serverPath, args, {
      cwd: ws,
      env: { ...process.env, TURTLE_LSP_CACHE_DIR: path.join(ws, ".cache"), TURTLE_LSP_ALLOW_PRIVATE_HOSTS: "1", NO_COLOR: "1", NO_PROXY: "127.0.0.1,localhost" },
    })
    let out = ""
    let err = ""
    p.stdout.on("data", (d) => (out += d))
    p.stderr.on("data", (d) => (err += d))
    p.on("close", (code) => resolve({ code, out, err }))
  })
}

test("check: turtle-lsp.json cannot turn on the network; --network can", async (t) => {
  const hits = []
  const web = http.createServer((req, res) => {
    hits.push(req.url)
    res.writeHead(404)
    res.end()
  })
  await new Promise((r) => web.listen(0, "127.0.0.1", r))
  t.after(() => web.close())
  const ws = workspace(t, {
    "turtle-lsp.json": JSON.stringify({ imports: { network: true } }),
    "d.ttl": `@prefix owl: <http://www.w3.org/2002/07/owl#> .
<http://ex.com/d> a owl:Ontology ; owl:imports <http://127.0.0.1:${web.address().port}/x> .
`,
  })
  const off = await runAsync(ws, ["check", "--root", ws])
  assert.deepEqual(hits, [])
  assert.match(off.out, /info\[unresolved-import\]/)
  assert.match(off.err, /warning: turtle-lsp\.json: ignored imports\.network/)
  const on = await runAsync(ws, ["check", "--network"])
  assert.equal(hits.length, 1, JSON.stringify(hits))
  assert.equal(on.err.includes("ignored imports.network"), true, "the file still cannot do it; the flag did")
})

test("check: an import answered with HTTP 300 is not cached as loaded", async (t) => {
  const hits = []
  const web = http.createServer((req, res) => {
    hits.push(req.url)
    res.writeHead(300)
    res.end()
  })
  await new Promise((r) => web.listen(0, "127.0.0.1", r))
  t.after(() => web.close())
  const ws = workspace(t, {
    "d.ttl": `@prefix owl: <http://www.w3.org/2002/07/owl#> .
<http://ex.com/d> a owl:Ontology ; owl:imports <http://127.0.0.1:${web.address().port}/book> .
`,
  })
  const first = await runAsync(ws, ["check", "--network"])
  assert.match(first.out, /unresolved-import\].*300/, first.out + first.err)
  const second = await runAsync(ws, ["check", "--network"])
  assert.deepEqual(hits, ["/book", "/book"], second.out + second.err)
})

test("check: a context cached for a URL does not stand in for the ontology an import negotiates there", async (t) => {
  const hits = []
  const web = http.createServer((req, res) => {
    const jsonld = req.headers.accept.startsWith("application/ld+json")
    hits.push(jsonld ? "context" : "ontology")
    res.setHeader("Vary", "Accept")
    if (jsonld) {
      res.setHeader("content-type", "application/ld+json")
      res.end('{"@context": {"title": "http://example.org/title"}}')
    } else {
      res.setHeader("content-type", "text/turtle")
      res.end("<http://example.org/Book> a <http://www.w3.org/2002/07/owl#Class> .\n")
    }
  })
  await new Promise((r) => web.listen(0, "127.0.0.1", r))
  t.after(() => web.close())
  const url = `http://127.0.0.1:${web.address().port}/doc`
  const ctx = JSON.stringify({ "@context": url, "@id": "urn:one", title: "Example" })
  const main = `@prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix ex: <http://example.org/> .\n<http://ex.com/main> a owl:Ontology ; owl:imports <${url}> .\nex:x a ex:Book .\n`
  const undescribed = /undescribed-term\].*ex:Book/
  // Context then import, and import then context, over one cache each; then
  // both again offline.
  for (const order of [["ctx.jsonld", "main.ttl"], ["main.ttl", "ctx.jsonld"]]) {
    const ws = workspace(t, {})
    hits.length = 0
    for (const f of order) {
      for (const g of order) fs.rmSync(path.join(ws, g), { force: true })
      fs.writeFileSync(path.join(ws, f), f === "main.ttl" ? main : ctx)
      const r = await runAsync(ws, ["check", "--root", ws, "--network", f])
      if (f === "main.ttl") assert.doesNotMatch(r.out, undescribed, `${order}: ${r.out}${r.err}`)
      else assert.doesNotMatch(r.out + r.err, /context|error/i, `${order}: ${r.out}${r.err}`)
    }
    assert.deepEqual(hits.sort(), ["context", "ontology"], order.join(" "))
    for (const f of order) fs.writeFileSync(path.join(ws, f), f === "main.ttl" ? main : ctx)
    const offline = await runAsync(ws, ["check", "--root", ws])
    assert.doesNotMatch(offline.out, /undescribed-term\].*ex:Book|unresolved-import|context/, `${order} offline: ${offline.out}`)
    assert.equal(hits.length, 2)
  }
})

test("check: an import whose own import fails says so on the importing line", async (t) => {
  const web = http.createServer((req, res) => {
    if (req.url === "/a") {
      res.writeHead(200, { "content-type": "text/turtle" })
      res.end(`<http://127.0.0.1:${web.address().port}/a> <http://www.w3.org/2002/07/owl#imports> </b> .\n`)
    } else {
      res.writeHead(404)
      res.end()
    }
  })
  await new Promise((r) => web.listen(0, "127.0.0.1", r))
  t.after(() => web.close())
  const base = `http://127.0.0.1:${web.address().port}`
  const ws = workspace(t, {
    "main.ttl": `@prefix owl: <http://www.w3.org/2002/07/owl#> .\n<http://ex.com/main> a owl:Ontology ;\n    owl:imports <${base}/a> .\n`,
  })
  const r = await runAsync(ws, ["check", "--network"])
  const line = r.out.split("\n").find((l) => l.startsWith("main.ttl:3:"))
  assert.ok(line, r.out + r.err)
  assert.match(line, /warning\[/, line)
  assert.ok(line.includes(`<${base}/a>`) && line.includes(`<${base}/b>`), line)
})

test("check: a timeout in turtle-lsp.json that no duration can hold exits 2 with a message, not a panic", (t) => {
  const ws = workspace(t, { "a.ttl": "<http://x/a> <http://x/b> <http://x/c> .\n", "turtle-lsp.json": '{"query":{"timeoutSeconds":1e300}}' })
  const r = run(ws, ["check"])
  assert.equal(r.code, 2, r.err)
  assert.match(r.err, /^turtle-lsp: turtle-lsp\.json: query\.timeoutSeconds needs a number of seconds, not 1e\+300$/m)
  // The other commands ignore the value, with a warning.
  const f = run(ws, ["format", "--check"])
  assert.notEqual(f.code, 101, f.err)
  assert.match(f.err, /query\.timeoutSeconds needs a number of seconds/)
})

test("check: a limit in turtle-lsp.json above the defaults is ignored, with one warning naming the keys", (t) => {
  const ws = workspace(t, { "a.ttl": "<http://x/a> <http://x/b> <http://x/c> .\n", "turtle-lsp.json": '{"query":{"maxRows":0,"timeoutSeconds":0},"shacl":{"maxTriples":999999999}}' })
  const r = run(ws, ["check"])
  assert.equal(r.code, 0, r.err)
  const warnings = r.err.split("\n").filter((l) => l.includes("warning"))
  assert.equal(warnings.length, 1, r.err)
  for (const k of ["query.maxRows", "query.timeoutSeconds", "shacl.maxTriples"]) assert.ok(warnings[0].includes(k), warnings[0])
})

// ---- robustness: what a CI gate and a write-back tool must survive ----

const writeBytes = (ws, name, bytes) => {
  fs.mkdirSync(path.dirname(path.join(ws, name)), { recursive: true })
  fs.writeFileSync(path.join(ws, name), bytes)
}
// A process running as root can write a read-only file.
const root = process.platform === "win32" || process.getuid?.() === 0
const BROKEN = "ex:a ex:b ex:c .\nex:d ex:e ex:f\n"

test("check: a file that is not UTF-8 is an error of its own and the run goes on (exit 2)", (t) => {
  const ws = workspace(t, { "prefixes.ttl": PREFIXES, "a.ttl": CLEAN, "z-broken.ttl": BROKEN })
  writeBytes(ws, "m-binary.ttl", Buffer.from([0x65, 0x78, 0x3a, 0xff, 0xfe, 0x0a]))
  const r = run(ws, ["check"])
  assert.equal(r.code, 2, r.err)
  // The good files are still checked and reported, in path order.
  assert.deepEqual(r.lines.map((l) => l.split(" ")[0]), ["m-binary.ttl:1:1:", "z-broken.ttl:2:11:"])
  assert.match(r.lines[0], /^m-binary\.ttl:1:1: error\[encoding\] .*not valid UTF-8/)
  assert.match(r.err, /2 errors, 0 warnings in 2 files/)
  // In the other formats too.
  const j = JSON.parse(run(ws, ["check", "--format", "json"]).out)
  assert.deepEqual(j.files.map((f) => [f.path, f.diagnostics[0].code]), [["m-binary.ttl", "encoding"], ["z-broken.ttl", "syntax"]])
  assert.equal(j.summary.filesChecked, 4)
  // An unreadable file the user names is reported the same way; --ignore hides
  // the line, not the failure.
  const named = run(ws, ["check", "m-binary.ttl", "--ignore", "encoding"])
  assert.equal(named.code, 2)
  assert.equal(named.out, "")
})

test("check: a name that is a folder or cannot be read is an io error, not an abort", (t) => {
  const ws = workspace(t, { "prefixes.ttl": PREFIXES, "a.ttl": CLEAN })
  fs.mkdirSync(path.join(ws, "dir.ttl"))
  const r = run(ws, ["check", "a.ttl", "dir.ttl"])
  // A folder with a file name is walked, not read: nothing to report there.
  assert.equal(r.code, 0, r.err)
  if (!root && process.platform !== "win32") {
    writeBytes(ws, "locked.ttl", CLEAN)
    fs.chmodSync(path.join(ws, "locked.ttl"), 0o000)
    const l = run(ws, ["check"])
    fs.chmodSync(path.join(ws, "locked.ttl"), 0o644)
    assert.equal(l.code, 2, l.err)
    assert.match(l.lines.join("\n"), /^locked\.ttl:1:1: error\[io\] /m)
  }
})

test("check: a warning and a violation with the same range and message exit 1", (t) => {
  const shape = (name, extra) =>
    `ex:${name} sh:targetClass ex:Person ; sh:property [ sh:path ex:name ; sh:minCount 1 ; sh:message "needs a name" ${extra}] .\n`
  const ws = workspace(t, {
    "prefixes.ttl": PREFIXES,
    "shapes.ttl": shape("WarnShape", "; sh:severity sh:Warning ") + shape("ErrShape", "") + "ex:Person a rdfs:Class .\nex:name a rdf:Property .\n",
    "data.ttl": "ex:bob a ex:Person .\n",
  })
  const r = run(ws, ["check"])
  assert.equal(r.code, 1, r.out + r.err)
  assert.match(r.err, /1 error, 0 warnings/)
})

test("check: a folder that cannot be read is named and exits 2", (t) => {
  if (root) return t.skip("root can read it")
  const ws = workspace(t, { "prefixes.ttl": PREFIXES, "a.ttl": CLEAN, "locked/b.ttl": CLEAN })
  fs.chmodSync(path.join(ws, "locked"), 0o000)
  let r
  try {
    r = run(ws, ["check"])
  } finally {
    fs.chmodSync(path.join(ws, "locked"), 0o755)
  }
  assert.equal(r.code, 2, r.err)
  assert.match(r.err, /warning: locked: cannot be read: .*; skipped/)
})

test("a non-UTF-8 argument is a usage error (exit 2)", (t) => {
  if (process.platform === "win32") return t.skip("no raw bytes in arguments")
  const ws = workspace(t, { "a.ttl": CLEAN })
  const r = spawnSync("sh", ["-c", 'exec "$0" check "$(printf \'\\377.ttl\')"', serverPath], {
    cwd: ws,
    encoding: "utf8",
    timeout: 60000,
    env: { ...process.env, TURTLE_LSP_CACHE_DIR: path.join(ws, ".cache"), NO_COLOR: "1" },
  })
  assert.equal(r.status, 2, r.stderr)
  assert.match(r.stderr, /not valid UTF-8/)
})

test("query: 200 nested REGEX( in a FILTER is a syntax error at once", (t) => {
  // Each level doubled spargebra's parse before its grammar was left-factored.
  const ws = workspace(t, { "prefixes.ttl": PREFIXES, "a.ttl": CLEAN })
  const started = Date.now()
  const r = run(ws, ["query", "-e", `SELECT * WHERE { ?x ?p ?o FILTER(${"REGEX(".repeat(200)}?x) }`])
  assert.equal(r.code, 2, r.err)
  assert.equal(r.out, "")
  assert.match(r.err, /^-e:1:\d+: .*syntax error/)
  assert.ok(Date.now() - started < 10000, `${Date.now() - started} ms`)
})

test("format: a file that is not UTF-8 is not formatted, the others are (exit 2)", (t) => {
  const ws = workspace(t, { "a.ttl": UNFORMATTED })
  writeBytes(ws, "bad.ttl", Buffer.from([0xc3, 0x28, 0x0a]))
  const r = run(ws, ["format"])
  assert.equal(r.code, 2)
  assert.match(r.err, /^bad\.ttl: not formatted: not valid UTF-8/m)
  assert.notEqual(read(ws, "a.ttl"), UNFORMATTED)
  assert.deepEqual([...fs.readFileSync(path.join(ws, "bad.ttl"))], [0xc3, 0x28, 0x0a])
})

test("format: a read-only file is reported and left alone; the run finishes and exits 2", { skip: root }, (t) => {
  const ws = workspace(t, { "a.ttl": UNFORMATTED, "b-readonly.ttl": UNFORMATTED, "c.ttl": UNFORMATTED })
  fs.chmodSync(path.join(ws, "b-readonly.ttl"), 0o444)
  const r = run(ws, ["format"])
  assert.equal(r.code, 2)
  assert.match(r.err, /^b-readonly\.ttl: not formatted: is read-only/m)
  assert.match(r.err, /^2 files formatted$/m)
  assert.match(r.err, /^1 file could not be written$/m)
  assert.equal(read(ws, "b-readonly.ttl"), UNFORMATTED)
  assert.notEqual(read(ws, "a.ttl"), UNFORMATTED)
  assert.notEqual(read(ws, "c.ttl"), UNFORMATTED, "the files after the failure are formatted")
  assert.equal(fs.statSync(path.join(ws, "b-readonly.ttl")).mode & 0o777, 0o444)
})

test("check --fix: a file that cannot be written does not stop the others; exit 2", { skip: root }, (t) => {
  const text = "<http://x/a> rdfs:label \"a\" .\n"
  const ws = workspace(t, { "a.ttl": text, "b-readonly.ttl": text, "c.ttl": text })
  fs.chmodSync(path.join(ws, "b-readonly.ttl"), 0o444)
  const r = run(ws, ["check", "--fix"])
  assert.equal(r.code, 2, r.err)
  assert.match(r.err, /^b-readonly\.ttl: not fixed: is read-only/m)
  assert.match(r.err, /^Fixed 2 files; 1 file could not be written$/m)
  assert.equal(read(ws, "b-readonly.ttl"), text)
  for (const f of ["a.ttl", "c.ttl"]) assert.match(read(ws, f), /^@prefix rdfs:/)
  // What could not be fixed is still reported.
  assert.match(r.out, /^b-readonly\.ttl:1:14: error\[undeclared-prefix\]/m)
})

test("format: a file that has the temporary file's name is not the run's, and stays; exit 2", { skip: process.platform === "win32" }, (t) => {
  const ws = workspace(t, { "x.ttl": UNFORMATTED })
  // The shell makes the file under its own PID, which `exec` gives to the formatter.
  const script = ': > ".x.ttl.turtle-lsp-$$.tmp"; exec "$0" format x.ttl'
  const r = spawnSync("sh", ["-c", script, serverPath], {
    cwd: ws,
    encoding: "utf8",
    timeout: 60000,
    env: { ...process.env, TURTLE_LSP_CACHE_DIR: path.join(ws, ".cache"), NO_COLOR: "1" },
  })
  assert.equal(r.status, 2, r.stderr)
  assert.match(r.stderr, /^x\.ttl: not formatted: cannot write/m)
  assert.equal(read(ws, "x.ttl"), UNFORMATTED)
  const left = fs.readdirSync(ws).filter((n) => n.endsWith(".tmp"))
  assert.equal(left.length, 1, "the other owner's file is still there")
  assert.match(left[0], /^\.x\.ttl\.turtle-lsp-\d+\.tmp$/)
})

test("format: a symbolic link keeps pointing at its file, and the file's mode is kept", { skip: process.platform === "win32" }, (t) => {
  const ws = workspace(t, { "real/a.ttl": UNFORMATTED })
  fs.symlinkSync(path.join(ws, "real", "a.ttl"), path.join(ws, "link.ttl"))
  fs.chmodSync(path.join(ws, "real", "a.ttl"), 0o640)
  const r = run(ws, ["format", "link.ttl"])
  assert.equal(r.code, 0, r.err)
  assert.ok(fs.lstatSync(path.join(ws, "link.ttl")).isSymbolicLink())
  assert.notEqual(read(ws, "real/a.ttl"), UNFORMATTED)
  assert.equal(fs.statSync(path.join(ws, "real", "a.ttl")).mode & 0o777, 0o640)
  // No temporary file stays behind.
  assert.deepEqual(fs.readdirSync(path.join(ws, "real")), ["a.ttl"])
})

test("format and check --fix: CRLF files stay CRLF", (t) => {
  const crlf = UNFORMATTED.replace(/\n/g, "\r\n")
  const ws = workspace(t, { "a.ttl": crlf })
  assert.equal(run(ws, ["format"]).code, 0)
  const out = read(ws, "a.ttl")
  assert.notEqual(out, crlf)
  assert.ok(out.includes("\r\n") && !/[^\r]\n/.test(out), JSON.stringify(out))
})

// A `.rdf` or `.owl` file is read as its content says. Without its only
// `@prefix` line this Turtle starts with `<s> <p>`, which reads as XML: the
// next check reported 7 rdfxml-syntax errors.
test("check --fix: removing the last prefix of Turtle in a .rdf file keeps it Turtle", (t) => {
  const text = "@prefix ex: <http://example.org/> .\n<s> <p> <o> .\n"
  const ws = workspace(t, { "a.rdf": text, "a.owl": text, "a.ttl": text })
  const r = run(ws, ["check", "--fix"])
  assert.equal(r.code, 0, r.out)
  assert.match(r.err, /Applied 1 fix in 1 file/)
  assert.equal(read(ws, "a.rdf"), text)
  assert.equal(read(ws, "a.owl"), text)
  assert.equal(read(ws, "a.ttl"), "<s> <p> <o> .\n", "the name fixes the syntax: the unused prefix goes")
  const again = run(ws, ["check"])
  assert.equal(again.code, 0, again.out)
  assert.deepEqual(again.lines.map((l) => l.replace(/:.*?(\w+)\[/, " $1[").split("]")[0]), ["a.owl hint[unused-prefix", "a.rdf hint[unused-prefix"])
  // Two unused prefixes with a blank line between them: each removal alone
  // keeps the start Turtle, the two together would not. One goes.
  const two = workspace(t, { "b.rdf": "@prefix a: <http://a/> .\n\n@prefix b: <http://b/> .\n<s> <p> <o> .\n" })
  assert.match(run(two, ["check", "--fix"]).err, /Applied 1 fix in 1 file/)
  assert.equal(read(two, "b.rdf"), "\n@prefix b: <http://b/> .\n<s> <p> <o> .\n")
  assert.equal(run(two, ["check", "--min-severity", "warning"]).out, "")
})

test("check: a scan that stops at its cap says so and exits 2; what it checks is the first files in path order", (t) => {
  const ws = workspace(t, { "prefixes.ttl": PREFIXES })
  // The bad files are in the last folders: filesystem order must not matter.
  for (const n of ["a", "b", "c", "d"]) writeBytes(ws, `${n}/f.ttl`, n === "d" ? BROKEN : CLEAN)
  const r = run(ws, ["check"], { env: { TURTLE_LSP_MAX_FILES: "3" } })
  assert.equal(r.code, 2, r.err)
  assert.match(r.err, /warning: \.: more than 3 RDF and SPARQL files; the scan stopped at the first 3 in path order \(raise the limit with TURTLE_LSP_MAX_FILES\)/)
  assert.equal(r.out, "", "the first three in path order are a/f, b/f and c/f")
  // The same run is the same again, and a cap that fits is clean.
  assert.equal(run(ws, ["check"], { env: { TURTLE_LSP_MAX_FILES: "3" } }).err, r.err)
  const ok = run(ws, ["check"], { env: { TURTLE_LSP_MAX_FILES: "5" } })
  assert.equal(ok.code, 1, "now d/f.ttl is checked")
  assert.deepEqual(ok.lines.map((l) => l.split(":")[0]), ["d/f.ttl"])
  // Exactly at the cap (five files) is not a truncation.
  assert.equal(ok.err.includes("turtle-lsp: warning"), false)
  const bad = run(ws, ["check"], { env: { TURTLE_LSP_MAX_FILES: "many" } })
  assert.equal(bad.code, 2)
  assert.match(bad.err, /TURTLE_LSP_MAX_FILES needs a whole number above 0/)
  // format stops the same way, and writes only what it covers.
  const f = run(ws, ["format"], { env: { TURTLE_LSP_MAX_FILES: "1" } })
  assert.equal(f.code, 2)
  assert.match(f.err, /more than 1 RDF and SPARQL files/)
})

test("check: a named file that is not RDF or SPARQL is skipped with a warning (exit 2)", (t) => {
  const ws = workspace(t, { "prefixes.ttl": PREFIXES, "a.ttl": CLEAN, "data.txt": "notes\n" })
  for (const args of [["check", "data.txt"], ["check", "--format", "json", "data.txt"], ["format", "data.txt"]]) {
    const r = run(ws, args)
    assert.equal(r.code, 2, `${args.join(" ")}: ${r.err}`)
    assert.match(r.err, /^turtle-lsp: warning: data\.txt: not an RDF or SPARQL file, skipped$/m, args.join(" "))
  }
  // Found by a folder scan, it is no file of the run.
  const r = run(ws, ["check", "."])
  assert.equal(r.code, 0, r.err)
  assert.equal(r.err, "")
})

test("check: a file over 50 MB is skipped with a warning naming it (exit 2)", (t) => {
  const ws = workspace(t, { "prefixes.ttl": PREFIXES, "a.ttl": BROKEN })
  const big = path.join(ws, "sub", "big.ttl")
  fs.mkdirSync(path.dirname(big))
  fs.closeSync(fs.openSync(big, "w"))
  fs.truncateSync(big, 50 * 1024 * 1024 + 1) // sparse
  const r = run(ws, ["check"])
  assert.equal(r.code, 2, r.err)
  assert.match(r.err, /^turtle-lsp: warning: sub\/big\.ttl: larger than 50 MB, skipped$/m)
  assert.match(r.lines.join("\n"), /^a\.ttl:2:11: error\[syntax\]/)
})

test("check --format sarif: URIs are percent-encoded; a file outside the root is a file: URI without a base", (t) => {
  const ws = workspace(t, { ".git/HEAD": "", "repo/my data/a#b %c é.ttl": BROKEN })
  const outside = tempDir("turtle-cli-outside-")
  t.after(() => fs.rmSync(outside, { recursive: true, force: true }))
  writeBytes(outside, "out side#1.ttl", BROKEN)
  const repo = path.join(ws, "repo")
  const r = run(ws, ["check", "--root", repo, "--format", "sarif", path.join(outside, "out side#1.ttl"), repo], { cwd: repo })
  assert.equal(r.code, 1, r.err)
  const results = JSON.parse(r.out).runs[0].results
  const locs = results.map((x) => x.locations[0].physicalLocation.artifactLocation)
  assert.deepEqual(locs.find((l) => l.uriBaseId), { uri: "my%20data/a%23b%20%25c%20%C3%A9.ttl", uriBaseId: "%SRCROOT%" })
  const abs = locs.find((l) => !l.uriBaseId)
  assert.deepEqual(abs, { uri: pathToFileURL(path.join(outside, "out side#1.ttl")).href })
  assert.match(abs.uri, /out%20side%231\.ttl$/)
})

// How fast `check --statistics` counts them: latency.test.mjs.
test("check: 20,000 undeclared uses are counted; --format json still carries their fixes", (t) => {
  let text = ""
  for (let i = 0; i < 20000; i++) text += `<http://x/s${i}> foaf:name "n${i}" .\n`
  const ws = workspace(t, { "big.ttl": text })
  const stats = run(ws, ["check", "--statistics"])
  assert.equal(stats.code, 1)
  assert.deepEqual(stats.lines, ["  20000  undeclared-prefix", "  20000  total"])

  // Nine megabytes: past what the helper's pipe holds, so to a file.
  run(ws, ["check", "--format", "json", "--output-file", "report.json"])
  const report = JSON.parse(read(ws, "report.json"))
  const problems = report.files[0].diagnostics
  assert.equal(problems.length, 20000)
  assert.match(problems[19999].fixes[0].title, /^Add @prefix foaf:/)
  // The fix's edit is the one declaration, above the first use.
  assert.deepEqual(problems[0].fixes[0].edits[0].range, { start: { line: 1, column: 1 }, end: { line: 1, column: 1 } })
})

test("check --fix: CRLF text with a fix after its last line break keeps every line ending", (t) => {
  const ws = workspace(t, { "a.ttl": '@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\r\n<http://x/a> rdfs:labl "a" ;\r\n  foaf:name "b" .\r\n' })
  const r = run(ws, ["check", "--fix", "--unsafe-fixes"])
  assert.equal(r.code, 0, r.err)
  const fixed = read(ws, "a.ttl")
  assert.equal(fixed.split("\n").length - 1, fixed.split("\r\n").length - 1, JSON.stringify(fixed))
  assert.match(fixed, /rdfs:label "a"/)
  assert.match(fixed, /@prefix foaf: <http:\/\/xmlns\.com\/foaf\/0\.1\/> \.\r\n/)
})

test("check: --select and --ignore accept only codes turtle-lsp reports", (t) => {
  const ws = workspace(t, { "a.ttl": BROKEN })
  for (const flag of ["--select", "--ignore"]) {
    const r = run(ws, ["check", flag, "sintax"])
    assert.equal(r.code, 2)
    assert.equal(r.out, "")
    assert.match(r.err, new RegExp(`^turtle-lsp: ${flag}: unknown diagnostic code 'sintax' \\(known codes: syntax, `))
  }
  assert.equal(run(ws, ["check", "--select", "syntax"]).code, 1)
  assert.equal(run(ws, ["check", "--select", "unused-prefix"]).code, 0, "a code that does not occur selects nothing")
  assert.equal(run(ws, ["check", "--ignore", "syntax,undeclared-prefix"]).code, 0)
})

// A workspace whose a.ttl gets an unused-prefix hint (foaf:), an
// undescribed-term warning (ex:Persn: vocab.ttl makes ex: an own namespace)
// and an unknown-term warning (rdfs:labl); `settings` is its turtle-lsp.json.
function lintLists(t, settings) {
  const ws = workspace(t, {
    "vocab.ttl": `${PREFIXES}ex:Person a rdfs:Class .\nex:Place a rdfs:Class .\nex:name a rdf:Property .\nex:city a rdf:Property .\n`,
    "a.ttl": `@prefix ex: <http://example.org/> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
@prefix foaf: <http://xmlns.com/foaf/0.1/> .
ex:bob a ex:Persn ; rdfs:labl "Bob" .
`,
  })
  if (settings !== undefined) fs.writeFileSync(path.join(ws, "turtle-lsp.json"), JSON.stringify(settings))
  return ws
}
const lintCodes = (r) => r.lines.filter((l) => l.startsWith("a.ttl:")).map((l) => l.match(/\[([^\]]+)\]/)[1]).sort()

test("check: lint.ignore in turtle-lsp.json hides codes, --ignore adds to it", (t) => {
  // vocab.ttl's unused sh: prefix is a hint of its own; only a.ttl is compared.
  assert.deepEqual(lintCodes(run(lintLists(t), ["check"])), ["undescribed-term", "unknown-term", "unused-prefix"])
  const ws = lintLists(t, { lint: { ignore: ["unused-prefix"] } })
  assert.deepEqual(lintCodes(run(ws, ["check"])), ["undescribed-term", "unknown-term"])
  assert.deepEqual(lintCodes(run(ws, ["check", "--ignore", "unknown-term"])), ["undescribed-term"])
  // --select cannot bring back what the file ignores.
  assert.deepEqual(lintCodes(run(ws, ["check", "--select", "unused-prefix,unknown-term"])), ["unknown-term"])
  // The file's lint.undescribedTerms: false still works next to the list.
  fs.writeFileSync(path.join(ws, "turtle-lsp.json"), JSON.stringify({ lint: { ignore: ["unused-prefix"], undescribedTerms: false } }))
  const r = run(ws, ["check"])
  assert.deepEqual(lintCodes(r), ["unknown-term"])
  assert.equal(r.err.includes("turtle-lsp.json"), false, r.err)
})

test("check: warnings hidden by lint.ignore and --ignore do not count against --max-warnings", (t) => {
  const ws = lintLists(t, { lint: { ignore: ["undescribed-term"] } })
  assert.equal(run(ws, ["check"]).code, 0, "warnings alone pass")
  // One warning left (unknown-term): over a limit of 0, within 1.
  assert.equal(run(ws, ["check", "--max-warnings=0"]).code, 1)
  assert.equal(run(ws, ["check", "--max-warnings=1"]).code, 0)
  // --ignore hides the last one: no warnings, so a limit of 0 passes.
  const none = run(ws, ["check", "--max-warnings=0", "--ignore", "unknown-term"])
  assert.equal(none.code, 0, none.out)
  assert.deepEqual(lintCodes(none), ["unused-prefix"])
  // Without the file both warnings count.
  fs.rmSync(path.join(ws, "turtle-lsp.json"))
  assert.equal(run(ws, ["check", "--max-warnings=1"]).code, 1)
})

test("check: an off-by-default code is a known code; lint.enable with it or an unknown code changes nothing else", (t) => {
  const ws = lintLists(t)
  for (const flag of ["--select", "--ignore"]) {
    const r = run(ws, ["check", flag, "missing-ontology-license"])
    assert.equal(r.code, 0, `${flag}: ${r.err}`)
  }
  // Not enabled: --select of the code reports nothing.
  assert.deepEqual(run(ws, ["check", "--select", "missing-ontology-license"]).lines, [])
  fs.writeFileSync(
    path.join(ws, "turtle-lsp.json"),
    JSON.stringify({ lint: { enable: ["missing-ontology-license", "unused-prefix", "no-such-code"] } }),
  )
  const r = run(ws, ["check"])
  assert.equal(r.code, 0, r.err)
  assert.deepEqual(lintCodes(r), ["undescribed-term", "unknown-term", "unused-prefix"])
  assert.equal(r.err.includes("turtle-lsp.json"), false, r.err)
})

test("a word that is no command fails instead of starting the server", (t) => {
  const ws = workspace(t, {})
  for (const word of ["chek", "serve", "foo.ttl"]) {
    const r = spawnSync(serverPath, [word], { cwd: ws, encoding: "utf8", timeout: 10000, input: "" })
    assert.equal(r.status, 2, `${word}: ${r.stderr}`)
    assert.equal(r.stdout, "")
    assert.match(r.stderr, new RegExp(`^turtle-lsp: unknown command '${word}'\n\nUsage:`))
  }
})

test("--version prints to stdout; help COMMAND shows that command's options", () => {
  const v = spawnSync(serverPath, ["--version"], { encoding: "utf8", timeout: 10000 })
  assert.equal(v.status, 0)
  assert.match(v.stdout, /^turtle-lsp \d+\.\d+\.\d+\S*\n$/)
  assert.equal(v.stderr, "")
  const help = (...args) => spawnSync(serverPath, args, { encoding: "utf8", timeout: 10000 })
  assert.match(help("help", "check").stdout, /^Usage: turtle-lsp check /)
  assert.match(help("help", "format").stdout, /^Usage: turtle-lsp format /)
  assert.match(help("help", "query").stdout, /^Usage: turtle-lsp query /)
  assert.match(help("help").stdout, /^Usage:\n  turtle-lsp  /)
  const bad = help("help", "nothing")
  assert.equal(bad.status, 2)
  assert.match(bad.stderr, /no help for 'nothing'/)
})

test("check: --statistics cannot be combined with --format; query rejects '-' (standard input)", (t) => {
  const ws = workspace(t, { "a.ttl": CLEAN })
  const s = run(ws, ["check", "--statistics", "--format", "json"])
  assert.equal(s.code, 2)
  assert.match(s.err, /--statistics .*drop --format/)
  const r = run(ws, ["query", "-e", "ASK {}", "-"])
  assert.equal(r.code, 2)
  assert.match(r.err, /'-' \(standard input\) is not supported/)
})

test("format --diff: a file outside the current folder is labelled a/abs/path, not a//abs/path", (t) => {
  const ws = workspace(t, { "work/.keep": "" })
  const file = path.join(ws, "elsewhere.ttl")
  fs.writeFileSync(file, UNFORMATTED)
  const r = run(ws, ["format", "--diff", file], { cwd: path.join(ws, "work") })
  assert.equal(r.code, 1, r.err)
  const label = file.replace(/\\/g, "/").replace(/^\/+/, "")
  const [a, b] = r.out.split("\n")
  assert.equal(a, `--- a/${label}`)
  assert.equal(b, `+++ b/${label}`)
  assert.ok(!r.out.includes("a//"))
})

test("the pre-commit hooks match every extension the tool reads, and format's help lists them", () => {
  const yaml = fs.readFileSync(new URL("../.pre-commit-hooks.yaml", import.meta.url), "utf8")
  const patterns = [...yaml.matchAll(/^ {2}files: (.+)$/gm)].map((m) => new RegExp(m[1]))
  assert.equal(patterns.length, 2)
  for (const re of patterns) {
    for (const ext of ["ttl", "turtle", "trig", "nt", "nq", "jsonld", "rq", "ru", "sparql"]) assert.ok(re.test(`dir/file.${ext}`), ext)
    assert.ok(!re.test("file.json") && !re.test("file.ttl.bak"))
  }
  const help = spawnSync(serverPath, ["format", "--help"], { encoding: "utf8" }).stdout
  assert.match(help, /\.turtle/)
  assert.match(help, /JSON-LD/)
})

// ---- .owl and .rdf: read, never formatted or fixed (only an editor's rename writes them) ----

const OWL = `<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
     xmlns:owl="http://www.w3.org/2002/07/owl#"
     xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#"
     xml:base="http://example.org/onto">
    <owl:Ontology rdf:about="http://example.org/onto"/>
    <owl:Class rdf:about="http://example.org/Person">
        <rdfs:label>Person</rdfs:label>
    </owl:Class>
</rdf:RDF>
`
const FUNCTIONAL = `Prefix(:=<http://example.org/f#>)
Ontology(<http://example.org/f>
Declaration(Class(:A))
)
`
const BROKEN_OWL = OWL.replace("</owl:Class>", "</owl:Clas>")
// Two errors: a prefix not declared (3:15), a class expression missing (4:14).
const BROKEN_FUNCTIONAL = `Prefix(:=<http://example.org/f#>)
Ontology(<http://example.org/f>
SubClassOf(:A nope:B)
SubClassOf(:A)
Declaration(Class(:A))
)
`
const OWL_XML = `<?xml version="1.0"?>
<Ontology xmlns="http://www.w3.org/2002/07/owl#" ontologyIRI="http://example.org/x">
    <Prefix name="" IRI="http://example.org/x#"/>
    <Declaration><Class abbreviatedIRI=":A"/></Declaration>
</Ontology>
`
// An undeclared prefix (owx-syntax, 4:68), then an end tag that closes
// nothing, which leaves <Declaration> open (xml-syntax, 6:6 and 6:48).
const BROKEN_OWL_XML = `<?xml version="1.0"?>
<Ontology xmlns="http://www.w3.org/2002/07/owl#" ontologyIRI="http://example.org/x">
    <Prefix name="" IRI="http://example.org/x#"/>
    <SubClassOf><Class abbreviatedIRI=":A"/><Class abbreviatedIRI="nope:B"/></SubClassOf>
    <Declaration><Class abbreviatedIRI=":A"/></Declaration>
    <Declaration><Class abbreviatedIRI=":C"/></Class>
</Ontology>
`
const MANCHESTER = `Prefix: : <http://example.org/m#>
Ontology: <http://example.org/m>
Class: A
`
const firstTwo = (r) => r.lines.map((l) => l.split(" ").slice(0, 2).join(" "))

test("check: a clean .owl is read as RDF/XML and its terms are described (exit 0); a broken one is an xml-syntax error (exit 1), a Manchester one an unsupported-syntax warning", (t) => {
  const clean = workspace(t, { "onto.owl": OWL, "data.ttl": "@prefix ex: <http://example.org/> .\nex:bob a ex:Person .\n" })
  const r = run(clean, ["check", "--select", "undescribed-term,xml-syntax,unsupported-syntax"])
  assert.equal(r.code, 0, r.out + r.err)
  assert.equal(r.out, "")
  assert.equal(run(clean, ["check", "onto.owl"]).code, 0)

  const ws = workspace(t, { "onto.owl": OWL, "broken.rdf": BROKEN_OWL, "manchester.owl": MANCHESTER })
  const b = run(ws, ["check"])
  assert.equal(b.code, 1, b.err)
  assert.deepEqual(
    firstTwo(b),
    // At the end tag that closes nothing, and at the name of the element
    // it leaves open.
    ["broken.rdf:7:6: error[xml-syntax]", "broken.rdf:9:7: error[xml-syntax]", "manchester.owl:1:1: warning[unsupported-syntax]"],
  )
  assert.match(b.out, /manchester\.owl:1:1: warning\[unsupported-syntax\] The document holds OWL Manchester syntax, which turtle-lsp does not read/)
  assert.doesNotMatch(b.err, /not an RDF or SPARQL file/)
  // A named file is checked too, not skipped; nothing imports it, so it
  // warns (exit 0).
  const named = run(ws, ["check", "manchester.owl"])
  assert.equal(named.code, 0, named.out + named.err)
  assert.deepEqual(firstTwo(named), ["manchester.owl:1:1: warning[unsupported-syntax]"])
  assert.equal(run(ws, ["check", "--max-warnings", "0", "manchester.owl"]).code, 1)
})

test("check: a Functional .ofn or .owl is checked for errors (ofn-syntax, exit 1), with the exit codes of any syntax; a clean one has none (exit 0)", (t) => {
  const ws = workspace(t, { "onto.ofn": FUNCTIONAL, "functional.owl": FUNCTIONAL, "broken.ofn": BROKEN_FUNCTIONAL, "broken-functional.owl": BROKEN_FUNCTIONAL, "data.ttl": "@prefix ex: <http://example.org/> .\nex:a ex:b ex:c .\n" })
  const r = run(ws, ["check"])
  assert.equal(r.code, 1, r.out + r.err)
  assert.deepEqual(firstTwo(r), [
    "broken-functional.owl:3:15: error[ofn-syntax]",
    "broken-functional.owl:4:14: error[ofn-syntax]",
    "broken.ofn:3:15: error[ofn-syntax]",
    "broken.ofn:4:14: error[ofn-syntax]",
  ])
  assert.match(r.out, /^broken\.ofn:3:15: error\[ofn-syntax\] Undeclared prefix 'nope:'$/m)
  assert.match(r.out, /^broken\.ofn:4:14: error\[ofn-syntax\] Expected a class expression, found '\)'$/m)
  assert.doesNotMatch(r.out + r.err, /unsupported-syntax|not an RDF or SPARQL file/)
  // Named files: the clean ones pass, the broken ones fail.
  const clean = run(ws, ["check", "onto.ofn", "functional.owl"])
  assert.equal(clean.code, 0, clean.out + clean.err)
  assert.equal(clean.out, "")
  assert.equal(run(ws, ["check", "broken.ofn"]).code, 1)
  // The code is selected and ignored like any other.
  assert.equal(run(ws, ["check", "--ignore", "ofn-syntax"]).code, 0)
  const selected = run(ws, ["check", "--select", "ofn-syntax", "broken.ofn"])
  assert.equal(selected.code, 1)
  assert.equal(selected.lines.length, 2)
  // As JSON: each problem's code, severity and position.
  const j = JSON.parse(run(ws, ["check", "--format", "json", "broken.ofn"]).out)
  assert.deepEqual(j.files.map((f) => f.path), ["broken.ofn"])
  assert.deepEqual(
    j.files[0].diagnostics.map((d) => [d.code, d.severity, d.range.start, d.fixes]),
    [["ofn-syntax", "error", { line: 3, column: 15 }, []], ["ofn-syntax", "error", { line: 4, column: 14 }, []]],
  )
  assert.equal(j.summary.errors, 2)
})

test("check: an OWL/XML .owx or .owl is checked for errors (owx-syntax and xml-syntax, exit 1), with the exit codes of any syntax; a clean one has none (exit 0)", (t) => {
  const ws = workspace(t, { "onto.owx": OWL_XML, "upper.OWX": OWL_XML, "owlxml.owl": OWL_XML, "broken.owx": BROKEN_OWL_XML, "broken-owlxml.owl": BROKEN_OWL_XML, "data.ttl": "@prefix ex: <http://example.org/> .\nex:a ex:b ex:c .\n" })
  const r = run(ws, ["check"])
  assert.equal(r.code, 1, r.out + r.err)
  assert.deepEqual(firstTwo(r), [
    "broken-owlxml.owl:4:68: error[owx-syntax]",
    "broken-owlxml.owl:6:6: error[xml-syntax]",
    "broken-owlxml.owl:6:48: error[xml-syntax]",
    "broken.owx:4:68: error[owx-syntax]",
    "broken.owx:6:6: error[xml-syntax]",
    "broken.owx:6:48: error[xml-syntax]",
  ])
  assert.match(r.out, /^broken\.owx:4:68: error\[owx-syntax\] Undeclared prefix 'nope:'/m)
  assert.match(r.out, /^broken\.owx:6:48: error\[xml-syntax\] <\/Class> closes no open element$/m)
  assert.doesNotMatch(r.out + r.err, /unsupported-syntax|not an RDF or SPARQL file/)
  assert.match(r.err, /6 errors, 0 warnings in 2 files/)
  // Named files: the clean ones pass, the broken ones fail.
  const clean = run(ws, ["check", "onto.owx", "upper.OWX", "owlxml.owl"])
  assert.equal(clean.code, 0, clean.out + clean.err)
  assert.equal(clean.out, "")
  assert.equal(run(ws, ["check", "broken.owx"]).code, 1)
  // Each code is selected and ignored like any other.
  assert.equal(run(ws, ["check", "--ignore", "owx-syntax"]).code, 1)
  assert.equal(run(ws, ["check", "--ignore", "owx-syntax,xml-syntax"]).code, 0)
  assert.equal(run(ws, ["check", "--exit-zero", "broken.owx"]).code, 0)
  const selected = run(ws, ["check", "--select", "owx-syntax", "broken.owx"])
  assert.equal(selected.code, 1)
  assert.deepEqual(firstTwo(selected), ["broken.owx:4:68: error[owx-syntax]"])
  // As JSON: each problem's code, severity and position.
  const j = JSON.parse(run(ws, ["check", "--format", "json", "broken.owx"]).out)
  assert.deepEqual(j.files.map((f) => f.path), ["broken.owx"])
  assert.deepEqual(
    j.files[0].diagnostics.map((d) => [d.code, d.severity, d.range.start, d.fixes]),
    [
      ["owx-syntax", "error", { line: 4, column: 68 }, []],
      ["xml-syntax", "error", { line: 6, column: 6 }, []],
      ["xml-syntax", "error", { line: 6, column: 48 }, []],
    ],
  )
  assert.equal(j.summary.errors, 3)
})

test("check: an unsupported-syntax .owl that a workspace file imports is an error (exit 1), through a catalog or a file: IRI", (t) => {
  const catalog = `<?xml version="1.0"?>
<catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog">
    <uri name="http://example.org/m" uri="vendor/manchester.owl"/>
</catalog>
`
  const app = `@prefix owl: <http://www.w3.org/2002/07/owl#> .
<http://example.org/app> a owl:Ontology ; owl:imports <http://example.org/m> .
`
  const ws = workspace(t, { "catalog-v001.xml": catalog, "app.ttl": app, "vendor/manchester.owl": MANCHESTER, "other.owl": MANCHESTER })
  for (const args of [["check"], ["check", "vendor/manchester.owl", "other.owl"]]) {
    const r = run(ws, args)
    assert.equal(r.code, 1, args.join(" ") + "\n" + r.out + r.err)
    const found = firstTwo(r).filter((l) => l.includes("unsupported-syntax"))
    assert.deepEqual(found, ["other.owl:1:1: warning[unsupported-syntax]", "vendor/manchester.owl:1:1: error[unsupported-syntax]"], args.join(" "))
  }
  // The import is unresolved, and says why.
  assert.match(run(ws, ["check", "app.ttl"]).out, /app\.ttl:2:\d+: info\[unresolved-import\] .*which could not be loaded: it holds OWL Manchester syntax/)
  // Through a file: IRI, without the catalog.
  fs.rmSync(path.join(ws, "catalog-v001.xml"))
  const iri = pathToFileURL(path.join(fs.realpathSync(ws), "other.owl")).href
  fs.writeFileSync(path.join(ws, "app.ttl"), app.replace("<http://example.org/m>", `<${iri}>`))
  const r = run(ws, ["check"])
  assert.equal(r.code, 1, r.out + r.err)
  const found = firstTwo(r).filter((l) => l.includes("unsupported-syntax"))
  assert.deepEqual(found, ["other.owl:1:1: error[unsupported-syntax]", "vendor/manchester.owl:1:1: warning[unsupported-syntax]"])
  // `--ignore unsupported-syntax` hides it.
  assert.equal(run(ws, ["check", "--ignore", "unsupported-syntax", "other.owl", "vendor/manchester.owl"]).code, 0)
})

// The catalog's import IRI is the base of the file's relative IRIs, so the
// importing file's `o:Pump` is the import's `#Pump`, not the workspace copy's.
// No file states the import IRI: one that does resolves the import itself,
// before the catalog.
const RELATIVE_ONTOLOGIES = {
  "onto.owl": `<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#" xmlns:owl="http://www.w3.org/2002/07/owl#">
<owl:Ontology rdf:about=""/><owl:Class rdf:ID="Pump"/><owl:Class rdf:ID="Valve"><rdfs:subClassOf rdf:resource="#Pump"/></owl:Class></rdf:RDF>
`,
  "onto.owx": `<Ontology xmlns="http://www.w3.org/2002/07/owl#">
<Declaration><Class IRI="#Pump"/></Declaration><Declaration><Class IRI="#Valve"/></Declaration>
<SubClassOf><Class IRI="#Valve"/><Class IRI="#Pump"/></SubClassOf></Ontology>
`,
  "onto.ttl": `@prefix : <#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
<> a owl:Ontology .
:Pump a owl:Class .
:Valve a owl:Class ; rdfs:subClassOf :Pump .
`,
}
for (const [name, onto] of Object.entries(RELATIVE_ONTOLOGIES)) {
  test(`check: a workspace file imported through a catalog is read with its relative IRIs at the import IRI (${name})`, (t) => {
    const catalog = `<?xml version="1.0"?>
<catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog"><uri name="http://example.org/onto" uri="${name}"/></catalog>
`
    const app = (type) => `@prefix ex: <http://example.org/> .
@prefix o: <http://example.org/onto#> .
@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix sh: <http://www.w3.org/ns/shacl#> .
ex:app a owl:Ontology ; owl:imports <http://example.org/onto> .
ex:PlantShape a sh:NodeShape ; sh:targetNode ex:plant ; sh:property [ sh:path ex:has ; sh:class o:Pump ] .
ex:plant ex:has ex:v1 .
ex:v1 a ${type} .
`
    const ws = workspace(t, { "catalog-v001.xml": catalog, "app.ttl": app("o:Valve"), [name]: onto })
    const clean = run(ws, ["check", "app.ttl"])
    assert.equal(clean.code, 0, clean.out + clean.err)
    assert.doesNotMatch(clean.out, /shacl-violation/)
    // The shape is checked: a value of another class is still an error.
    fs.writeFileSync(path.join(ws, "app.ttl"), app("ex:Tank"))
    const wrong = run(ws, ["check", "app.ttl"])
    assert.equal(wrong.code, 1, wrong.out + wrong.err)
    assert.match(wrong.out, /shacl-violation.*is not an instance of o:Pump/)
  })
}

test("check: a workspace file imported through a catalog, relative only in its header, is counted once", (t) => {
  const ws = workspace(t, {
    "catalog-v001.xml": '<catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog"><uri name="http://example.org/core" uri="core.ttl"/></catalog>',
    "prefixes.ttl": `${PREFIXES}@prefix owl: <http://www.w3.org/2002/07/owl#> .\n`,
    "core.ttl": "<> a owl:Ontology .\nex:plant ex:has [ ex:serial 1 ] .\n",
    "app.ttl": "ex:app a owl:Ontology ; owl:imports <http://example.org/core> .\nex:S a sh:NodeShape ; sh:targetNode ex:plant ; sh:property [ sh:path ex:has ; sh:maxCount 1 ] .\n",
  })
  const r = run(ws, ["check"])
  assert.doesNotMatch(r.out, /shacl-violation|undeclared/, r.out)
  assert.equal(r.code, 0, r.out + r.err)
})

test("check: a Functional ontology that a workspace file imports is read: the import resolves through a catalog or a file: IRI, its terms are described, and a broken one loads in part", (t) => {
  const catalog = `<?xml version="1.0"?>
<catalog xmlns="urn:oasis:names:tc:entity:xmlns:xml:catalog">
    <uri name="http://example.org/f" uri="vendor/functional.ofn"/>
</catalog>
`
  const app = `@prefix owl: <http://www.w3.org/2002/07/owl#> .
@prefix f: <http://example.org/f#> .
<http://example.org/app> a owl:Ontology ; owl:imports <http://example.org/f> .
f:a a f:A .
`
  const ws = workspace(t, { "catalog-v001.xml": catalog, "app.ttl": app, "vendor/functional.ofn": FUNCTIONAL, "other.owl": BROKEN_FUNCTIONAL })
  // Only the broken file's own errors: no unsupported-syntax, no
  // unresolved import, and f:A is described.
  const r = run(ws, ["check"])
  assert.equal(r.code, 1, r.out + r.err)
  assert.deepEqual(firstTwo(r), ["other.owl:3:15: error[ofn-syntax]", "other.owl:4:14: error[ofn-syntax]"])
  assert.doesNotMatch(r.out, /unsupported-syntax|unresolved-import|undescribed-term|unknown-term/)
  const app_only = run(ws, ["check", "app.ttl", "vendor/functional.ofn"])
  assert.equal(app_only.code, 0, app_only.out + app_only.err)
  assert.equal(app_only.out, "")
  // Through a file: IRI to the broken .owl, without the catalog: loaded up
  // to what its errors break, and the importer says where.
  fs.rmSync(path.join(ws, "catalog-v001.xml"))
  const iri = pathToFileURL(path.join(fs.realpathSync(ws), "other.owl")).href
  fs.writeFileSync(path.join(ws, "app.ttl"), app.replace("<http://example.org/f>", `<${iri}>`))
  const viaFile = run(ws, ["check", "app.ttl"])
  assert.match(viaFile.out, /app\.ttl:3:\d+: warning\[import-truncated\] Import <file:[^>]*other\.owl> is loaded only in part: .*other\.owl has an error at line 3, column 21: Undeclared prefix 'nope:'/)
  assert.doesNotMatch(viaFile.out, /unsupported-syntax|unresolved-import/)
})

test("format: RDF/XML, Functional and OWL/XML files in a folder are passed over without a word (exit 0); a named one is not formatted: RDF/XML, OWL Functional syntax, OWL/XML (exit 2); an .owl that holds Turtle is Turtle", (t) => {
  const ws = workspace(t, { "onto.owl": OWL, "broken.rdf": BROKEN_OWL, "functional.owl": FUNCTIONAL, "onto.ofn": FUNCTIONAL, "broken.ofn": BROKEN_FUNCTIONAL, "onto.owx": OWL_XML, "broken.owx": BROKEN_OWL_XML, "owlxml.owl": OWL_XML, "a.ttl": UNFORMATTED })
  for (const args of [["format", "--check"], ["format", "--diff"]]) {
    const r = run(ws, args)
    assert.equal(r.code, 1, args.join(" "))
    assert.doesNotMatch(r.out + r.err, /owl|owx|rdf|ofn/i, args.join(" "))
  }
  const j = run(ws, ["format", "--check", "--format", "json"])
  const v = JSON.parse(j.out)
  assert.deepEqual(v.files.map((f) => f.path), ["a.ttl"])
  assert.deepEqual(v.summary, { changed: 1, notFormatted: 0, filesChecked: 1 })
  const r = run(ws, ["format", "."])
  assert.equal(r.code, 0, r.err)
  assert.equal(r.out, "")
  assert.equal(r.err, "1 file formatted\n")
  assert.equal(run(ws, ["format"]).code, 0)
  const named = run(ws, ["format", "onto.owl", "broken.rdf"])
  assert.equal(named.code, 2)
  assert.equal(named.err, "broken.rdf: not formatted: RDF/XML\nonto.owl: not formatted: RDF/XML\n")
  assert.equal(read(ws, "onto.owl"), OWL)
  assert.equal(read(ws, "broken.rdf"), BROKEN_OWL)
  assert.equal(read(ws, "functional.owl"), FUNCTIONAL)
  const functional = run(ws, ["format", "onto.ofn", "functional.owl", "broken.ofn"])
  assert.equal(functional.code, 2)
  assert.equal(functional.err, "broken.ofn: not formatted: OWL Functional syntax\nfunctional.owl: not formatted: OWL Functional syntax\nonto.ofn: not formatted: OWL Functional syntax\n")
  assert.equal(read(ws, "onto.ofn"), FUNCTIONAL)
  assert.equal(read(ws, "broken.ofn"), BROKEN_FUNCTIONAL)
  const owlXml = run(ws, ["format", "onto.owx", "owlxml.owl", "broken.owx"])
  assert.equal(owlXml.code, 2)
  assert.equal(owlXml.err, "broken.owx: not formatted: OWL/XML\nonto.owx: not formatted: OWL/XML\nowlxml.owl: not formatted: OWL/XML\n")
  assert.equal(read(ws, "onto.owx"), OWL_XML)
  assert.equal(read(ws, "owlxml.owl"), OWL_XML)
  assert.equal(read(ws, "broken.owx"), BROKEN_OWL_XML)
  // The content decides: Turtle under an .owl name is formatted as Turtle.
  fs.writeFileSync(path.join(ws, "turtle.owl"), UNFORMATTED)
  const turtle = run(ws, ["format", "--check"])
  assert.equal(turtle.code, 1)
  assert.deepEqual(turtle.lines, ["turtle.owl"])
})

test("check --fix and format leave an .owl byte for byte, while they change the Turtle beside it", (t) => {
  // The .owl uses ex:Thing only as an rdf:resource, and has a label with
  // whitespace, a fix of which would rewrite it.
  const owl = `<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#"
     xmlns:rdfs="http://www.w3.org/2000/01/rdf-schema#">
    <rdf:Description rdf:about="http://example.org/item">
        <rdfs:seeAlso rdf:resource="http://example.org/Thing"/>
        <rdfs:label> item </rdfs:label>
    </rdf:Description>
</rdf:RDF>
`
  const ttl = `@prefix ex: <http://example.org/> .
@prefix unused: <http://example.org/unused#> .
@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .
ex:Thing a rdfs:Class ; rdfs:label " Thing " .
`
  const functional = `Prefix(ex:=<http://example.org/>)
Prefix(unused:=<http://example.org/unused#>)
Ontology(AnnotationAssertion(rdfs:label ex:Thing " Thing "))
`
  const ws = workspace(t, { "onto.owl": owl, "data.rdf": owl, "model.ttl": ttl, "onto.ofn": functional })
  const bytes = (name) => fs.readFileSync(path.join(ws, name))
  const before = bytes("onto.owl")
  const fixed = run(ws, ["check", "--fix", "--unsafe-fixes", "."])
  assert.notEqual(read(ws, "model.ttl"), ttl, "the fixes change the Turtle")
  assert.doesNotMatch(read(ws, "model.ttl"), /unused/)
  assert.match(fixed.err, /in 1 file/)
  const fixedTtl = read(ws, "model.ttl")
  const f = run(ws, ["format", "."])
  assert.equal(f.code, 0, f.err)
  assert.notEqual(read(ws, "model.ttl"), fixedTtl, "format changes the Turtle")
  assert.ok(bytes("onto.owl").equals(before))
  assert.ok(bytes("data.rdf").equals(before))
  assert.equal(read(ws, "onto.ofn"), functional)
})

test("help and usage do not fail when the reader has gone", async () => {
  for (const args of [["--help"], ["help"], ["help", "check"], ["--version"]]) {
    const r = await new Promise((resolve) => {
      const p = spawn(serverPath, args, { env: { ...process.env, NO_COLOR: "1" } })
      // The reader goes before the first byte: every write fails.
      p.stdout.destroy()
      let err = ""
      p.stderr.on("data", (d) => (err += d))
      p.on("close", (code) => resolve({ code, err }))
    })
    assert.equal(r.code, 0, `${args.join(" ")}: ${r.err}`)
    assert.doesNotMatch(r.err, /panicked/, args.join(" "))
  }
})
