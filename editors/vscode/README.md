# Cairn for VS Code

Language support for [Cairn](https://cairnlang.ing), in VS Code and the editors built on it (Cursor, Windsurf, VSCodium).

- Syntax highlighting.
- Errors and warnings as you type, with the compiler's quick fixes.
- Hover, go to definition, find references and rename.
- Completion, the outline, and formatting with `cairn fmt`'s formatter.

Everything but the highlighting comes from `cairn lsp`, so the `cairn` command has to be installed: see [cairnlang.ing](https://cairnlang.ing/#try). If it isn't on your `PATH`, set **Cairn › Server: Path** (`cairn.server.path`) to where it is.

**Cairn: Restart the language server** starts it again, for after you update `cairn`.
