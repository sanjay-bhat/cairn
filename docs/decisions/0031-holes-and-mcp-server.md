# 0031: Typed holes and `cairn mcp`, as built

- Status: accepted (v0)
- Date: 2026-12-01

## Context

Decision 0016 chose typed holes and an MCP server for coding agents, and gave their outline. Phase 3 milestone 6 builds both. This record settles what the outline left open: what a hole does where nothing says its type, what exactly the compiler says about one, what each of the server's tools takes and returns, and which form of the protocol the server speaks.

## Decision

### Holes

**`todo()` and `todo("why")` are part of the language**, like `panic`. A function or local of the program's own called `todo` comes first, as with any name.

**The warning (C0231) says what would fit.** Where the place has a type, the warning names it, lists the names in scope whose values could stand there, what is one step away from a name in scope, and the functions that return one:

```text
warning[C0231]: unfinished code: the way there
  --> bfs.crn:10:28
   |
10 |     let path: List<Cell> = todo("the way there");
   |                            ^^^^^^^^^^^^^^^^^^^^^ needs a `List<Cell>`
   = note: in scope with that type: `queue`, `seen`
   = note: returning that type: `Around(Cell)`
```

Where an `Item?` is wanted and `item` is an `Item`, the warning adds `one step away: `Some(item)``; where a `double` is wanted and `item` has a `Price`, it adds `item.Price`.

- **"Could stand there" is the compiler's own rule for what a place accepts**, not equality of types: a record is offered where an interface it implements is wanted; an `int` is not offered where an `int?` is wanted, because it would need `Some(...)`.
- **Names are listed as they are at the hole**: nearest first, a name that hides another counted once, nothing declared later or in a block that has ended. Then `this` and the fields and properties of the type the code is in, then top-level `let`s.
- **Never a name that would be an error there**: not the variable being assigned to (`best = todo()` isn't offered `best`), and in a constructor or a field's initialiser nothing of the object itself, which isn't built yet.
- **One step away** is a field or property of a name in scope, or the name wrapped in `Some(...)` or `Ok(...)`. The independent review, filling holes with only these answers, found that the value wanted was more often one step from a name than a name itself.
- **Functions are the ones callable there by their bare name**: locals that hold a function, the methods of the type the code is in (with the default methods of its interfaces), then top-level functions. Generic functions are left out (what they return depends on the call), and so is the function the hole is in.
- **In JSON the same facts are a `hole` field** on the diagnostic: `{"type": "List<Cell>", "inScope": ["queue", "seen"], "nearby": [], "functions": ["Around(Cell)"]}`. `type` is `null` where nothing says. Only C0231 has the field.
- **The lists say what has the right type, not what is right.** A function that returns an `int` is listed for every `int` hole.

**A hole has the type wanted where it stands.** `F(todo())` is checked and compiled as a call with an argument of the parameter's type; `n + todo()` and `todo() + n` as arithmetic on two of `n`'s type. So everything around a hole is checked as if the value were there.

**Where nothing says the type, the hole is still accepted.** `let path = todo();` is what the spec's own example writes, and `todo().Count`, `[todo()]` and `foreach (x in todo())` are the same case. The warning says nothing tells it what type is needed, and how to be told (write the type on the `let`). Until then, what uses the value isn't checked: there is nothing to check it against. This differs from the example in decision 0016, which showed such a `let` being told its type; Cairn doesn't infer a local's type from how it's used later, and a hole is no reason to start.

**Three places need the type written**, because something else has to know it (C0234):

- a top-level `let`, which functions read;
- a loop's own variable and a pattern (`let (a, b) = todo();`);
- a lambda whose result is only a hole (`xs.Select(x => todo())`): give the lambda a name and a type first, as in `let f: Func<int, string> = x => todo();`.

**As a statement a hole never finishes**, like `panic`, so a function that ends in `todo();` isn't missing a `return`.

**A program with holes builds and runs.** Reaching one stops it with `panic: not written yet`, or `panic: not written yet: why`.

### The server

**`cairn mcp`** speaks the Model Context Protocol over standard input and output, one JSON message per line. It ends when its input closes.

**It answers from the same queries as `cairn lsp`** (`ide.rs` and the query database), so an agent is told what an editor would show.

**Eight tools**, the ones decision 0016 listed:

| Tool | Takes | Returns |
|---|---|---|
| `check` | a file | The compiler's messages as `cairn check --format json` writes them, holes included, with counts of errors, warnings and holes |
| `type_at` | a file and a position | The text there and its type; for a name, its declaration and documentation |
| `definition` | a file and a position | Where the name is declared, with that line of code |
| `references` | a file and a position | Every use, each with its line of code |
| `outline` | a file | Its declarations, with signatures and lines |
| `docs` | a file and a name (`Parse`, `Cell.Row`) | The declaration and its `///` documentation |
| `test` | a file or a folder | What `cairn test --format json` reports |
| `explain` | an error code | What it means, a small program that produces it, what the compiler says, and the program after the compiler's fix |

- **A position is a line with either a column or a name.** Agents count columns badly, and know what name they mean: `{"line": 10, "name": "path"}` points at `path` on line 10, and `occurrence` picks among several. Lines and columns start at 1 and columns count characters, as in the compiler's messages.
- **Files are read from disk; `text` overrides.** An agent edits files, so the disk is the truth; `text` asks about a change before making it.
- **Only `.crn` files are read**, links followed, so the server isn't a way to read anything else on the machine.
- **Every answer is both structured data and the same data as text**, for clients that read only one.
- **A tool that can't answer says why in words**, as a result marked as an error, which is what the protocol asks for and what an agent can act on. Protocol errors are kept for what is wrong with the request itself.
- **`explain` is built from the tests' own files**: the meaning from `docs/errors.md`, and the example from `tests/corpus/errors`, which the test suite checks on every change. It can't describe an error the compiler no longer gives. The program after the compiler's fix is shown only where that program then has no errors.
- **What a test printed is cut to its first 4,000 characters**, so a test that prints without end can't fill an agent's conversation.

**`cairn test` gains `--timeout <seconds>`**, and the `test` tool always sets one for each file (60 seconds unless told, 600 at most). A test that never ends is stopped and reported as a failed test. Without this, one endless loop would leave an agent waiting for ever.

**The test runner stops when whoever started it is gone.** Tests run on a second thread of the runner; the first watches its standard input, which `cairn` holds open, and stops everything and removes its folder when that closes. A client that kills the server in the middle of a test run leaves nothing behind.

**Two forms of the protocol are spoken**, because clients are moving from one to the other:

- the form that opens with `initialize` (revisions 2024-11-05 to 2025-11-25);
- the form of revision 2026-07-28, with no opening exchange: every request names its revision, and `server/discover` says what the server offers.

Which one a request is in is told from the request itself. A revision the server doesn't speak is refused with the list of those it does.

**No dependencies were added.** The server is one file over the JSON reader the language server already has.

## Why

- **A hole takes the wanted type, instead of being a value that never arrives**, because that is what makes "fits anywhere" true in the compiler as well as the checker: the code around it is ordinary code. The first version treated a hole as `panic` is treated, and the independent review found a dozen everyday shapes (`Some(todo())`, `[todo(), 1]`, `-todo()`) that then checked but didn't build, or didn't check.
- **The warning lists what fits because that is the question an agent has.** It otherwise answers it by reading the file and guessing at types.
- **Accepting an untyped hole keeps "fits anywhere" true.** An outline written top-down has many `let x = todo();` lines; refusing them would make the first check of an outline a wall of errors about the outline itself.
- **Functions as well as names**, because the value an agent needs is as often one call away as already in hand.
- **Position by name** removes the most common way for an agent to ask about the wrong place.
- **Both forms of the protocol** cost about forty lines, and the alternative is a server that some clients can't start.

## Consequences

- C0231 is in `docs/errors.md`. `todo` is coloured as a built-in in every editor package.
- A hole is a warning, so `cairn check` succeeds on a file with holes and nothing stops a release build that has them. A way to refuse holes (a flag, or release builds doing so) is left open.
- `cairn mcp` works on one file at a time, as the language does until it has modules.
- The server runs the program's tests when asked to. Programs can't do I/O yet (permissions arrive in Phase 5); when they can, what `test` is allowed to do needs deciding with them.

## Open

- **No published MCP client has been run against the server.** It is tested in the protocol as written, in both forms, and as a real process over pipes. The 2026-07-28 form in particular is built from the specification's text alone.
- Whether holes should be refused by `cairn build --release`.
- Tools that change code (apply a fix, rename, format) are not offered: an agent has its own way to edit files, and `check` hands it each fix as exact edits.
