# Using Cairn in an editor

`cairn lsp` is the language server: errors with quick fixes as you type, hover, go to definition, find references, rename, completion, the outline and formatting. Highlighting comes from one of two grammars, TextMate or tree-sitter, depending on the editor.

The files for each editor, and how to install them, are in [`editors/`](../editors/README.md):

| Editor | Tested in the editor |
|---|---|
| VS Code (and Cursor, Windsurf, VSCodium) | Yes |
| Neovim | Yes |
| Emacs | Yes |
| Vim | Highlighting yes, the server settings no |
| Helix | Checked with `hx --health` |
| Zed, Sublime Text | No |
| JetBrains IDEs | No: instructions only |
| Visual Studio | No: highlighting only, no language server |

Nothing is on an editor's marketplace yet. Each release attaches the VS Code extension as a `.vsix` file.

## Any other editor

Point its LSP client at the command `cairn lsp` for files ending in `.crn`. The server talks over standard input and output; `cairn lsp --stdio` is accepted too, for clients that add it.

## What it doesn't do yet

Semantic highlighting, inlay hints and signature help. It works on one file at a time, as the language does until modules arrive.
