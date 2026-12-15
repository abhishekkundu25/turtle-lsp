# 17: Neovim attaches and reads no modeline for every row, in any case

**What to build:** two findings in the plugin's own extension lists
(`plugin/turtle_lsp.lua`).

- `B2/T9/b2-T9-2`: `vim.filetype.add` (~:7-9) uses exact extension keys, so
  `file7.NQ` or `file9.OFN` gets no file type and no client. Register the
  rows the table reads in any case with Lua patterns (as `xml_patterns`,
  ~:72, already does for `.owl`, `.rdf` and `.owx`).
- `B2/T9/b2-T9-3`: the `BufReadPre` modeline exemption (~:16-22) lists nine
  lower-case suffixes and leaves out `.nt`, `.nq` and `.jsonld`: a literal
  `"see ex:Book"` raises E518 on open, and so does `@prefix ex:` in a
  `.OWL`. The exemption covers every served extension, with the same case
  rule as the detection. Both lists are built from one Lua table in the
  plugin, so they cannot differ.

**Blocked by:** 12 (the fixture, for the parity check). `plugin/turtle_lsp.lua`
is also edited by `audit-fix-05` (`start_xml` and its autocommands, ~:42-96):
this ticket edits ~:1-22 only. **Status:** todo. **Size:** S (about 25 lines).

Files: `plugin/turtle_lsp.lua` (~:1-22 only), `test/nvim/spec.lua` (the checks `test/nvim.test.mjs` runs in headless Neovim).

- [ ] Red first, `B2/T9/b2-T9-2`: `test/nvim/spec.lua`, a new `check("a file with an upper-case RDF extension gets its file type and a client", …)`, beside `check("a file in data/ and one in shapes/ share one client; the nested prefixes.ttl is not a root", …)`: `file7.NQ` and `file9.OFN` in a project with `.git`. Fails on `main` before the fix (`ft=`, no client). Repro: `sh $SP/audit3/repro/b2-T9/run.sh nvim`.
- [ ] Red first, `B2/T9/b2-T9-3`: `test/nvim/spec.lua`, `check("no served file reads a modeline", …)`: `data.nt` and `d.jsonld` with `"see ex:Book"`, and `file11.OWL` with `@prefix ex:` under `nofileignorecase`, open with no E518. Fails on `main` before the fix.
- [ ] Class test: `test/nvim/spec.lua` reads `data/file-kinds.json` (`vim.json.decode`) and, for each RDF, ontology and SPARQL row in lower, UPPER and Mixed case, opens a file of that name: `modeline` is off, and a client is attached when the row's case rule reads that name (`.ru` stays Ruby, as the plugin's comment says: the test names that one exception).
- [ ] A plain `.xml` and a plain `.json` buffer stay unattached and keep their modeline.
- [ ] `timeout 120 node --test --test-timeout=60000 test/nvim.test.mjs` (skips when `nvim` is absent; with `CI=true` it must run).
