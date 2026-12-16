// Tokenizes Turtle, TriG, N-Triples, N-Quads, SPARQL and OWL Functional
// syntax with the extension's TextMate grammars using the same engine VS Code uses (vscode-textmate +
// oniguruma) and checks the scopes. The TriG, N-Triples and N-Quads grammars
// include rules from Turtle's.
import { test } from "node:test"
import assert from "node:assert/strict"
import fs from "node:fs"
import { createRequire } from "node:module"
import vsctm from "vscode-textmate"
import oniguruma from "vscode-oniguruma"
import { documentSelector } from "../src/client.ts"

const require = createRequire(import.meta.url)
const wasm = fs.readFileSync(require.resolve("vscode-oniguruma/release/onig.wasm"))
await oniguruma.loadWASM(wasm.buffer.slice(wasm.byteOffset, wasm.byteOffset + wasm.byteLength))
const registry = new vsctm.Registry({
  onigLib: Promise.resolve({ createOnigScanner: (p) => new oniguruma.OnigScanner(p), createOnigString: (s) => new oniguruma.OnigString(s) }),
  loadGrammar: async (scope) => {
    const file = { "source.turtle": "turtle", "source.trig": "trig", "source.ntriples": "ntriples", "source.nquads": "nquads", "source.sparql": "sparql", "source.ofn": "ofn" }[scope]
    if (!file) return null
    const name = `${file}.tmLanguage.json`
    return vsctm.parseRawGrammar(fs.readFileSync(new URL(`../syntaxes/${name}`, import.meta.url), "utf8"), name)
  },
})
const grammar = await registry.loadGrammar("source.turtle")
const trig = await registry.loadGrammar("source.trig")
const ntriples = await registry.loadGrammar("source.ntriples")
const nquads = await registry.loadGrammar("source.nquads")
const sparql = await registry.loadGrammar("source.sparql")
const ofn = await registry.loadGrammar("source.ofn")

/** Map each token text on the given lines to its innermost scope. */
function scopes(src, g = grammar) {
  let state = vsctm.INITIAL
  const out = []
  for (const line of src.split("\n")) {
    const r = g.tokenizeLine(line, state)
    for (const t of r.tokens) {
      const text = line.slice(t.startIndex, t.endIndex)
      if (text.trim()) out.push([text, t.scopes.at(-1)])
    }
    state = r.ruleStack
  }
  return out
}
const scopeOf = (toks, text) => toks.find(([t]) => t === text)?.[1]

test("prefix directive", () => {
  const t = scopes("@prefix ex: <http://example.org/> .")
  assert.equal(scopeOf(t, "@prefix"), "keyword.other.directive.prefix.turtle")
  assert.equal(scopeOf(t, "ex"), "entity.name.namespace.turtle")
  assert.equal(scopeOf(t, "<http://example.org/>"), "markup.underline.link.iri.turtle")
})

test("triple with prefixed names, a, literal, langtag, datatype", () => {
  const t = scopes('ex:alice a foaf:Person ; foaf:name "Alice"@en ; ex:age "3"^^xsd:integer .')
  assert.equal(scopeOf(t, "a"), "keyword.other.rdf-type.turtle")
  assert.equal(scopeOf(t, "foaf"), "entity.name.namespace.turtle")
  assert.equal(scopeOf(t, "Person"), "entity.name.type.local-name.turtle")
  assert.equal(scopeOf(t, "@en"), "constant.language.language-tag.turtle")
  assert.equal(scopeOf(t, "^^"), "keyword.operator.datatype.turtle")
})

test("long strings span lines and hide what is inside", () => {
  const t = scopes('ex:s ex:p """first\nfoo:bar # not a comment\nend""" .')
  assert.equal(scopeOf(t, "foo:bar # not a comment"), "string.quoted.triple.double.turtle")
})

test("comments, numbers, booleans, blank nodes", () => {
  const t = scopes("_:b1 ex:n -1.5e3 , 42 , true . # done")
  assert.equal(scopeOf(t, "_:b1"), "variable.other.blank-node.turtle")
  assert.equal(scopeOf(t, "-1.5e3"), "constant.numeric.turtle")
  assert.equal(scopeOf(t, "42"), "constant.numeric.turtle")
  assert.equal(scopeOf(t, "true"), "constant.language.boolean.turtle")
  assert.equal(scopeOf(t, "# done"), "comment.line.number-sign.turtle")
})

test("RDF 1.2 tokens", () => {
  const t = scopes("ex:a ex:p ex:o ~ ex:r {| ex:src ex:s |} .\nex:x ex:y <<( ex:a ex:p ex:o )>> .")
  assert.equal(scopeOf(t, "~"), "keyword.operator.reifier.turtle")
  assert.equal(scopeOf(t, "{|"), "punctuation.section.annotation.turtle")
  assert.equal(scopeOf(t, "<<("), "punctuation.section.triple-term.turtle")
})

test("an IRI with a Unicode escape is one IRI, not a comment", () => {
  const iri = "<http://example.org/\\u0061#b>"
  for (const [g, src] of [
    [grammar, `${iri} <urn:p> "A" .`],
    [ntriples, `${iri} <urn:p> "A" .`],
    [sparql, `ASK { ${iri} <urn:p> "A" }`],
  ]) {
    const t = scopes(src, g)
    assert.ok(scopeOf(t, iri)?.startsWith("markup.underline.link.iri."), JSON.stringify(t))
    assert.ok(!t.some(([, scope]) => scope.startsWith("comment.")), JSON.stringify(t))
  }
})

// Each IRIREF of `src` (not in a string or a comment): its tokens with an
// IRI scope, and the IRIs that have another.
function iriScopes(src, g) {
  const IRIREF = /(?<!<)<(?:[^<>"{}|^`\\\x00-\x20]|\\u[0-9A-Fa-f]{4}|\\U[0-9A-Fa-f]{8})*>/g
  const wrong = []
  let state = vsctm.INITIAL
  for (const line of src.split(/\r?\n/)) {
    const r = g.tokenizeLine(line, state)
    state = r.ruleStack
    for (const m of line.matchAll(IRIREF)) {
      const [from, to] = [m.index, m.index + m[0].length]
      const toks = r.tokens.filter((t) => t.startIndex < to && t.endIndex > from)
      const first = toks[0].scopes.at(-1)
      if (/^(string|comment)\./.test(first) || toks[0].scopes.some((s) => s.startsWith("string."))) continue
      if (!toks.every((t) => t.scopes.at(-1).startsWith("markup.underline.link.iri.")) || toks[0].startIndex !== from || toks.at(-1).endIndex !== to) {
        wrong.push(`${m[0]}: ${toks.map((t) => t.scopes.at(-1)).join(" ")}`)
      }
    }
  }
  return wrong
}

// The files a W3C manifest lists as positive syntax or evaluation tests.
function positives(dir, types) {
  const manifest = fs.readFileSync(new URL("manifest.ttl", dir), "utf8")
  const re = new RegExp(`(?:${types})\\b[\\s\\S]*?mf:action\\s*<([^>]+)>`, "g")
  return [...manifest.matchAll(re)].map((m) => new URL(m[1], dir))
}

test("every IRIREF of the W3C Turtle and SPARQL positive syntax tests is one IRI", () => {
  const w3c = new URL("../../../tests/w3c/", import.meta.url)
  const suites = [
    [grammar, ["rdf-tests/rdf11/rdf-turtle/", "rdf-tests/rdf12/rdf-turtle/syntax/", "rdf-tests/rdf12/rdf-turtle/eval/"], "TestTurtlePositiveSyntax|TestTurtleEval"],
    [sparql, ["sparql-tests/sparql11/syntax-query/", "sparql-tests/sparql11/syntax-fed/", "sparql-tests/sparql12/syntax/", "sparql-tests/sparql12/syntax-triple-terms-positive/"], "PositiveSyntaxTest11|PositiveSyntaxTest"],
  ]
  let files = 0
  for (const [g, dirs, types] of suites) {
    for (const d of dirs) {
      const dir = new URL(d, w3c)
      if (!fs.existsSync(new URL("manifest.ttl", dir))) continue
      for (const file of positives(dir, types)) {
        if (!fs.existsSync(file)) continue
        files++
        const wrong = iriScopes(fs.readFileSync(file, "utf8"), g)
        assert.deepEqual(wrong, [], file.pathname)
      }
    }
  }
  assert.ok(files > 100, `${files} files`)
})

test("TriG: graph blocks, GRAPH, and Turtle inside", () => {
  const t = scopes('GRAPH ex:g {\n  ex:s a ex:B ; ex:p "x { y }"@en {| ex:src ex:s |} .\n}\nex:h { ex:a ex:p graph:x }', trig)
  assert.equal(scopeOf(t, "GRAPH"), "keyword.other.graph.trig")
  assert.equal(scopeOf(t, "{"), "punctuation.section.graph.trig")
  assert.equal(scopeOf(t, "}"), "punctuation.section.graph.trig")
  assert.equal(scopeOf(t, "a"), "keyword.other.rdf-type.turtle")
  assert.equal(scopeOf(t, "ex"), "entity.name.namespace.turtle")
  assert.equal(scopeOf(t, "{|"), "punctuation.section.annotation.turtle")
  assert.equal(scopeOf(t, "|}"), "punctuation.section.annotation.turtle")
  assert.equal(scopeOf(t, "@en"), "constant.language.language-tag.turtle")
  // Braces inside a string are string; `graph:` is a prefix, not the keyword.
  assert.ok(t.some(([text, scope]) => text.includes("x { y }") && scope.startsWith("string.")), JSON.stringify(t))
  assert.equal(scopeOf(t, "graph"), "entity.name.namespace.turtle")
})

test("TriG: directives and comments come from Turtle", () => {
  const t = scopes("@prefix ex: <http://example.org/> . # graphs follow\n{ ex:a ex:p 1 }", trig)
  assert.equal(scopeOf(t, "@prefix"), "keyword.other.directive.prefix.turtle")
  assert.equal(scopeOf(t, "# graphs follow"), "comment.line.number-sign.turtle")
  assert.equal(scopeOf(t, "1"), "constant.numeric.turtle")
})

test("N-Triples: IRIs, blank nodes, literals, triple terms", () => {
  const t = scopes('<http://e/s> <http://e/p> "v"@en-GB . # c\n_:b1 <http://e/p> "1"^^<http://www.w3.org/2001/XMLSchema#integer> .\n<http://e/s> <http://e/p> <<( _:b1 <http://e/p> "o" )>> .', ntriples)
  assert.equal(scopeOf(t, "<http://e/s>"), "markup.underline.link.iri.turtle")
  assert.equal(scopeOf(t, "_:b1"), "variable.other.blank-node.turtle")
  assert.equal(scopeOf(t, "@en-GB"), "constant.language.language-tag.turtle")
  assert.equal(scopeOf(t, "^^"), "keyword.operator.datatype.turtle")
  assert.equal(scopeOf(t, "# c"), "comment.line.number-sign.turtle")
  assert.equal(scopeOf(t, "<<("), "punctuation.section.triple-term.ntriples")
  assert.equal(scopeOf(t, ")>>"), "punctuation.section.triple-term.ntriples")
  assert.equal(scopeOf(t, "."), "punctuation.terminator.statement.ntriples")
})

test("N-Triples: Turtle-only syntax is not highlighted as such", () => {
  const t = scopes("ex:a a ex:B ;", ntriples)
  assert.equal(scopeOf(t, "a"), undefined)
  assert.equal(scopeOf(t, ";"), undefined)
})

test("N-Quads: a graph label after the object, and N-Triples tokens", () => {
  const t = scopes('<http://e/s> <http://e/p> "v"@en <http://e/g> . # c\n_:b1 <http://e/p> <<( _:b1 <http://e/p> "o" )>> _:g .', nquads)
  assert.equal(scopeOf(t, "<http://e/s>"), "markup.underline.link.iri.turtle")
  assert.equal(scopeOf(t, "<http://e/g>"), "markup.underline.link.iri.turtle")
  assert.equal(scopeOf(t, "_:g"), "variable.other.blank-node.turtle")
  assert.equal(scopeOf(t, "@en"), "constant.language.language-tag.turtle")
  assert.equal(scopeOf(t, "# c"), "comment.line.number-sign.turtle")
  assert.equal(scopeOf(t, "<<("), "punctuation.section.triple-term.nquads")
  assert.equal(scopeOf(t, "."), "punctuation.terminator.statement.nquads")
})

test("N-Quads: Turtle-only syntax is not highlighted as such", () => {
  const t = scopes("ex:a a ex:B ;", nquads)
  assert.equal(scopeOf(t, "a"), undefined)
  assert.equal(scopeOf(t, ";"), undefined)
})

test("SPARQL: prologue, keywords in any case, variables, prefixed names", () => {
  const t = scopes('PREFIX ex: <http://example.org/>\nselect ?name $alt WHERE {\n  ?s a ex:Person ; ex:name ?name .\n}', sparql)
  assert.equal(scopeOf(t, "PREFIX"), "keyword.other.prefix.sparql")
  assert.equal(scopeOf(t, "<http://example.org/>"), "markup.underline.link.iri.sparql")
  assert.equal(scopeOf(t, "select"), "keyword.control.sparql")
  assert.equal(scopeOf(t, "WHERE"), "keyword.control.sparql")
  assert.equal(scopeOf(t, "?name"), "variable.other.sparql")
  assert.equal(scopeOf(t, "$alt"), "variable.other.sparql")
  assert.equal(scopeOf(t, "a"), "keyword.other.rdf-type.sparql")
  assert.equal(scopeOf(t, "ex"), "entity.name.namespace.sparql")
  assert.equal(scopeOf(t, "Person"), "entity.name.type.local-name.sparql")
})

test("SPARQL: functions, literals, comments, operators", () => {
  const t = scopes('SELECT (COUNT(?x) AS ?n) WHERE { ?x ?p "v # not a comment"@en ; ?q 1.5e3 , true . FILTER(regex(str(?x), "a") && ?n >= 2) } # done', sparql)
  assert.equal(scopeOf(t, "COUNT"), "support.function.builtin.sparql")
  assert.equal(scopeOf(t, "regex"), "support.function.builtin.sparql")
  assert.equal(scopeOf(t, "str"), "support.function.builtin.sparql")
  assert.equal(scopeOf(t, "AS"), "keyword.control.sparql")
  assert.ok(t.some(([text, scope]) => text.includes("v # not a comment") && scope.startsWith("string.")), JSON.stringify(t))
  assert.equal(scopeOf(t, "@en"), "constant.language.language-tag.sparql")
  assert.equal(scopeOf(t, "1.5e3"), "constant.numeric.sparql")
  assert.equal(scopeOf(t, "true"), "constant.language.boolean.sparql")
  assert.equal(scopeOf(t, "&&"), "keyword.operator.sparql")
  assert.equal(scopeOf(t, "# done"), "comment.line.number-sign.sparql")
})

test("SPARQL: update keywords and long strings", () => {
  const t = scopes('INSERT DATA { <http://e/a> <http://e/p> """first\nSELECT ?x # inside\nend""" } ;\nDELETE WHERE { ?s ?p ?o }', sparql)
  assert.equal(scopeOf(t, "INSERT"), "keyword.control.sparql")
  assert.equal(scopeOf(t, "DATA"), "keyword.control.sparql")
  assert.equal(scopeOf(t, "SELECT ?x # inside"), "string.quoted.triple.double.sparql")
  assert.equal(scopeOf(t, "DELETE"), "keyword.control.sparql")
})

test("every contributed language has a grammar, and the client serves it", () => {
  const pkg = JSON.parse(fs.readFileSync(new URL("../package.json", import.meta.url), "utf8"))
  const served = documentSelector(["file"]).map((f) => f.language)
  const ids = pkg.contributes.languages.map((l) => l.id)
  assert.deepEqual(ids, ["turtle", "trig", "ntriples", "nquads", "sparql", "ofn"])
  for (const id of ids) {
    const g = pkg.contributes.grammars.find((x) => x.language === id)
    assert.ok(g && fs.existsSync(new URL(`../${g.path}`, import.meta.url)), `no grammar for ${id}`)
    assert.ok(served.includes(id), `documentSelector misses ${id}`)
  }
  assert.ok(pkg.activationEvents.some((e) => e.includes("trig") && e.includes("nt")))
  for (const ext of ["nq", "rq", "sparql", "ru"]) {
    assert.ok(pkg.activationEvents.some((e) => e.includes(ext)), `no activation for .${ext}`)
  }
  const exts = Object.fromEntries(pkg.contributes.languages.map((l) => [l.id, l.extensions]))
  assert.deepEqual(exts.nquads, [".nq"])
  assert.deepEqual(exts.sparql, [".rq", ".sparql", ".ru"])
})

test("OWL Functional syntax: keywords, prefix declarations, IRIs, literals, comments", () => {
  const src = [
    "Prefix(ex:=<http://example.org/#a>)",
    "# Class: ex:A",
    'SubClassOf(Annotation(rdfs:label "a \\"b\\" #c"@en) ex:A ObjectMinCardinality(2 ex:p _:x))',
    'DataPropertyAssertion(ex:dp ex:i "1"^^xsd:integer)',
  ].join("\n")
  const t = scopes(src, ofn)
  const at = (text) => t.find(([x]) => x === text)?.[1]
  assert.equal(at("Prefix"), "keyword.other.directive.prefix.ofn")
  assert.equal(at("<http://example.org/#a>"), "markup.underline.link.iri.ofn")
  assert.equal(at("# Class: ex:A"), "comment.line.number-sign.ofn")
  assert.equal(at("SubClassOf"), "keyword.other.construct.ofn")
  assert.equal(at("ObjectMinCardinality"), "keyword.other.construct.ofn")
  assert.equal(at("\\\""), "constant.character.escape.ofn")
  assert.equal(at("@en"), "constant.language.language-tag.ofn")
  assert.equal(at("2"), "constant.numeric.integer.ofn")
  assert.equal(at("_:x"), "variable.other.node-id.ofn")
  assert.equal(at("^^"), "keyword.operator.datatype.ofn")
  assert.equal(at("integer"), "entity.name.local.ofn")
  // The "#" in the string starts no comment.
  assert.ok(!t.some(([x, s]) => s.startsWith("comment") && x.includes("#c")), JSON.stringify(t))
})
