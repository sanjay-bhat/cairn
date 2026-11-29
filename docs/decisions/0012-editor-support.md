# 0012: Editor support through one language server and two grammars

- Status: accepted
- Date: 2026-11-28

## Context

Cairn should work well in every major editor and IDE. Writing a separate plugin with its own analysis for each one is impossible for a small team. Two shared standards make it possible:

- **The Language Server Protocol (LSP):** one server gives errors, fixes, hover types, completion and navigation to any editor with an LSP client.
- **Syntax grammars:** editors highlight code with either TextMate grammars or tree-sitter grammars, and most support at least one of the two.

## Decision

Cairn ships three shared pieces, and thin per-editor packages that wire them up.

| Piece | What it is | Used by |
|---|---|---|
| **`cairn lsp`** | A language server built into the CLI, talking LSP over standard input and output. It reuses the incremental compiler, so it gives the same errors as `cairn check`. | Every editor below |
| **TextMate grammar** (`cairn.tmLanguage.json`) | Regex-based highlighting | VS Code, Visual Studio, JetBrains IDEs, Sublime Text, GitHub, the docs site |
| **tree-sitter grammar** (`tree-sitter-cairn`) | A real incremental parser for highlighting, folding and selection | Neovim, Helix, Zed, Emacs, GitHub code navigation |

### Language server features

Errors and warnings with quick fixes (every `cairn check` fix becomes a code action), hover with types and doc comments, completion, go to definition, find references, rename, document outline, formatting through `cairn fmt`, semantic highlighting, and inlay hints for inferred types.

### Per-editor packages

| Editor | Package | Highlighting | Language features |
|---|---|---|---|
| VS Code, Cursor, Windsurf, VSCodium | Extension on the VS Code Marketplace and Open VSX | TextMate | LSP |
| JetBrains: IntelliJ IDEA, Rider, WebStorm, CLion, RustRover | Plugin on JetBrains Marketplace, using the LSP4IJ library so it also works in Community editions | TextMate | LSP |
| Visual Studio 2022+ | Extension on the Visual Studio Marketplace | TextMate | LSP |
| Neovim | Entries in `nvim-lspconfig` and `nvim-treesitter` | tree-sitter | Built-in LSP |
| Vim | Settings for `vim-lsp` or `coc.nvim` | TextMate-style syntax file | LSP |
| Emacs 29+ | `cairn-ts-mode` package with Eglot settings | tree-sitter | Eglot (built in) |
| Helix | Entry in Helix's `languages.toml` | tree-sitter | Built-in LSP |
| Zed | Zed extension | tree-sitter | LSP |
| Sublime Text | Package Control package | TextMate | LSP package |

The language server and grammars live in this repository. Editor packages live in `editors/<name>/` and are published from release builds.

## When

Roadmap Phase 3, in this order:

1. **Grammars and the VS Code extension** with highlighting. This can start once the syntax is stable, which it is after Phase 1 milestone 1.
2. **`cairn lsp`**, once the type checker (Phase 1 milestone 2) and the incremental compiler (milestone 4) exist.
3. **The remaining editor packages.**

Phase 3 is done when all nine editors above show highlighting, errors with fixes, and hover types for the example programs.

## Consequences

- One analysis engine: an error fixed in the compiler is fixed in every editor.
- GitHub highlights `.crn` files as C# until GitHub's Linguist adds Cairn, which needs the TextMate grammar and enough public usage (decision 0009).
- Every new syntax feature must update both grammars. CI will parse the example programs with the tree-sitter grammar to catch drift.
