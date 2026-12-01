# 0028: The language server: answers from what the compiler already knows

- Status: accepted (v0)
- Date: 2026-12-01

## Context

Decision 0012 chose one language server, `cairn lsp`, for every editor. Phase 3 milestone 4 builds it. The compiler already has a query database (decision 0014) that the command line and the playground use. What had to be decided is where the editor's answers come from, how the server is built without the libraries such servers usually lean on, and what goes in the first version.

## Options

| Option | Why not |
|---|---|
| **The checker records what each name means as it checks; a small module answers from that** | Chosen |
| A second pass that resolves names for the editor | Two sets of scoping rules that would drift apart: the editor would rename one thing while the compiler meant another |
| Resolve names from tokens and types alone, with no help from the checker | Can't tell a local from the top-level name it shadows |

For the protocol:

| Option | Why not |
|---|---|
| **Hand-written JSON and message framing, whole documents on each change** | Chosen |
| `tower-lsp` or `lsp-server` with `serde` | A few dozen dependencies for a compiler that has two, to parse messages whose shapes fit on a page |
| Incremental document changes | Saves sending a file that is a few kilobytes; costs an edit-applying layer where an off-by-one corrupts every answer after it |

## Decision

**`cairn lsp`** speaks the Language Server Protocol over standard input and output. An editor starts it and stops it.

**It answers from the query database**, the same one `cairn check` uses, keyed by the text the editor holds (not the file on disk). So an editor shows exactly the errors the command line prints, and each fix `cairn check` offers is a quick fix.

**The checker records, as it checks**, where every local is declared, how far it can be seen, and what each bare name means (a local, a member of the type the code is in, a function or a type). A module of the compiler, `ide.rs`, turns that, the syntax tree and the types of expressions into answers, in byte offsets. The server is a thin layer that turns offsets into an editor's lines and columns.

**What the first version does:**

- errors and warnings as you type, with quick fixes;
- hover: a declaration with its doc comment, or the type of an expression;
- go to definition and find references;
- rename, checked first: the new name has to be a name, and names the language itself looks for (`ToString`, `CompareTo`) can't be renamed;
- completion: members after a dot, otherwise what's in scope, the file's functions and types, and the language's words;
- the outline of the file;
- formatting, through `cairn fmt`'s formatter.

**A method that implements an interface's method is the same name as the interface's**: found together and renamed together.

**Positions are UTF-16**, the protocol's default and the one encoding every editor speaks.

**No dependencies were added.** The JSON reader and writer are about 350 lines in `crates/cairn/src/json.rs`.

## Why

- **One source of truth for names.** Rename is only safe if it means what the compiler means. Recording at the moment of resolution is the only way to be sure, and it costs a push onto a list.
- **`ide.rs` is in the compiler, not the server**, so the MCP server for coding agents (decision 0016, milestone 6) and the playground can ask the same questions.
- **Whole documents** make the server's idea of the text impossible to get wrong. The database already makes re-checking an unchanged text free.

## Consequences

- One file at a time, as the language is today: there are no modules yet (the database's design note says what changes when there are).
- Every request builds its answers from the whole file. For the sizes of file that exist this takes well under a millisecond; a cache per text belongs in the database when files grow.
- Tests rename every name in every runnable program of the corpus, one at a time, and check each result: a rename that misses a use or catches a stranger fails them.

## Open

- **From decision 0012, not in this version:** semantic highlighting, inlay hints for inferred types, and signature help while typing a call.
- **Types named inside a string's `{...}`** (a lambda's parameter type, say) aren't seen by rename, which looks for type names among the file's tokens.
- **Names bound by a pattern** are offered by completion to the end of the block they're in, which can be a little past where they stop being usable.
- **Renaming to a name that's already taken** isn't refused: the compiler reports the clash afterwards.
- **No real editor has been tried.** The server is tested by whole conversations in the protocol, and as a process over pipes. The editor packages (milestone 5) are where it meets them.
