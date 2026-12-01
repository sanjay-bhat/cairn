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
- rename, which checks its own work (below);
- completion: members after a dot, otherwise what's in scope, the file's functions and types, and the language's words;
- the outline of the file;
- formatting, through `cairn fmt`'s formatter.

**A member that implements an interface's is the same name as the interface's**, and as every other member that implements it: found together and renamed together, across however many interfaces ask for it.

**A rename is only handed to the editor if the renamed program means what it did.** The server makes the change on a copy, checks the copy, and compares: no new errors, and every name in it has to be the same thing it was before. A rename that would make another name mean something else (a parameter renamed to a name it's used beside, a binding renamed to a case's name) is refused with the reason. So is one:

- to something that isn't a name, or is one the language looks for (`ToString`, `Equals`, `GetHashCode`, `CompareTo`, `Main`);
- of one of those names;
- in a file with syntax errors, where part of the code isn't in the tree and a use in it would be missed.

A function or type renamed in the code is renamed in the examples of doc comments too, since `cairn test` runs them.

**The checker says what a pattern and an argument's label mean**, as it does for bare names: which enum's case a pattern names is decided by the type being matched (never by the name alone: `None` may be an Option's), and a label is a use of the parameter or field it fills.

**A bug in the compiler doesn't end the server**: the request is answered with an error and the next one is taken.

**Positions are UTF-16**, the protocol's default and the one encoding every editor speaks.

**No dependencies were added.** The JSON reader and writer are about 350 lines in `crates/cairn/src/json.rs`.

## Why

- **One source of truth for names.** Rename is only safe if it means what the compiler means. Recording at the moment of resolution is the only way to be sure, and it costs a push onto a list.
- **`ide.rs` is in the compiler, not the server**, so the MCP server for coding agents (decision 0016, milestone 6) and the playground can ask the same questions.
- **Whole documents** make the server's idea of the text impossible to get wrong. The database already makes re-checking an unchanged text free.

## Consequences

- One file at a time, as the language is today: there are no modules yet (the database's design note says what changes when there are).
- Every request builds its answers from the whole file. That is under a millisecond for the examples (0.9 ms for the 130-line JSON parser), about 70 ms at 5,000 lines and half a second at 19,000, which is more than checking the file takes. A cache per text belongs in the database before files get that large.
- A rename costs a second check of the file. It's the one request that changes code, so it's the one worth being sure of.
- Tests rename every name in every runnable program of the corpus, one at a time, and check that each result compiles; the shapes the first review found broken (cases that share a name, labels, members through two interfaces, renames that would change another name's meaning) each have a test of their own.

## Open

- **From decision 0012, not in this version:** semantic highlighting, inlay hints for inferred types, and signature help while typing a call.
- **Types named inside a string's `{...}`** (a lambda's parameter type, say) aren't seen by rename, which looks for type names among the file's tokens. The check then refuses the rename, since the program would break.
- **Doc-comment examples** are followed for functions and types only: a field, method or case renamed in the code isn't renamed in an example that uses it, and `cairn test` will say so.
- **Generic parameters** (`T`) have no hover, definition or rename.
- **Completion** offers a pattern's names to the end of the block they're in, a `let` inside its own initialiser, and instance members inside a static method; it offers nothing after a dot on a value of a generic type.
- **No real editor has been tried.** The server is tested by whole conversations in the protocol and as a real process over pipes. The editor packages (milestone 5) are where it meets them.
