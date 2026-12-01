# Using Cairn in an editor

`cairn lsp` is the language server: errors with quick fixes as you type, hover, go to definition, find references, rename, completion, the outline and formatting. Any editor that speaks the Language Server Protocol can use it; it needs `cairn` on your `PATH`.

Packages for each editor, with syntax highlighting, are Phase 3's next milestone ([decision 0012](decisions/0012-editor-support.md)). Until they exist, an editor has to be told about the server by hand. The two settings below are written from each editor's documentation and **haven't been tried yet**: if one doesn't work, that's worth an issue.

## Helix

In `~/.config/helix/languages.toml`:

```toml
[[language]]
name = "cairn"
scope = "source.cairn"
file-types = ["crn"]
comment-token = "//"
indent = { tab-width = 4, unit = "    " }
language-servers = ["cairn"]

[language-server.cairn]
command = "cairn"
args = ["lsp"]
```

## Neovim (0.11 or later)

In `init.lua`:

```lua
vim.filetype.add({ extension = { crn = "cairn" } })
vim.lsp.config("cairn", {
  cmd = { "cairn", "lsp" },
  filetypes = { "cairn" },
  root_markers = { ".git" },
})
vim.lsp.enable("cairn")
```

## Any other editor

Point its LSP client at the command `cairn lsp` for files ending in `.crn`. The server talks over standard input and output; `cairn lsp --stdio` is accepted too, for clients that add it.

## What it doesn't do yet

Semantic highlighting, inlay hints and signature help. It works on one file at a time, as the language does until modules arrive.
