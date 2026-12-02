# Using Cairn from a coding agent

A coding agent can't see an editor. `cairn mcp` gives it what an editor would show: the compiler's errors with their fixes, the type of an expression, where a name is declared and used, a file's outline and documentation, test results, and what an error code means. It is a [Model Context Protocol](https://modelcontextprotocol.io) server, so any agent that speaks the protocol can use it.

The design is in decisions [0016](decisions/0016-ai-first-tooling.md) and [0031](decisions/0031-holes-and-mcp-server.md).

## Connecting

The server is the command `cairn mcp`. It talks over standard input and output, takes no options, and stops when its input closes. Most clients are set up with a few lines like these:

```json
{
  "mcpServers": {
    "cairn": { "command": "cairn", "args": ["mcp"] }
  }
}
```

In Claude Code:

```bash
claude mcp add cairn -- cairn mcp
```

`cairn` has to be on the `PATH` the agent runs with; otherwise give the full path to it.

No published client has been run against the server yet: it is tested by speaking the protocol to it. If one doesn't connect, that's a bug worth reporting.

## Outline first, then fill in

Write `todo()` wherever code isn't written yet. It fits anywhere, and the program still checks, builds and runs (stopping with `panic: not written yet` if it reaches one).

```cairn
int Steps(List<Cell> seen, Cell start) {
    let queue: List<Cell> = [start];
    let path: List<Cell> = todo("the way there");
    return path.Count;
}
```

`check` then says, for each hole, what would fit:

```json
{
  "code": "C0231",
  "severity": "warning",
  "message": "unfinished code: the way there",
  "span": { "line": 3, "column": 28, "endLine": 3, "endColumn": 49 },
  "hole": {
    "type": "List<Cell>",
    "inScope": ["queue", "seen"],
    "functions": ["Around(Cell)"]
  }
}
```

- `type` is what the hole has to be. It is `null` where nothing says, as in `let path = todo();`: write the type on the `let` to be told.
- `inScope` is every name whose value could stand there, nearest first.
- `functions` is every function that can be called there by its bare name and returns that type.

`cairn check --format json` prints the same without the server.

## The tools

Every tool that takes a `file` reads it from disk. Pass `text` as well to ask about text that isn't saved. Only files ending in `.crn` are read.

A position is a `line` with either a `column` or a `name`: `{"line": 3, "name": "path"}` points at `path` on line 3, and `"occurrence": 2` at the second one on the line. Lines and columns start at 1, and columns count characters.

| Tool | Arguments | Returns |
|---|---|---|
| `check` | `file` | `errors`, `warnings`, `holes` (counts) and `diagnostics`: each with its code, message, span, notes, fixes as exact edits, and `hole` for a `todo()` |
| `type_at` | `file`, a position | `text`, `type`, and for a name its `declaration` and `docs` |
| `definition` | `file`, a position | `line`, `column` and the `code` on that line |
| `references` | `file`, a position, `declaration` (default true) | `count` and `references`, each with its line of code |
| `outline` | `file` | `declarations`: name, kind, signature, lines, and `members` for a type |
| `docs` | `file`, `name` (`Parse` or `Cell.Row`) | The declaration and its `///` documentation |
| `test` | `path` (a file or folder), `timeoutSeconds` (default 60) | Each test's result: passed or failed, the two values of a failed `Assert`, the stack, and what it printed |
| `explain` | `code` (`C0204`) | What the code means, a program that produces it, what the compiler says about it, and the program after the compiler's fix |

When a tool can't answer (no such file, nothing at that position), it says why in words, and the result is marked as an error.

## What it doesn't do

- **It doesn't change files.** `check` gives each fix as exact edits; the agent applies them with its own tools.
- **One file at a time**, as the language is until it has modules.
- **`test` needs Node.js 22 or later**, as `cairn test` does.
