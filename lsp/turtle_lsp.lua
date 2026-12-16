-- turtle-lsp for Neovim 0.11+: enable it with vim.lsp.enable("turtle_lsp").
-- The server is the one build.lua put in this plugin's bin/, or else
-- turtle-lsp on PATH (installed by hand or by Mason).
local root = vim.fn.fnamemodify(debug.getinfo(1, "S").source:sub(2), ":p:h:h")
local bundled = root .. "/bin/turtle-lsp" .. (vim.fn.has("win32") == 1 and ".exe" or "")

-- Buffers with no root whose client is being started (see root_dir).
local starting = {}

---@type vim.lsp.Config
return {
  cmd = { vim.fn.executable(bundled) == 1 and bundled or "turtle-lsp" },
  filetypes = { "turtle", "trig", "ntriples", "nquads", "jsonld", "sparql", "ofn" },
  -- In priority order: the nearest turtle-lsp.json, else the repository
  -- root, else the nearest prefixes.ttl. A prefixes.ttl in a subfolder is
  -- part of the project, not a project of its own.
  root_markers = { "turtle-lsp.json", ".git", "prefixes.ttl" },
  -- A buffer in a project shares the project's client. A buffer outside any
  -- project gets a client of its own, so that a rename in it never edits
  -- another such file; a file type set again (twice in one tick, too) starts
  -- no second one.
  root_dir = function(buf, on_dir)
    local markers = vim.lsp.config.turtle_lsp.root_markers
    local dir = type(markers) == "table" and vim.fs.root(buf, markers) or nil
    if dir then
      return on_dir(dir)
    end
    local live = vim.tbl_filter(function(c)
      return not c:is_stopped()
    end, vim.lsp.get_clients({ bufnr = buf, name = "turtle_lsp", _uninitialized = true }))
    if starting[buf] or #live > 0 then
      return
    end
    starting[buf] = true
    on_dir(nil)
    -- Runs after the start that on_dir scheduled: the client is attached then.
    vim.schedule(function()
      starting[buf] = nil
    end)
  end,
  -- Only a client of the same root, never one of no root.
  reuse_client = function(client, config)
    return client.name == config.name
      and not client:is_stopped()
      and config.root_dir ~= nil
      and client.root_dir == config.root_dir
  end,
}
