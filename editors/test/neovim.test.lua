-- Tests Cairn's Neovim files in a real Neovim, with no window (run by test/editors.test.mjs):
-- the file type, tree-sitter highlighting with the built parser, and the language server.
local dir, cairn = os.getenv("CAIRN_TEST_DIR"), os.getenv("CAIRN")
local failures = {}
local function check(ok, what)
  if not ok then table.insert(failures, what) end
end

vim.cmd("filetype plugin on")
vim.cmd("edit " .. vim.fn.fnameescape(dir .. "/main.crn"))
check(vim.bo.filetype == "cairn", "a .crn file has filetype " .. vim.bo.filetype)
check(vim.bo.shiftwidth == 4 and vim.bo.commentstring == "// %s", "the settings for Cairn files were not applied")

-- Highlighting: what tree-sitter calls the word at a place.
local lines = vim.api.nvim_buf_get_lines(0, 0, -1, false)
local function captures(needle, into)
  for row, line in ipairs(lines) do
    local col = line:find(needle, 1, true)
    if col then
      local names = {}
      for _, c in ipairs(vim.treesitter.get_captures_at_pos(0, row - 1, col - 1 + (into or 0))) do
        names[c.capture] = true
      end
      return names
    end
  end
  return {}
end
check(vim.treesitter.highlighter.active[vim.api.nvim_get_current_buf()] ~= nil, "tree-sitter highlighting didn't start")
-- With no window nothing is drawn, so nothing has been parsed yet: do it now.
local parsed, tree = pcall(function() return vim.treesitter.get_parser(0, "cairn"):parse(true)[1] end)
check(parsed and tree and not tree:root():has_error(), "the program didn't parse cleanly")
for _, want in ipairs({
  { "record", "keyword" }, { "Cell", "type" }, { "Double(int", "function" }, { "Twice the", "comment.documentation" },
  { "null", "variable" }, { "return", "keyword" }, { "Console", "module" }, { "Print", "function.method" },
  { "total}", "variable" }, { "sum ", "string", 1 }, { "2;", "number" },
}) do
  check(captures(want[1], want[3])[want[2]], "`" .. want[1] .. "` isn't highlighted as " .. want[2])
end

-- The language server.
vim.lsp.config("cairn", { cmd = { cairn, "lsp" } })
vim.lsp.enable("cairn")
vim.cmd("doautocmd FileType")
local got = vim.wait(15000, function() return #vim.diagnostic.get(0) > 0 end, 50)
check(got, "no errors arrived from the language server")
if got then
  local d = vim.diagnostic.get(0)[1]
  check(d.code == "C0113" and d.source == "cairn", "the error is " .. tostring(d.code))
  check(d.lnum == 6, "the error is on line " .. (d.lnum + 1))
  local client = vim.lsp.get_clients({ bufnr = 0 })[1]
  local function request(method, params)
    local r = client:request_sync(method, params, 5000, 0)
    return r and r.result
  end
  local doc = { uri = vim.uri_from_bufnr(0) }
  local hover = request("textDocument/hover", { textDocument = doc, position = { line = 9, character = 12 } })
  check(hover and hover.contents.value:find("int Double(int n)", 1, true) and hover.contents.value:find("Twice the number", 1, true), "hover on a function")
  local range = { start = { line = d.lnum, character = d.col }, ["end"] = { line = d.end_lnum, character = d.end_col } }
  local actions = request("textDocument/codeAction", { textDocument = doc, range = range, context = { diagnostics = {} } })
  check(actions and actions[1] and actions[1].title == "Use `None`", "the quick fix")
  if actions and actions[1] then
    vim.lsp.util.apply_workspace_edit(actions[1].edit, client.offset_encoding)
    check(vim.api.nvim_buf_get_lines(0, 6, 7, false)[1] == "    return None;", "applying the fix")
    check(vim.wait(15000, function() return #vim.diagnostic.get(0) == 0 end, 50), "the error stayed after the fix")
  end
  local def = request("textDocument/definition", { textDocument = doc, position = { line = 9, character = 12 } })
  check(def and def.range.start.line == 3, "go to definition")
end

if #failures == 0 then
  io.stdout:write("neovim: the files work in Neovim " .. tostring(vim.version()) .. ".\n")
  vim.cmd("qall!")
else
  io.stdout:write("neovim: FAILED\n  " .. table.concat(failures, "\n  ") .. "\n")
  vim.cmd("cquit!")
end
