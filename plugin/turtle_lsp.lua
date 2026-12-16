-- The extensions turtle-lsp reads (the RDF, ontology and SPARQL rows of
-- data/file-kinds.json, which test/nvim/spec.lua checks), in any letter
-- case, with the file type each gets here. Neovim already knows .trig, .nt,
-- .rq and .sparql, in lower case. false keeps Neovim's own type: .ru stays
-- Ruby (Rack), and .owl and .rdf stay xml. A .jsonld file gets its own type,
-- so plain .json buffers stay unattached. A .ofn file is OWL Functional
-- syntax, which the server reads as RDF and edits only by completion and
-- rename. Neovim knows no .owx (OWL/XML): it is XML, as .owl is.
local served = {
  ttl = "turtle", turtle = "turtle", trig = "trig", nt = "ntriples", nq = "nquads", jsonld = "jsonld",
  ofn = "ofn", owx = "xml", rq = "sparql", sparql = "sparql", owl = false, rdf = false, ru = false,
}

-- "ttl" as "[tT][tT][lL]": in any letter case, also with 'nofileignorecase'
-- (Linux's default).
local function any_case(ext)
  return (ext:gsub("%a", function(c)
    return "[" .. c:lower() .. c:upper() .. "]"
  end))
end

-- "@prefix ex: <...>" and "PREFIX ex: <...>" look like a modeline (" ex:")
-- and raise E518 on open, and so can any literal or comment, in every syntax:
-- no served file reads modelines.
local extension, pattern, no_modeline = {}, {}, {}
for ext, filetype in pairs(served) do
  if filetype then
    extension[ext] = filetype
    -- After the extensions (a negative priority): a user's own file type
    -- for a lower-case name still wins.
    pattern[".*%." .. any_case(ext)] = { filetype, { priority = -1 } }
  end
  table.insert(no_modeline, "*." .. any_case(ext))
end
vim.filetype.add({ extension = extension, pattern = pattern })
vim.api.nvim_create_autocmd("BufReadPre", {
  group = vim.api.nvim_create_augroup("turtle_lsp_no_modeline", { clear = true }),
  pattern = no_modeline,
  callback = function()
    vim.opt_local.modeline = false
  end,
})

-- RDF/XML files (.owl, .rdf) keep Neovim's xml file type, OWL/XML files
-- (.owx) get it, and `filetypes` in lsp/turtle_lsp.lua names file types
-- exactly: naming xml there would attach the server to every XML file. So
-- the client starts on these files by name, when
-- vim.lsp.enable("turtle_lsp") is on, with its configuration and root (the
-- client of the project's Turtle files is reused). The server reads them by
-- their name and content; only completion and a rename edit them.
-- vim.lsp.enable's own FileType handler detaches the client from them (its
-- `filetypes` lacks xml) when a file type is set again or another server is
-- enabled after startup: the client comes back unless it is stopping, has exited or is
-- disabled (a detach by hand, vim.lsp.buf_detach_client, is undone too).
-- vim.lsp.enable("turtle_lsp") starts it for the ontology buffers already
-- open (see the end of this file).
local function xml(buf)
  local name = vim.api.nvim_buf_get_name(buf):lower()
  return name:match("%.owl$") or name:match("%.rdf$") or name:match("%.owx$")
end

-- Whether `buf`'s name has `client`'s root. With root markers that are not
-- a table (a configuration set to vim.NIL), the plugin does not know the
-- roots: every client keeps its buffers.
local function same_root(client, buf)
  local markers = vim.lsp.config.turtle_lsp.root_markers
  return type(markers) ~= "table" or client.root_dir == vim.fs.root(buf, markers)
end

-- Whether `buf` is an ontology buffer the client should serve now.
local function wanted(buf)
  local lsp = vim.lsp
  return lsp.is_enabled
    and lsp.is_enabled("turtle_lsp")
    and lsp.config.turtle_lsp
    and vim.api.nvim_buf_is_loaded(buf)
    and vim.bo[buf].buftype == ""
    and xml(buf)
end

local function start_xml(buf)
  if not wanted(buf) then
    return
  end
  local config = vim.deepcopy(vim.lsp.config.turtle_lsp)
  local name = vim.api.nvim_buf_get_name(buf)
  local function start(root)
    -- The root lookup can end after a disable, an unload or a rename: a
    -- renamed buffer is looked up again by its new name.
    if vim.api.nvim_buf_is_valid(buf) and vim.api.nvim_buf_get_name(buf) ~= name then
      return start_xml(buf)
    end
    if wanted(buf) then
      config.root_dir = root
      vim.lsp.start(config, { bufnr = buf, reuse_client = config.reuse_client })
    end
  end
  if type(config.root_dir) == "function" then
    config.root_dir(buf, function(root)
      vim.schedule(function()
        start(root)
      end)
    end)
  else
    start(config.root_dir)
  end
end

-- In any letter case, also with 'nofileignorecase' (Linux's default).
local xml_patterns = { "*.[oO][wW][lL]", "*.[rR][dD][fF]", "*.[oO][wW][xX]" }
local xml_group = vim.api.nvim_create_augroup("turtle_lsp_xml", { clear = true })
vim.api.nvim_create_autocmd({ "BufReadPost", "BufNewFile" }, {
  group = xml_group,
  pattern = xml_patterns,
  callback = function(args)
    start_xml(args.buf)
  end,
})
vim.api.nvim_create_autocmd("LspDetach", {
  group = xml_group,
  pattern = xml_patterns,
  callback = function(args)
    local client = vim.lsp.get_client_by_id(args.data.client_id)
    if not client or client.name ~= "turtle_lsp" or client:is_stopped() then
      return
    end
    vim.schedule(function()
      if not vim.api.nvim_buf_is_valid(args.buf) or client:is_stopped() then
        return
      end
      -- The root of its name unchanged: the same client again (no other
      -- client serves a buffer outside any project).
      if wanted(args.buf) and same_root(client, args.buf) then
        vim.lsp.buf_attach_client(args.buf, client.id)
      else
        start_xml(args.buf)
      end
    end)
  end,
})

-- Stops `client`, a client of no root, when it serves no buffer: once it has
-- started, so that the server exits when asked. A stop before that kills it,
-- which Neovim reports to the user on Windows (exit code 1); after 10 s it
-- is stopped all the same.
local function stop_idle(client, waited)
  if client:is_stopped() or next(client.attached_buffers) ~= nil then
    return
  end
  if not client.initialized and waited < 10000 then
    return vim.defer_fn(function()
      stop_idle(client, waited + 50)
    end, 50)
  end
  client:stop()
  -- A second stop before the server has exited (vim.lsp.enable(name, false)
  -- stops every client) would ask it to shut down again: it refuses, and
  -- Neovim kills it. This client is stopping already: only a forced stop
  -- (Neovim's, at exit) still acts.
  local stop = client.stop
  client.stop = function(self, force)
    if force == true then
      return stop(self, force)
    end
  end
end

-- A buffer whose name gets another root (:saveas, :file) leaves the client
-- of its old root and starts again, so that a rename never edits the old
-- project. A client of no root serves one buffer (lsp/turtle_lsp.lua): it
-- stops when that buffer leaves it.
local roots = vim.api.nvim_create_augroup("turtle_lsp_roots", { clear = true })
vim.api.nvim_create_autocmd("BufFilePost", {
  group = roots,
  callback = function(args)
    if not vim.lsp.is_enabled("turtle_lsp") then
      return
    end
    local moved = false
    -- A buffer the plugin does not serve has no client here: no root walk.
    for _, c in ipairs(vim.lsp.get_clients({ bufnr = args.buf, name = "turtle_lsp", _uninitialized = true })) do
      if not same_root(c, args.buf) then
        vim.lsp.buf_detach_client(args.buf, c.id)
        moved = true
      end
    end
    if moved then
      -- An ontology buffer starts again from LspDetach above.
      vim.api.nvim_exec_autocmds("FileType", { group = "nvim.lsp.enable", buffer = args.buf, modeline = false })
    end
  end,
})
vim.api.nvim_create_autocmd("LspDetach", {
  group = roots,
  callback = function(args)
    local client = vim.lsp.get_client_by_id(args.data.client_id)
    if not client or client.name ~= "turtle_lsp" or client.root_dir then
      return
    end
    -- After the detach, and after an ontology buffer's start again above.
    vim.schedule(function()
      stop_idle(client, 0)
    end)
  end,
})

-- vim.lsp.enable("turtle_lsp") gives no event: the ontology buffers open then
-- get their client here, after a client its FileType handler detached is
-- back (LspDetach above). Wrapped once, also when this file is sourced again.
if not vim.g.turtle_lsp_wraps_enable then
  vim.g.turtle_lsp_wraps_enable = true
  local enable = vim.lsp.enable
  vim.lsp.enable = function(...)
    enable(...)
    vim.schedule(function()
      for _, buf in ipairs(vim.api.nvim_list_bufs()) do
        start_xml(buf)
      end
    end)
  end
end

-- A reference lens's command (arguments: the document URI, the lens position
-- and the reference locations): the references go to the quickfix list.
vim.lsp.commands["turtle.showReferences"] = function(command, ctx)
  local locations = (command.arguments or {})[3] or {}
  local client = vim.lsp.get_client_by_id(ctx.client_id)
  local encoding = client and client.offset_encoding or "utf-16"
  vim.fn.setqflist({}, " ", {
    title = command.title or "References",
    items = vim.lsp.util.locations_to_items(locations, encoding),
  })
  vim.cmd("botright copen")
end
