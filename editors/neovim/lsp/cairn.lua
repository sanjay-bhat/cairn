-- The Cairn language server, for Neovim 0.11 or later. With this directory on your
-- runtimepath, turn it on with:
--
--   vim.lsp.enable("cairn")
return {
  cmd = { "cairn", "lsp" },
  filetypes = { "cairn" },
  root_markers = { ".git" },
}
