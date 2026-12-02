# 0029: Editor packages: two grammars, thin packages, and saying which were run

- Status: accepted (v0)
- Date: 2026-12-01

## Context

Decision 0012 set the shape of editor support: one language server, two grammars (TextMate and tree-sitter), and a thin package per editor for nine editors. The language server exists (decision 0028). Phase 3 milestone 5 builds the rest. What was left to decide is where these live, how the copies each package needs are kept from drifting, how any of it is tested, and what to do about editors that can't be run where the work is done.

## Decision

**Everything is in `editors/`** in the main repository, not in repositories of their own: the grammars change with the language, and one pull request can then change the parser, both grammars and the tests together. Editors that fetch a grammar from a git repository (Helix, Zed) are pointed at the subdirectory.

**Two grammars, each kept in one place.**

- `editors/textmate/cairn.tmLanguage.json`, for VS Code, JetBrains, Visual Studio and Sublime Text.
- `editors/tree-sitter-cairn/`, a real parser for Neovim, Helix, Emacs and Zed. Its generated parser (`src/parser.c`) is committed, as tree-sitter grammars do, so an editor can build it with a C compiler and nothing else.

`editors/build.mjs` writes the copies the packages need (the TextMate grammar into the VS Code extension; the highlight queries with Helix's and Zed's names for the colours), and CI fails if a copy is stale.

**Packages are thin.** Each says which files are Cairn, how to colour them, and how to start `cairn lsp`. None contains any analysis of its own.

**Tested means run in the editor.** The tests start the real editor, with no window and with settings of its own, open a Cairn file and ask the editor what it shows:

| Editor | What the test checks |
|---|---|
| VS Code | The extension inside VS Code: the error, its quick fix applied, hover, definition, references, outline, completion, rename, formatting |
| Neovim | File type, tree-sitter highlighting with the built parser, and through the server: the error, hover, the fix applied, definition |
| Emacs | Both modes' highlighting; indentation, by indenting every formatted program in the repository and finding nothing changed; and through Eglot: the error and hover |
| Vim | File type, settings, what each word is highlighted as, and indentation, checked the same way |
| Helix | `hx --health`: it finds the server and the parser and accepts the queries |

The grammars are tested on their own as well: the TextMate grammar with the engine VS Code uses, and the tree-sitter grammar by parsing every program in the repository that compiles, with no errors allowed.

**The website shows recordings of the editors, and they are recordings.** `editors/demo/` starts each editor for real, sends it the keys a person would press, and saves what it draws: for VS Code, pictures of its window taken through its own debugging interface; for Neovim, Helix, Emacs and Vim, the characters and colours they wrote to a terminal the script emulates. Nothing in a frame is drawn by hand. Each shows the same small program: the compiler's error arriving, a hover, and the quick fix applied (Vim, which has no language server of its own, shows colours and indentation).

**The ones that couldn't be run are marked untested, in the files themselves and in the table people read first** (`editors/README.md`): Zed and Sublime Text have packages written from their documentation; JetBrains IDEs have instructions (a TextMate bundle and LSP4IJ, no code); Visual Studio has highlighting only.

**Nothing is published to a marketplace yet.** Each release attaches the VS Code extension as a `.vsix` file. Publishing needs accounts that are the maintainer's to create.

## Why

- **One repository** is the only way a change to the language and its grammars can be reviewed and tested as one change, while the language is still moving.
- **A recording of the real editor** is the only picture that can't flatter. Making them found two things: Helix does draw the file and apply fixes (its health report alone didn't show that), and Emacs was showing hovers as raw Markdown, because the server sent Markdown to an editor that had asked for plain text. The server now sends what the editor asks for.
- **Running the editor** is the only test that means anything for a package whose whole job is to be loaded by that editor. It caught real mistakes here that reading wouldn't have: a face Emacs has no variable for, a raw string Vim lost track of.
- **Saying what wasn't run** costs a line and saves someone an afternoon. The milestone asked for nine editors; five are verified, and the rest are honest drafts.

## Consequences

- **The milestone's "done when" is met for five editors, not nine.** VS Code, Neovim and Emacs show highlighting, errors with fixes and hover. Vim shows highlighting; its server settings are for a plugin that wasn't installed. Helix was checked by its own health report, not seen drawing.
- **Visual Studio has no language server**, which decision 0012 promised: that needs a compiled extension built on Windows.
- **JetBrains has no plugin**, only instructions: that needs a Kotlin plugin built with Gradle.
- The repository gains a 2.3 MB generated file (`src/parser.c`), marked as generated so it doesn't count as the project's language.
- CI gains an `editors` job that installs four editors and runs VS Code under a virtual display.
- **Indentation in Vim and Emacs follows `cairn fmt`**: the same two rules (one level per line of open brackets, one for a line that carries a statement on), written once for each editor.
- The tree-sitter parser is generated for tree-sitter 0.25 (it uses that version's reserved words, so a keyword is never read as a name). Neovim 0.11, Helix 25.07 and an Emacs built against tree-sitter 0.25 load it; an older Emacs falls back to `cairn-mode`.
- Helix needs version 25.07 or later: from that version a later highlight rule wins over an earlier one, as in tree-sitter's own tools and Neovim, and the queries are written that way.

## Open

- **Publishing**: the VS Code Marketplace and Open VSX, Zed's extension registry, Package Control, `nvim-treesitter`'s and Helix's lists of languages.
- **A JetBrains plugin and a Visual Studio extension**, each needing its own toolchain.
- **Zed and Sublime Text** need someone to run them.
- **Indentation, folding and text objects** from the tree-sitter grammar (only highlighting has queries so far).
- **`cairn-ts-mode` in Emacs** highlights; it doesn't yet indent from the tree (it uses `cairn-mode`'s indentation).
- **The spec's table of operator precedence** (`spec/01-syntax.md`) disagrees with the compiler's parser about `is` and ranges; the grammar follows the parser. One of the two needs correcting.
