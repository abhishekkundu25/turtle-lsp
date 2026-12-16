# 08: In Neovim, a buffer's client is the client of the buffer's project

**What to build:** two findings where a Neovim buffer is attached to a
server whose workspace is not the buffer's.

- `B2/T9/b2-T9-17` (high): the root is chosen when a buffer is read or
  created (`plugin/turtle_lsp.lua` ~:42-96 for XML ontologies; Neovim's own
  enable handler for the other file types). `:saveas` into another project
  keeps the client and its root: a rename then edits files of the old
  project and misses the new one. Add a `BufFilePost` autocommand: when the
  root of the buffer's new name differs from the `root_dir` of its
  `turtle_lsp` client, detach that client and start again for the new root
  (for XML buffers through `start_xml`; for the others by firing Neovim's
  own `FileType` handler of the `nvim.lsp.enable` group for that buffer).
- `B2/T9/b2-T9-1`: the returned config (`lsp/turtle_lsp.lua` ~:8-15) has no
  reuse rule, and Neovim's default treats two buffers with no workspace
  folder as one workspace. Two unrelated files opened outside any project
  share one server, which treats its open documents as one workspace: a
  rename in one folder edits the other.

  **Decision D6(a)** (ROOT-CAUSE-PLAN.md section 6, not yet approved).
  Recommended: per-buffer isolation. A buffer with no root never shares a
  client. Grounding found a cost the plan does not name: `reuse_client`
  gets no buffer number, so "never reuse without a root" alone starts one
  more server each time `FileType` fires again for the same buffer. The
  config therefore gets a `root_dir` function: with a root it calls
  `on_dir(root)`; with none it calls `on_dir(nil)` only when the buffer has
  no live `turtle_lsp` client; and `reuse_client` is true only for an equal,
  non-nil root. If the maintainer chooses the other answer (the file's
  parent folder is the root), the function calls
  `on_dir(root or parent folder)`, no reuse rule is needed, the server
  indexes that folder within its scan limits, and the first test below
  expects one client per folder, not per buffer. If `on_dir(nil)` starts no
  client on one of the two Neovim versions CI runs (0.11.7, 0.12.6), the
  ticket takes the parent-folder answer and records it as a departure.

Both use one helper, "the root of this buffer's name".

**Blocked by:** none. `plugin/turtle_lsp.lua` is also edited by
`audit-fix-03` (the extension lists, ~:1-22); this ticket adds code after
~:96. **Status:** done. **Size:** S (about 40 lines).

Files: `lsp/turtle_lsp.lua` (~:8-15), `plugin/turtle_lsp.lua` (new code after ~:96, and the root helper), `test/nvim/spec.lua`.

- [ ] Red first, `B2/T9/b2-T9-17`: `test/nvim/spec.lua` (headless Neovim, the real server), `check("a buffer saved into another project gets that project's client", …)`, beside `check("a file in data/ and one in shapes/ share one client; the nested prefixes.ttl is not a root", …)`: two temp folders with `.git`; `:saveas` from `a/` into `b/`; the buffer's client has `root_dir` `b/`, and a rename edits `b/second.ttl` and no file of `a/`. For a `.ttl` and for a `.owl`. Fails on `main` before the fix (`root=…/a`). Repro: `CASES=saveas sh $SP/audit3/repro/b2-T9/run.sh nvim`.
- [ ] Red first, `B2/T9/b2-T9-1`: `test/nvim/spec.lua`, `check("two files outside any project do not share a workspace", …)`: `alpha/a.ttl` and `beta/b.ttl` in temp folders with no marker; a rename from `beta/b.ttl` returns edits for that file only. Fails on `main` before the fix (one client, both files edited). Repro: `sh $SP/audit3/repro/b2-T9/run.sh nvim`.
- [ ] `check("a file type set again does not start a second server for a buffer", …)`: `doautoall nvim.lsp.enable FileType` twice on a rootless buffer leaves one client for it.
- [ ] The existing checks on shared clients inside one project stay green.
- [ ] The class test for both is in ticket 09.
- [ ] `timeout 120 node --test --test-timeout=60000 test/nvim.test.mjs`, on Neovim 0.12.6 and 0.11.7 (CI runs both on Linux).
