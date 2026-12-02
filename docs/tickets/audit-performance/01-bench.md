# 01: Benchmarks that show each P2 defect

**What to build:** spec "Benchmark first". New `bench/perf.mjs` scenarios:
`big-rdfxml` (from `rdfXmlDoc` ~:996 at 2.4 MB; open and 20 keystrokes on
`>Class ${i}<`; rows `big-rdfxml-open`, `big-rdfxml-keystroke` gated),
`big-trig` (the `bigDoc` body inside one `ex:g { }`; keystrokes at
`"Person ${N/2+i}"`), `requests-100k` (`bigDoc(25000)`: 20
`semanticTokens/range` of 60 lines; `completion-100k` and `hover-100k` outside
strings; `embedded-completion-100k` inside one `sh:select`), rows
`typed-object-word` (40 more `@prefix` lines), `typed-jsonld-prefixed`,
`typed-jsonld-word` and `typed-sparql-word` in `typed-completion`, and
`lens-resolve` (1,000 `.rq` files, `codeLens` then 100 resolves; `-walk`
without and `-watched` with `didChangeWatchedFiles.dynamicRegistration`). New
`bench/web-track.mjs`: imports the pure `track` of `web/app/lsp-host.js`; a
100,000-line document, 200 edits on its last line, one Replace All of 10,000
changes; prints p50/max over n runs.

**Blocked by:** none. **Status:** ready-for-agent

Files: `bench/perf.mjs`, `bench/web-track.mjs` (new).

- [ ] `node bench/perf.mjs --list` names the new scenarios; each new scenario runs once against the current build (`--only <name>`, small sample, timing not judged) without a problem row.
- [ ] `node bench/web-track.mjs` runs.
- [ ] The scenarios' expectations (a problem row) fail when a scenario does not exercise what its name says (e.g. no tokens, no completion items, no lenses).
