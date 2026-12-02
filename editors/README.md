# Cairn in your editor

Every editor gets the same two things:

- **Highlighting**, from one of two grammars kept here: a TextMate grammar (`textmate/`) and a tree-sitter grammar (`tree-sitter-cairn/`).
- **Everything else** (errors with quick fixes, hover, go to definition, rename, completion, formatting) from `cairn lsp`, the language server, which is part of the `cairn` command. Install `cairn` first: <https://cairnlang.ing>.

| Editor | What's here | Tested |
|---|---|---|
| VS Code, Cursor, Windsurf, VSCodium | `vscode/`: an extension | Yes, in VS Code |
| Neovim | `neovim/`: file type, server settings, tree-sitter queries | Yes |
| Vim | `vim/`: file type, syntax, indentation | Highlighting and indentation yes; the language server settings, no |
| Emacs | `emacs/cairn-mode.el`: two modes and Eglot settings | Yes |
| Helix | `helix/`: `languages.toml` and queries | Checked with `hx --health` on every change; seen working (errors, hover, the fix) when it was recorded for the website |
| Zed | `zed/`: an extension | No (its Rust type-checks) |
| Sublime Text | `sublime/`: a syntax and LSP settings | No |
| JetBrains IDEs | `jetbrains/`: instructions | No |
| Visual Studio | `visual-studio/`: instructions, highlighting only | No |

"Tested" means run in the real editor by `test/` here, on every change. The untested ones are written from each editor's documentation: if one doesn't work, that's worth an issue.

Nothing is published to an editor's marketplace yet. Each release of Cairn attaches the VS Code extension as a `.vsix` file.

## VS Code (and Cursor, Windsurf, VSCodium)

Download `cairn-vscode-<version>.vsix` from the [latest release](https://github.com/sanjay-bhat/cairn/releases), then:

```bash
code --install-extension cairn-vscode-<version>.vsix
```

or **Extensions › ⋯ › Install from VSIX…**. If `cairn` isn't on your `PATH`, set **Cairn › Server: Path**.

## Neovim (0.11 or later)

Put `editors/neovim` on your runtimepath and turn the server on, in `init.lua`:

```lua
vim.opt.runtimepath:prepend("/path/to/cairn/editors/neovim")
vim.lsp.enable("cairn")
```

For tree-sitter highlighting, build the parser once into a `parser` directory on your runtimepath:

```bash
mkdir -p ~/.local/share/nvim/site/parser
cc -shared -fPIC -O2 -I editors/tree-sitter-cairn/src editors/tree-sitter-cairn/src/parser.c -o ~/.local/share/nvim/site/parser/cairn.so
```

Without the parser, add `editors/vim` to the runtimepath too and Vim's syntax file does the colours.

## Vim

Put `editors/vim` on your runtimepath, in your `vimrc`:

```vim
set runtimepath^=/path/to/cairn/editors/vim
```

That gives the file type, highlighting, and indentation that follows `cairn fmt`. For the language server, Vim needs a plugin. With [vim-lsp](https://github.com/prabirshrestha/vim-lsp) (untested):

```vim
autocmd User lsp_setup call lsp#register_server({
      \ 'name': 'cairn',
      \ 'cmd': ['cairn', 'lsp'],
      \ 'allowlist': ['cairn'],
      \ })
```

## Emacs (29 or later)

```elisp
(load "/path/to/cairn/editors/emacs/cairn-mode.el")
(add-hook 'cairn-mode-hook #'eglot-ensure)
```

Files ending in `.crn` open in `cairn-ts-mode` when Emacs has tree-sitter and the grammar, and in `cairn-mode` otherwise. For the grammar, build the parser into the `tree-sitter` directory of your Emacs directory (`~/.emacs.d`, or `~/.config/emacs`):

```bash
mkdir -p ~/.emacs.d/tree-sitter
cc -shared -fPIC -O2 -I editors/tree-sitter-cairn/src editors/tree-sitter-cairn/src/parser.c -o ~/.emacs.d/tree-sitter/libtree-sitter-cairn.so
```

(On a Mac, name it `libtree-sitter-cairn.dylib`.) The parser needs tree-sitter 0.25 or later in your Emacs; with an older one, `cairn-mode` is used.

## Helix (25.07 or later)

Add the contents of `editors/helix/languages.toml` to `~/.config/helix/languages.toml`, then copy the queries and build the parser where Helix looks for both:

```bash
mkdir -p ~/.config/helix/runtime/queries ~/.config/helix/runtime/grammars
cp -r editors/helix/queries/cairn ~/.config/helix/runtime/queries/
cc -shared -fPIC -O2 -I editors/tree-sitter-cairn/src editors/tree-sitter-cairn/src/parser.c -o ~/.config/helix/runtime/grammars/cairn.so
hx --health cairn
```

(`hx --grammar fetch` and `hx --grammar build` do the same from the repository, but for every language Helix knows unless your `config.toml` has `use-grammars = { only = ["cairn"] }`.)

## Zed (untested)

**Extensions › Install Dev Extension**, and choose `editors/zed`.

## Sublime Text (untested)

Copy `editors/sublime/Cairn.sublime-syntax` into your `Packages/User` folder. For the language server, install the [LSP](https://lsp.sublimetext.io) package and add the `cairn` client from `editors/sublime/LSP-cairn.sublime-settings` to its settings.

## JetBrains IDEs, and Visual Studio

See `jetbrains/README.md` and `visual-studio/README.md`: both use the TextMate grammar for highlighting, and neither has a packaged plugin yet.

## For people changing these

- The TextMate grammar and the tree-sitter queries are each kept in one place; `node build.mjs` writes the copies the packages need, and `node build.mjs --check` (CI) fails if one is stale.
- After changing `tree-sitter-cairn/grammar.js`, run `npx tree-sitter generate` there and commit `src/`.
- The recordings on the website are made by `editors/demo/`: `python3 editors/demo/record.py` runs Neovim, Helix, Emacs and Vim in an emulated terminal (it needs `pip install pyte`), and `node editors/demo/record-vscode.mjs` takes pictures of VS Code (it needs ffmpeg). They write to `site/editors/`; record again after changing how an editor looks.
- `npm test` runs the grammar tests; `node test/editors.test.mjs` runs Vim, Neovim, Helix and Emacs with no window; `npm test` in `vscode/` runs the extension inside VS Code.
