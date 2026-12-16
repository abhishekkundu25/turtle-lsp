# 09: An XML ontology buffer follows `vim.lsp.enable` like any other buffer

**What to build:** `filetypes` cannot name `xml` (every XML file would get
the server), so the plugin starts the client for `.owl`, `.rdf` and `.owx`
buffers itself (`start_xml`, `plugin/turtle_lsp.lua` ~:42-70, and its
autocommands, ~:75-96). That copy of Neovim's enable logic misses two
cases.

- `B2/T9/b2-T9-7`: `vim.lsp.enable("turtle_lsp")` re-fires only its own
  `FileType` autocommands, and the plugin's XML path listens only to reads,
  creation and detach. An ontology buffer that is open when the server is
  disabled and enabled again has no client until `:edit`; the plugin's
  comment (~:35-36) documents it as a limit. **Open choice 05-B (not one of
  D1 to D8):** Neovim gives a plugin no event for "enabled". Recommended:
  the plugin wraps `vim.lsp.enable`: after the original call, when
  `turtle_lsp` is enabled, it runs `start_xml` for each loaded buffer (the
  file-name guard stays, so a plain XML file stays unattached). The smaller
  option scans on `LspAttach` of `turtle_lsp`; it misses the case with no
  Turtle buffer open and is not recommended. A design with `xml` in
  `filetypes` and the guard in a `root_dir` function would delete
  `start_xml`, but a user who sets `root_dir` would lose the guard; it is a
  follow-up to try, not this ticket.
- `B2/T9/b2-T9-8`: `start_xml` checks "enabled, loaded, a normal buffer,
  an ontology name" (~:44-49) only before an asynchronous `root_dir` lookup
  (~:59-64). When the server is disabled, or the buffer renamed, while the
  lookup runs, the callback starts a client all the same. The guard becomes
  one local function, called again in the callback just before
  `vim.lsp.start`, with a check that the buffer still has the name the
  lookup was made for.

**Blocked by:** 08 (lock: `plugin/turtle_lsp.lua`; 08's `BufFilePost`
handler calls `start_xml`). **Status:** todo. **Size:** S (about 30 lines).

Files: `plugin/turtle_lsp.lua` (~:35-70, and the wrapper after ~:96), `test/nvim/spec.lua`.

- [ ] Red first, `B2/T9/b2-T9-7`: `test/nvim/spec.lua`, `check("an ontology buffer open across disable and enable gets its client back", …)`, beside `check("a .owl buffer's client comes back after vim.lsp.enable's FileType handler detaches it", …)`: `vim.lsp.enable("turtle_lsp", false)`, wait for the stop, enable again: the `.owl` buffer has a client; a plain `.xml` buffer has none. Fails on `main` before the fix (`clients=0`). Repro: `CASES=lifecycle sh $SP/audit3/repro/b2-T9/run.sh nvim`.
- [ ] Red first, `B2/T9/b2-T9-8`: `test/nvim/spec.lua`, `check("a root lookup that ends after the server was disabled starts nothing", …)`, beside `check("a .owl buffer's client that exits or is stopped does not come back", …)`: a `root_dir` function that answers after 200 ms (the config is restored after the check); open a `.owl`, disable, wait: no client. Fails on `main` before the fix (`clients=1`).
- [ ] Class test (for 08 and 09): `test/nvim/spec.lua`, `check("after any sequence of buffer and server events, each served buffer has the one client of its project", …)`: a fixed table of sequences over open, `:saveas`, disable, enable, `:bdelete`, a delayed root and a client stopped by hand, for a `.ttl`, a `.owl` and a rootless file. After each sequence: a served, loaded buffer has exactly one `turtle_lsp` client while the server is enabled and none while it is disabled; the client's root is the root of the buffer's name; no client is left with no buffer.
- [ ] `timeout 120 node --test --test-timeout=60000 test/nvim.test.mjs`, on Neovim 0.12.6 and 0.11.7; `test/harness.test.mjs` ("nvim.test.mjs passes when nvim reports every check and exits 0") stays green.
