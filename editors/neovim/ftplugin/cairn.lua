-- Settings for Cairn files: comments, the four-space indent `cairn fmt` uses, and
-- tree-sitter highlighting when the parser is installed.
vim.bo.commentstring = "// %s"
vim.bo.comments = ":///,://,s1:/*,mb:*,ex:*/"
vim.bo.expandtab = true
vim.bo.shiftwidth = 4
vim.bo.softtabstop = 4
vim.bo.tabstop = 4

-- The parser is a file called `cairn.so` in a `parser` directory on the runtimepath (see
-- editors/README.md for how to build it). Without it, Vim's syntax file does the colours.
if pcall(vim.treesitter.language.add, "cairn") then
  pcall(vim.treesitter.start, 0, "cairn")
end

-- Changing the file type puts these back, and stops the parser.
vim.b.undo_ftplugin = (vim.b.undo_ftplugin and (vim.b.undo_ftplugin .. " | ") or "")
  .. "setlocal commentstring< comments< expandtab< shiftwidth< softtabstop< tabstop< | lua pcall(vim.treesitter.stop, 0)"
