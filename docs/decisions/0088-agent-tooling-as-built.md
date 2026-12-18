# 0088: Agent tooling, milestone 7's third part

- Status: accepted (v0); it builds [0057](0057-research-batch-two.md)'s `cairn init --agent`, the composing half of [0067](0067-ideas-from-php-and-laravel.md) item 9, and [0074](0074-what-lean-teaches.md)'s ledger (J-3) and `fill` tool (J-6)
- Date: 2026-12-18

## Context

Decision [0086](0086-milestone-7-scope-and-order.md) put tools for coding agents third in milestone 7. Three earlier decisions said what they are:

- `cairn init --agent` writes a project's notes for agents from the project's own interfaces and capabilities (0057), and composes the guidance packages carry (0067).
- A ledger says what code rests on: `cairn why` answers for `todo`, `panic`, `Unwrap` and a binding as it does for a capability, `--emit reach` says it of each public or `[Tool]` declaration, and hover and the `interface` tool mark what reaches a hole (0074, J-3).
- A `fill` tool tries candidates in a hole's place without changing the file (0074, J-6).

Three things they left open were put to the maintainer on 18 December 2026.

## Options

- **A project that already has an `AGENTS.md`.** Cairn owns a marked block inside it and touches nothing else. Or Cairn writes a file of its own beside it.
- **Whose guidance is composed in.** The project's own, from its `agents/` folder, and nothing from a dependency. Or also a fragment from each npm package `[modules]` pins.
- **Connecting an agent to `cairn mcp`.** `AGENTS.md` says how, and no other file is written. Or a `.mcp.json` is written too.

## Decision

The maintainer chose the first of each, as recommended.

1. **`cairn init --agent` owns one block of `AGENTS.md`**, between a `<!-- cairn:begin ... -->` line and a `<!-- cairn:end -->` line. With no file it writes one. With a file and no block it adds the block at the end. Running it again replaces the block and nothing else. A file with one marker and not the other is refused, since writing into it could take the team's lines for the block's. `--check` fails when the block is out of date, for CI; `--print` writes it to standard output and no file.
2. **The block is made from the project as it is**, and changes only when the project does: its commands and what `cairn.toml` grants each, its layout, every capability with what declares it, the JavaScript modules it binds, what holds a `todo()`, and what its namespaces offer. The interface is carried whole up to 120 lines; past that the block says where to ask (decision 0054: context is a budget). It carries no date and no compiler version.
3. **Only the project's own notes are composed in**: each `.md` file directly in its `agents/` folder, by name, at most 20 of 32 KB each. Nothing is read from a dependency. Text a package ships would become instructions to whatever agent reads the file, which is a way to steer it; that waits for Phase 8's packages and their grants. A note that is a link out of the project is refused, because its text would be copied into a file people commit; so is one that holds a marker line.
4. **No file that starts a program is written.** The block names `cairn mcp` and the tools worth asking; each agent keeps its configuration somewhere of its own, and that file is the person's to add.
5. **The ledger.** `cairn why todo`, `cairn why panic`, `cairn why Unwrap` and `cairn why extern` list each place outside the tests with the chains of calls that reach it. `--emit reach` gains `restsOn`: each `public` or `[Tool]` declaration that rests on one of them, itself or through what it calls, with where. The Action says when one newly does. Hovering a name whose declaration reaches a hole says so, and the `interface` tool lists what is unfinished beside the signatures it offers. A release build refusing a reachable hole stays with Phase 8's lints, as 0074 said.
6. **`fill`** in `cairn mcp` takes a file, the hole's line when there are several, and up to ten candidate expressions. Each is put in the hole's place, in brackets, in the server's own copy of the text, and checked as the file is, in its project: the answer says whether it checks, with its first three errors. With `tests`, each candidate that checks has the file's or the project's tests run with that text in the file's place and nothing granted, whatever `cairn.toml` grants. With no candidates it tries the hole's own suggestions: the names in scope of its type, what is one step from them, and each function returning its type whose every argument exactly one name in scope fits, the function the hole is in left out. A candidate that holds `todo`, `panic` or `Unwrap` is labelled. The file on disk is never changed.

## Why

- **A block, not a file,** because agents read `AGENTS.md` and little else, and a team's own notes are worth more than generated ones: neither should cost the other.
- **Made from the project,** because 0057's own check of the evidence found that what misleads an agent is guidance that has fallen behind the code. A block that `--check` holds to the code can't.
- **Nothing from dependencies** until there is a way to grant it. The same reasoning as `CAIRN_TRACE_TO` (decision 0087) and grants (0063): the thing that reaches further is the thing a person chooses.
- **Tests with nothing granted,** as 0074 asked and as `run` does: a candidate is text a model wrote, and trying it must not be a way to reach the network.

## Consequences

- `docs/agents.md` describes the three. The command line gains `init`; `cairn mcp` has thirteen tools.
- The reach analysis gains what code rests on (`reach::rests`, `ledger`, `unfinished`), read from the code as capabilities are.
- The test command can be given one file's text in place of what is on disk (`test_cmd::Instead`), which grants nothing.

## Open

- The npm package has no `init` and no `why`; both read a whole project through the native command's database.
- Packages carrying guidance, and skills, with Phase 8.
- `fill`'s suggestions take a function's arguments from names in scope only; a field one step away is offered as a candidate of its own, not as an argument.

## After the review

Milestone 7's independent review (18 December 2026) reproduced nineteen faults in this part. What changed, each held by a test:

- **`cairn init --agent` writes only a file of the project's own.** An `AGENTS.md` that is a link is refused: the block, with the project's notes in it, had been written wherever the link pointed. One that can't be read as UTF-8 is left as it is: it had been taken for no file and written over. Everything outside the block is kept byte for byte (it had lost its line endings, and `--check` failed straight after a write). A marker inside a code fence is an example. A project of an entry file alone gets a block.
- **A note is a file written in `agents/`:** a link is refused wherever it points, since one to a file nobody commits (`.env`) would copy it in; so is a name with anything but letters, digits, spaces, `.`, `_` and `-`.
- **A candidate for `fill` is one expression.** It is read alone first: its brackets balance, and inside `let x = (...)` it is the whole of one statement. One that closed the bracket could add statements, a function or a test, and was said to check. What it holds of `todo`, `panic` and `Unwrap` is read from its syntax. A candidate that breaks another file of the project doesn't check. Tests run only when the whole project is inside the server's folder. `occurrence` tells two holes on a line apart.
- **`--emit wire` and the ledger read what code resolves to.** A handler is its declaration, with what it reads through what it calls, never another namespace's of the same name; a request written with its namespace (`Std.Http.Http.Get`) is a request; a type is the checker's; an `extern class`'s members are bindings; members are listed by their own `public`. A `todo()` in a field's initialiser is laid to whoever names the class, which is wider than whoever constructs it and no longer misses them.

Left, and said so: a hole in a parameter's default isn't listed by `cairn why todo` (such defaults don't build yet); `--emit logs` lists a debug build's events whatever `[log] release` says.

## After the second review

- **`cairn init --agent`** refuses an `agents/` that is itself a link (a dependency's docs would have become the project's notes), opens a code fence only where Markdown would (an inline ```` ``` ```` span had made it add a block on every run), and refuses to add a block when Cairn's own is in the file inside what reads as a fence.
- **`fill`** puts its closing bracket on a line of its own only after a comment, so a hole inside an interpolated string takes a candidate again; marks `return`, `break`, `continue` and a loop that never ends, each of which fits any type as `panic` does; finds `Unwrap` passed as a value; and refuses a candidate that declares something in a lambda's block.
- **`--emit wire`** writes each binding's JavaScript name again, which the first fixes had dropped, so a pull request that repoints a binding says so; reads a handler held in a variable as what it holds, and says `?` for one that came in as a parameter; and takes `Http` only as the namespace's own two spellings, never a field of the program's own called `Http`.
- **A function named as JavaScript keeps a word** is declared under a stand-in no function of the program has (`delete__`, when `delete_` is one).
