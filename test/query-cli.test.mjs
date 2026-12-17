// The command line: `turtle-lsp query`, run as a user runs it, on folders
// written by each test. Only stdout, stderr and the exit code are asserted.
import { test } from "node:test"
import assert from "node:assert/strict"
import { spawnSync } from "node:child_process"
import fs from "node:fs"
import path from "node:path"
import { pathToFileURL } from "node:url"
import { serverPath, tempDir } from "./lsp-client.mjs"

// The project's prefixes; the data files below declare none.
const PREFIXES = "@prefix ex: <http://example.org/> .\n"
const FILES = {
  ".git/HEAD": "",
  "prefixes.ttl": PREFIXES,
  "data/bob.ttl": 'ex:bob a ex:Person ;\n    ex:name "Bob" .\n',
  "alice.ttl": 'ex:alice a ex:Person ;\n    ex:name "Alice, A" .\n',
  "names.rq": "SELECT ?s ?name WHERE { ?s ex:name ?name } ORDER BY ?name\n",
}

// A workspace with `files` ({relative path: text}); removed after the test.
function workspace(t, files = FILES) {
  const ws = tempDir("turtle-query-")
  t.after(() => fs.rmSync(ws, { recursive: true, force: true }))
  fs.mkdirSync(path.join(ws, ".cache"))
  for (const [name, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(ws, name)), { recursive: true })
    fs.writeFileSync(path.join(ws, name), text)
  }
  return ws
}

// Runs `turtle-lsp query ARGS` in the workspace with a private import cache.
function query(ws, args) {
  const r = spawnSync(serverPath, ["query", ...args], {
    cwd: ws,
    encoding: "utf8",
    timeout: 60000,
    env: { ...process.env, TURTLE_LSP_CACHE_DIR: path.join(ws, ".cache"), NO_COLOR: "1" },
  })
  return { code: r.status, out: r.stdout, err: r.stderr }
}

test("query: SELECT prints an aligned table with the project's prefixes", (t) => {
  const r = query(workspace(t), ["names.rq"])
  assert.equal(r.code, 0, r.err)
  assert.equal(r.err, "")
  assert.equal(
    r.out,
    '?s       | ?name\n---------+-----------\nex:alice | "Alice, A"\nex:bob   | "Bob"\n',
  )
})

// A1/A5/A5-2: a relative namespace resolves against the prefixes.ttl, in
// the file itself and in every file it serves.
test("query: a relative namespace in prefixes.ttl names one predicate in every file", (t) => {
  const ws = workspace(t, {
    ".git/HEAD": "",
    "prefixes.ttl": "@prefix ex: <vocab/> .\nex:a ex:p ex:b .\n",
    "data.ttl": "ex:c ex:p ex:d .\n",
  })
  const base = pathToFileURL(fs.realpathSync(ws) + "/vocab/").href
  const ask = (s, o) => query(ws, ["-e", `ASK { <${base}${s}> <${base}p> <${base}${o}> }`])
  for (const [s, o] of [["a", "b"], ["c", "d"]]) {
    const r = ask(s, o)
    assert.equal(r.out, "true\n", `${s} ${o}: ${r.err}`)
    assert.equal(r.code, 0)
  }
})

test("query: --limit cuts the table and says so", (t) => {
  const r = query(workspace(t), ["names.rq", "--limit", "1"])
  assert.equal(r.code, 0, r.err)
  assert.equal(r.out.trimEnd().split("\n").at(-1), "showing 1 of 2 rows")
  assert.equal(r.out.split("\n").length, 5)
  const bad = query(workspace(t), ["names.rq", "--limit", "1", "--format", "csv"])
  assert.equal(bad.code, 2)
  assert.match(bad.err, /--limit works only with the table format/)
})

test("query: SELECT as SPARQL JSON", (t) => {
  const r = query(workspace(t), ["names.rq", "--format", "json"])
  assert.equal(r.code, 0, r.err)
  const j = JSON.parse(r.out)
  assert.deepEqual(j.head.vars, ["s", "name"])
  assert.deepEqual(j.results.bindings[0], {
    s: { type: "uri", value: "http://example.org/alice" },
    name: { type: "literal", value: "Alice, A" },
  })
  assert.equal(j.results.bindings.length, 2)
})

test("query: SELECT as CSV and TSV", (t) => {
  const ws = workspace(t)
  const csv = query(ws, ["names.rq", "--format=csv"])
  assert.equal(csv.code, 0, csv.err)
  assert.equal(csv.out, 's,name\r\nhttp://example.org/alice,"Alice, A"\r\nhttp://example.org/bob,Bob\r\n')
  const tsv = query(ws, ["names.rq", "--format", "tsv"])
  assert.equal(tsv.code, 0, tsv.err)
  assert.equal(tsv.out, '?s\t?name\n<http://example.org/alice>\t"Alice, A"\n<http://example.org/bob>\t"Bob"\n')
})

test("query: SELECT as Turtle is an error", (t) => {
  const r = query(workspace(t), ["names.rq", "--format", "turtle"])
  assert.equal(r.code, 2)
  assert.equal(r.out, "")
  assert.match(r.err, /--format turtle does not fit a SELECT query/)
})

test("query: ASK prints true (exit 0) or false (exit 1)", (t) => {
  const ws = workspace(t)
  const yes = query(ws, ["-e", "ASK { ex:bob a ex:Person }"])
  assert.deepEqual([yes.code, yes.out], [0, "true\n"], yes.err)
  const no = query(ws, ["-e", "ASK { ex:carol a ex:Person }"])
  assert.deepEqual([no.code, no.out], [1, "false\n"], no.err)
  const json = query(ws, ["-e", "ASK { ex:carol a ex:Person }", "--format", "json"])
  assert.equal(json.code, 1, json.err)
  assert.deepEqual(JSON.parse(json.out), { head: {}, boolean: false })
  const csv = query(ws, ["-e", "ASK {}", "--format", "csv"])
  assert.equal(csv.code, 2)
  assert.match(csv.err, /does not fit an ASK query/)
})

test("query: CONSTRUCT prints Turtle with the prefixes it uses", (t) => {
  const ws = workspace(t)
  const r = query(ws, ["-e", "CONSTRUCT { ?s ex:knows ex:carol } WHERE { ?s a ex:Person }"])
  assert.equal(r.code, 0, r.err)
  assert.equal(r.out, "@prefix ex: <http://example.org/> .\n\nex:alice ex:knows ex:carol .\n\nex:bob ex:knows ex:carol .\n")
  const table = query(ws, ["-e", "DESCRIBE ex:bob", "--format", "table"])
  assert.equal(table.code, 2)
  assert.match(table.err, /does not fit a CONSTRUCT or DESCRIBE query; use turtle/)
})

test("query: paths choose the data; the query file is not data", (t) => {
  const ws = workspace(t)
  const r = query(ws, ["names.rq", "data", "--format", "csv"])
  assert.equal(r.code, 0, r.err)
  assert.equal(r.out, "s,name\r\nhttp://example.org/bob,Bob\r\n")
  const one = query(ws, ["-e", "SELECT ?s WHERE { ?s a ex:Person }", "alice.ttl", "--format", "csv"])
  assert.equal(one.out, "s\r\nhttp://example.org/alice\r\n")
  const missing = query(ws, ["names.rq", "nope"])
  assert.equal(missing.code, 2)
  assert.match(missing.err, /nope: no such file or directory/)
})

test("query: prefixes.ttl applies to the query and to headerless data in a subfolder", (t) => {
  const ws = workspace(t, {
    ".git/HEAD": "",
    "prefixes.ttl": "@prefix ex: <http://example.org/> .\n@prefix my: <http://my.example/> .\n",
    "sub/deep/data.ttl": "my:x ex:p my:y .\n",
    "sub/q.rq": "SELECT ?o WHERE { my:x ex:p ?o }\n",
  })
  const r = query(ws, ["sub/q.rq", "--format", "csv"])
  assert.equal(r.code, 0, r.err)
  assert.equal(r.out, "o\r\nhttp://my.example/y\r\n")
  const table = query(ws, ["sub/q.rq"])
  assert.match(table.out, /^my:y$/m)
})

test("query: a syntax error prints file:line:col and exits 2", (t) => {
  const ws = workspace(t, { ...FILES, "bad.rq": "SELECT * WHERE {\n  ?s ?p\n}\n" })
  const r = query(ws, ["bad.rq"])
  assert.equal(r.code, 2)
  assert.equal(r.out, "")
  assert.match(r.err, /^bad\.rq:3:1: /)
  const inline = query(ws, ["-e", "SELECT ?x WHERE { ?x ?y }"])
  assert.equal(inline.code, 2)
  assert.match(inline.err, /^-e:1:25: /)
})

// A1/S2/S2-8: `check` and `query` set the parser up alike, so a setting
// prefix the parser refuses is the same one error in both.
test("query: a prefixes setting with a relative namespace is one readable error in check and in query", (t) => {
  const ws = workspace(t, {
    ".git/HEAD": "",
    "turtle-lsp.json": '{"prefixes":{"rel":"rel/"}}\n',
    "q.rq": "SELECT * WHERE { ?s rel:p ?o }\n",
  })
  const check = spawnSync(serverPath, ["check", "q.rq"], {
    cwd: ws,
    encoding: "utf8",
    timeout: 60000,
    env: { ...process.env, TURTLE_LSP_CACHE_DIR: path.join(ws, ".cache"), NO_COLOR: "1" },
  })
  assert.equal(check.status, 1, check.stdout + check.stderr)
  const errors = check.stdout.split("\n").filter((l) => l.includes(": error["))
  assert.equal(errors.length, 1, check.stdout)
  assert.match(errors[0], /^q\.rq:1:21: error\[syntax\] /)
  const r = query(ws, ["q.rq"])
  assert.equal(r.code, 2)
  assert.equal(r.out, "")
  assert.match(r.err, /^q\.rq:1:21: /)
  assert.doesNotMatch(r.err, /\['%'\]/)
  const message = errors[0].replace(/^q\.rq:1:21: error\[syntax\] /, "")
  assert.ok(message.startsWith(r.err.replace(/^q\.rq:1:21: /, "").trimEnd()), `${message}\n${r.err}`)
})

test("query: an UPDATE is not run", (t) => {
  const r = query(workspace(t), ["-e", "INSERT DATA { ex:a ex:b ex:c }"])
  assert.equal(r.code, 2)
  assert.equal(r.out, "")
  assert.match(r.err, /SPARQL UPDATE is not supported/)
})

test("query: bad flags and help", (t) => {
  const ws = workspace(t)
  assert.equal(query(ws, []).code, 2)
  assert.equal(query(ws, ["names.rq", "--format", "xml"]).code, 2)
  assert.equal(query(ws, ["names.rq", "--timeout", "soon"]).code, 2)
  for (const huge of ["1e300", "inf", "NaN", "-1"]) {
    const r = query(ws, ["names.rq", "--timeout", huge])
    assert.equal(r.code, 2, `${huge}: ${r.err}`)
    assert.match(r.err, /--timeout needs a number of seconds/)
  }
  const help = query(ws, ["--help"])
  assert.equal(help.code, 0)
  assert.match(help.out, /^Usage: turtle-lsp query/)
  const usage = spawnSync(serverPath, ["help"], { encoding: "utf8" })
  assert.match(usage.stdout, /turtle-lsp query \(FILE\.rq \| -e QUERY\)/)
})

test("query: a data file that is not UTF-8 fails the run and is named; '-' is rejected", (t) => {
  const ws = workspace(t, FILES)
  fs.writeFileSync(path.join(ws, "data", "bad.ttl"), Buffer.from([0x65, 0x78, 0x3a, 0xff, 0x0a]))
  const r = query(ws, ["names.rq"])
  assert.equal(r.code, 2)
  assert.equal(r.out, "", "no answer from half of the data")
  assert.match(r.err, /^turtle-lsp: data\/bad\.ttl: not valid UTF-8/)
  const stdin = query(workspace(t, FILES), ["names.rq", "-"])
  assert.equal(stdin.code, 2)
  assert.match(stdin.err, /standard input/)
})

test("query: a scan that stops at its cap fails the run instead of answering from part of the data", (t) => {
  const ws = workspace(t, FILES)
  const r = spawnSync(serverPath, ["query", "names.rq"], {
    cwd: ws,
    encoding: "utf8",
    timeout: 60000,
    env: { ...process.env, TURTLE_LSP_CACHE_DIR: path.join(ws, ".cache"), NO_COLOR: "1", TURTLE_LSP_MAX_FILES: "1" },
  })
  assert.equal(r.status, 2)
  assert.equal(r.stdout, "")
  assert.match(r.stderr, /more than 1 RDF and SPARQL files/)
})

// Data where only an inference types ex:bob: ex:knows has the range ex:Person.
const REASONING = {
  ".git/HEAD": "",
  "prefixes.ttl": PREFIXES + "@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n",
  "data.ttl": "ex:knows rdfs:range ex:Person .\nex:alice ex:knows ex:bob .\n",
  "people.rq": "SELECT ?p WHERE { ?p a ex:Person }\n",
}

test("query: --reasoning default adds inferred rows and notes them on stderr", (t) => {
  const ws = workspace(t, REASONING)
  const off = query(ws, ["people.rq", "--format", "csv"])
  assert.equal(off.code, 0, off.err)
  assert.equal(off.out, "p\r\n")
  assert.equal(off.err, "")
  const on = query(ws, ["people.rq", "--format", "csv", "--reasoning", "default"])
  assert.equal(on.code, 0, on.err)
  assert.equal(on.out, "p\r\nhttp://example.org/bob\r\n")
  assert.match(on.err, /^Includes \d+ inferred triples? \(TurbOWL, default rules\)\.\n$/)
  const json = query(ws, ["people.rq", "--format", "json", "--reasoning=complete"])
  assert.equal(json.code, 0, json.err)
  assert.deepEqual(JSON.parse(json.out).results.bindings, [{ p: { type: "uri", value: "http://example.org/bob" } }])
  assert.match(json.err, /^Includes \d+ inferred triples? \(TurbOWL, complete rules\)\.\n$/)
  const explicitOff = query(ws, ["people.rq", "--format", "csv", "--reasoning", "off"])
  assert.deepEqual([explicitOff.out, explicitOff.err], [off.out, ""])
})

test("query: --reasoning over the reasoning limit is skipped and says so", (t) => {
  const ws = workspace(t, { ...REASONING, "turtle-lsp.json": '{ "reasoning": { "maxTriples": 1 } }\n' })
  const r = query(ws, ["people.rq", "--format", "csv", "--reasoning", "default"])
  assert.equal(r.code, 0, r.err)
  assert.equal(r.out, "p\r\n")
  assert.equal(r.err, "Inferred triples skipped: the workspace has 2 triples, over the reasoning limit of 1.\n")
})

test("query: --reasoning that infers more than the reasoning limit is skipped and says so", (t) => {
  // Six triples, under the limit of 6; five links on a transitive property infer ten more.
  const ws = workspace(t, {
    ".git/HEAD": "",
    "prefixes.ttl": PREFIXES + "@prefix owl: <http://www.w3.org/2002/07/owl#> .\n",
    "turtle-lsp.json": '{ "reasoning": { "maxTriples": 6 } }\n',
    "data.ttl": "ex:p a owl:TransitiveProperty .\nex:a ex:p ex:b .\nex:b ex:p ex:c .\nex:c ex:p ex:d .\nex:d ex:p ex:e .\nex:e ex:p ex:f .\n",
    "reach.rq": "SELECT ?x WHERE { ex:a ex:p ?x } ORDER BY ?x\n",
  })
  const r = query(ws, ["reach.rq", "--format", "csv", "--reasoning", "default"])
  assert.equal(r.code, 0, r.err)
  assert.equal(r.out, "x\r\nhttp://example.org/b\r\n")
  assert.equal(r.err, "Inferred triples skipped: TurbOWL inferred more than 6 triples, over the reasoning limit.\n")
})

test("query: --reasoning takes off, default or complete", (t) => {
  const ws = workspace(t, REASONING)
  const r = query(ws, ["people.rq", "--reasoning", "nope"])
  assert.equal(r.code, 2)
  assert.equal(r.out, "")
  assert.match(r.err, /--reasoning must be off, default or complete, not 'nope'/)
  assert.equal(query(ws, ["people.rq", "--reasoning"]).code, 2)
  assert.match(query(ws, ["--help"]).out, /--reasoning R/)
})

test("query: turtle-lsp.json's query.reasoning applies without the flag; the flag overrides it", (t) => {
  const ws = workspace(t, { ...REASONING, "turtle-lsp.json": '{ "query": { "reasoning": "default" } }\n' })
  const r = query(ws, ["people.rq", "--format", "csv"])
  assert.equal(r.code, 0, r.err)
  assert.equal(r.out, "p\r\nhttp://example.org/bob\r\n")
  assert.match(r.err, /^Includes \d+ inferred triples? \(TurbOWL, default rules\)\.\n$/)
  const off = query(ws, ["people.rq", "--format", "csv", "--reasoning", "off"])
  assert.equal(off.code, 0, off.err)
  assert.deepEqual([off.out, off.err], ["p\r\n", ""])
})

// An OWL/XML ontology with one data assertion per name, and an axiom
// between them broken by `broken` when given.
const owlXml = (iri, names, broken = "") => `<?xml version="1.0"?>
<Ontology xmlns="http://www.w3.org/2002/07/owl#" ontologyIRI="http://example.org/${iri}">
    <Prefix name="" IRI="http://example.org/"/>
${names
  .map((name, i) => `${i === 1 ? broken : ""}    <DataPropertyAssertion><DataProperty abbreviatedIRI=":name"/><NamedIndividual abbreviatedIRI=":${name.toLowerCase().replaceAll(/\W+/g, "-")}"/><Literal>${name}</Literal></DataPropertyAssertion>\n`)
  .join("")}</Ontology>
`

test("query: .owl, .rdf, .ofn and .owx files are data, as their content gives it; a broken one up to its error, an OWL one its axioms", (t) => {
  const owl = (name) => `<?xml version="1.0"?>
<rdf:RDF xmlns:rdf="http://www.w3.org/1999/02/22-rdf-syntax-ns#" xmlns:ex="http://example.org/">
    <ex:Person rdf:about="http://example.org/${name}">
        <ex:name>${name}</ex:name>
    </ex:Person>
    <rdf:Description rdf:about="http://example.org/${name}-friend"><ex:name>${name}'s friend</ex:name></rdf:Description>
</rdf:RDF>
`
  const ws = workspace(t, {
    ...FILES,
    "onto/carol.owl": owl("carol"),
    "onto/dave.rdf": owl("dave").replace("</ex:Person>", "</ex:Persn>"),
    "onto/erin.owl": 'ex:erin ex:name "Erin" .\n',
    "onto/functional.owl": 'Prefix(:=<http://example.org/>)\nOntology(<http://example.org/f>\nDeclaration(Class(:Person))\nDataPropertyAssertion(:name :frank "Frank")\n)\n',
    "onto/gina.ofn": 'Prefix(:=<http://example.org/>)\nOntology(<http://example.org/g>\nDataPropertyAssertion(:name :gina "Gina")\nSubClassOf(:A nope:B)\n)\n',
    // OWL/XML: its axioms before and after the broken one.
    "onto/hank.OWX": owlXml("h", ["Hank", "Hank's friend"], '    <SubClassOf><Class abbreviatedIRI=":A"/><Class abbreviatedIRI="nope:B"/></SubClassOf>\n'),
    "onto/ivy.owl": owlXml("i", ["Ivy"]),
  })
  const r = query(ws, ["names.rq", "--format", "csv"])
  assert.equal(r.code, 0, r.err)
  assert.equal(
    r.out.replaceAll("\r\n", "\n"),
    // Ordered by name: upper case first. Dave's friend is after the error;
    // Gina's axiom is before hers; Hank's is before his and his friend's
    // after it.
    "s,name\nhttp://example.org/alice,\"Alice, A\"\nhttp://example.org/bob,Bob\nhttp://example.org/erin,Erin\nhttp://example.org/frank,Frank\nhttp://example.org/gina,Gina\nhttp://example.org/hank,Hank\nhttp://example.org/hank-s-friend,Hank's friend\nhttp://example.org/ivy,Ivy\nhttp://example.org/carol,carol\nhttp://example.org/carol-friend,carol's friend\nhttp://example.org/dave,dave\n",
  )
  // A query on one .owl file reads that file alone.
  const one = query(ws, ["-e", "ASK { ex:carol a ex:Person }", "onto/carol.owl"])
  assert.equal(one.code, 0, one.err)
  assert.equal(one.out, "true\n")
  const functional = query(ws, ["-e", "PREFIX owl: <http://www.w3.org/2002/07/owl#> ASK { ex:Person a owl:Class }", "onto/functional.owl"])
  assert.equal(functional.code, 0, functional.err)
  assert.equal(functional.out, "true\n")
  for (const file of ["onto/hank.OWX", "onto/ivy.owl"]) {
    const owx = query(ws, ["-e", "PREFIX owl: <http://www.w3.org/2002/07/owl#> SELECT ?o WHERE { ?o a owl:Ontology }", "--format", "csv", file])
    assert.equal(owx.code, 0, owx.err)
    assert.equal(owx.out.replaceAll("\r\n", "\n"), `o\nhttp://example.org/${file.includes("hank") ? "h" : "i"}\n`, file)
  }
})

test("query: CONSTRUCT prints an OWL Functional file's triples as Turtle, as the W3C mapping gives them", (t) => {
  const ofn = `Prefix(:=<http://example.org/>)
Prefix(rdfs:=<http://www.w3.org/2000/01/rdf-schema#>)
Ontology(<http://example.org/o>
Declaration(Class(:Widget))
SubClassOf(Annotation(rdfs:comment "why") :Widget ObjectSomeValuesFrom(:hasPart :Part))
)
`
  const prefixes = `${PREFIXES}@prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n`
  const ws = workspace(t, { ".git/HEAD": "", "prefixes.ttl": prefixes, "onto.ofn": ofn })
  const r = query(ws, ["-e", "CONSTRUCT { ?s ?p ?o } WHERE { ?s ?p ?o FILTER(isIRI(?s)) }", "onto.ofn"])
  assert.equal(r.code, 0, r.err)
  assert.match(r.out, /\nex:o a owl:Ontology \.\n\nex:Widget a owl:Class ;\n {4}rdfs:subClassOf _:g0 \.\n$/)
  // The restriction and the annotated axiom's node.
  const all = query(ws, ["-e", "SELECT (COUNT(*) AS ?n) WHERE { ?s ?p ?o }", "--format", "csv", "onto.ofn"])
  assert.equal(all.out.replaceAll("\r\n", "\n"), "n\n11\n", all.err)
  const axiom = query(ws, ["-e", "ASK { [] a owl:Axiom ; owl:annotatedSource ex:Widget ; owl:annotatedProperty rdfs:subClassOf ; rdfs:comment \"why\" }", "onto.ofn"])
  assert.equal(axiom.out, "true\n", axiom.err)
})

test("query: CONSTRUCT prints an OWL/XML file's triples as the W3C mapping gives them: the graph of the same ontology in Functional syntax", (t) => {
  const ofn = `Prefix(:=<http://example.org/>)
Prefix(rdfs:=<http://www.w3.org/2000/01/rdf-schema#>)
Ontology(<http://example.org/o>
Declaration(Class(:Widget))
SubClassOf(Annotation(rdfs:comment "why") :Widget ObjectSomeValuesFrom(:hasPart :Part))
)
`
  const owx = `<?xml version="1.0"?>
<Ontology xmlns="http://www.w3.org/2002/07/owl#" ontologyIRI="http://example.org/o">
    <Prefix name="" IRI="http://example.org/"/>
    <Prefix name="rdfs" IRI="http://www.w3.org/2000/01/rdf-schema#"/>
    <Declaration><Class abbreviatedIRI=":Widget"/></Declaration>
    <SubClassOf>
        <Annotation><AnnotationProperty abbreviatedIRI="rdfs:comment"/><Literal>why</Literal></Annotation>
        <Class abbreviatedIRI=":Widget"/>
        <ObjectSomeValuesFrom><ObjectProperty abbreviatedIRI=":hasPart"/><Class IRI="http://example.org/Part"/></ObjectSomeValuesFrom>
    </SubClassOf>
</Ontology>
`
  const prefixes = `${PREFIXES}@prefix owl: <http://www.w3.org/2002/07/owl#> .\n@prefix rdfs: <http://www.w3.org/2000/01/rdf-schema#> .\n`
  const ws = workspace(t, { ".git/HEAD": "", "prefixes.ttl": prefixes, "onto.ofn": ofn, "onto.owx": owx, "owlxml.owl": owx })
  const construct = (file) => query(ws, ["-e", "CONSTRUCT { ?s ?p ?o } WHERE { ?s ?p ?o }", file])
  const functional = construct("onto.ofn")
  assert.equal(functional.code, 0, functional.err)
  for (const file of ["onto.owx", "owlxml.owl"]) {
    const r = construct(file)
    assert.equal(r.code, 0, r.err)
    assert.equal(r.err, "", file)
    // The same triples, with the same blank-node labels in the same order.
    assert.equal(r.out, functional.out, file)
    assert.match(r.out, /\nex:o a owl:Ontology \.\n\nex:Widget a owl:Class ;\n {4}rdfs:subClassOf _:g0 \.\n/)
    const all = query(ws, ["-e", "SELECT (COUNT(*) AS ?n) WHERE { ?s ?p ?o }", "--format", "csv", file])
    assert.equal(all.out.replaceAll("\r\n", "\n"), "n\n11\n", all.err)
    const axiom = query(ws, ["-e", "ASK { [] a owl:Axiom ; owl:annotatedSource ex:Widget ; owl:annotatedProperty rdfs:subClassOf ; owl:annotatedTarget [ owl:onProperty ex:hasPart ; owl:someValuesFrom ex:Part ] ; rdfs:comment \"why\" }", file])
    assert.equal(axiom.out, "true\n", axiom.err)
  }
})
