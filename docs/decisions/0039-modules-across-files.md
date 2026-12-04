# 0039: Modules across files: a folder is a namespace

- Status: accepted (v0)
- Date: 2026-12-04

## Context

Every Cairn program so far is one file. The checker, the builder, the language server, the MCP server, rename and typed holes all stop at the edge of that file, and real work is many files. Decision 0033 made multi-file modules the first milestone of Phase 4 for that reason.

Spec chapter 6 already sketched the design: a file is a module, a directory is a namespace, `using` brings one into scope, and `public` exports from the package. The sketch left the questions a compiler has to answer:

- What makes a folder a project, and what is a file on its own?
- What is a namespace called?
- What does a file see without asking?
- What happens when two namespaces both have the name?
- What does a declaration without `public` mean, for a function and for a class's field?
- Which files may run code?
- How does the query database (decision 0014) avoid checking everything again after every edit?

Chapter 6 also contradicted itself: names were found in `using` namespaces "in order", and an ambiguous name was an error.

## Options

1. **A folder is a namespace** (chapter 6's sketch; C# namespaces, Go packages). Files in one folder see each other with no import. `using Acme.Orders;` opens another folder's declarations.
2. **Every file imports names** (TypeScript, Python, Rust): `using Acme.Orders.Lookup { Find };`. The origin of every name is written in the file that uses it. More lines to write and keep true, and a wrong import path is among the commonest mistakes a model makes in those languages.
3. **Files declare their namespace** (C#): `namespace Acme.Orders;` at the top of a file, wherever it sits. Familiar from C#, but the folder and the declaration can disagree, which is one more thing to get wrong and nothing gained.

Two smaller forks were put to the maintainer with it:

- **What a member without `public` means inside a package.** Usable from the package's other files (one rule for every declaration, as chapter 6 says and Go does), or private to its type (C#).
- **The query database.** Our own, grown as decision 0014 planned, or [salsa](https://github.com/salsa-rs/salsa), which 0014 said to reconsider at this point.

## Decision

Option 1, chosen by the maintainer, with `public` meaning exported and nothing else.

### Projects and single files

- **A project is a folder with a `cairn.toml`**, and its source is under `src/`. A program's entry file is `src/main.crn`; a library has none.
- **A `.crn` file with no `cairn.toml` above it is a program of one file**, exactly as today. The playground, scripts, the test corpus and the benchmark tasks stay as they are.
- `cairn check`, `build`, `run`, `test` and `fmt` use the nearest `cairn.toml` at or above where they're pointed. A file inside a project is always checked as part of its project.
- In Phase 4 the manifest is read for two keys, `name` and `namespace` under `[package]`. The rest of chapter 6's manifest (dependencies, `uses`, `[llm]`) is accepted and not acted on until its phase.

### Namespaces

- **A package's root namespace** is its name in `PascalCase` (`acme-support` gives `AcmeSupport`), or what `namespace = "Acme"` in `cairn.toml` says.
- **A folder under `src/` is a namespace**, named after the folder in `PascalCase` (`order_lines` and `order-lines` both give `OrderLines`; two folders that give one name is an error). `src/lookup.crn` is in `Acme`; `src/orders/lookup.crn` is in `Acme.Orders`. Folders nest.
- **A file's own name is not part of any name.** Files are how a namespace is split up, and nothing more: moving a declaration between two files of one folder changes no other file.
- **`tests/` mirrors `src/`.** A file in `tests/orders/` is in `Acme.Orders` for `cairn test`, so tests see what they test with no import. Files under `tests/` are never part of a build. `test` blocks may still live beside the code, as today.

### What a file sees

- **Its own namespace**, whichever file a declaration is in, in any order.
- **Namespaces it opens**: `using Acme.Orders;` at the top of the file, for that file only. The path is always written in full. A namespace does not see its parent's names without a `using`.
- **The prelude**: the built-in types, `Option` and `Result` with their cases, `Console`, `Math` and `Assert`, as today. The rest of the standard library is under `Std` and opened like any namespace (`using Std.Json;`).
- **Any declaration by its full name**, with no `using`: `Acme.Orders.Find("A-17")`.

A bare name is looked for in the file's own scopes, then its namespace, then the namespaces it opens, then the prelude. A name found in the file's own namespace wins over one from a `using`. **A name found in two opened namespaces is an error** that lists both, with the full names offered as fixes. The order of `using` lines never changes what a program means.

Namespaces of one package may refer to each other freely, in a circle if they like. Signatures are always written out (chapter 2), so what a file offers is known from reading it alone, and nothing has to be checked in an order.

### `public` means exported

One rule for every declaration, top-level or member:

- **No modifier: usable anywhere in the package.**
- **`public`: usable from other packages too**, and exported to the host, which is what `public` on a function already does in a build.

So a class's field without `public` can be read from the package's other files, and not from another package. A member is exported only if its type is. A `public` declaration's signature may mention only `public` types, or the summary of what a package offers (decision 0040) would name things its reader can't use.

A type that needs a wall inside its own package is `opaque` (decision 0040).

### Only the entry file runs code

- **`src/main.crn` holds the program's statements** and its globals, as chapter 1 says of an entry file.
- **Every other file holds declarations and constants.** A constant is a top-level `let` whose value is a literal, or operators on literals and other constants: `let MaxRetries = 3;`, `let Greeting = "Hello, " + Name;`. A `var`, or a `let` whose value calls something, belongs in the entry file or in a function.

No file's code runs before another's, so there is no order of initialisation between files to get wrong.

### The build and the database

- **`cairn build` is whole-program** (decision 0004). Every file of the project goes into one module. What can't be reached from the entry file or from a `public` declaration is left out.
- **The query database stays our own.** It gains:
  - the project as an input (which files there are, and each one's namespace);
  - an **interface** query for each file: what other files can use of it, with signatures and without bodies or positions.

  A file's check is keyed by its own text and the interfaces it read. Editing a function's body changes no interface, so no other file is checked again. This is the "early cutoff" decision 0014 planned.
- **Salsa was reconsidered and not taken.** The dependency structure is still shallow (text, then interface, then check, then build), the compiler has to fit in 3 MB as WebAssembly (decision 0007), and it would add a dozen dependencies. It is reconsidered again if queries start reading other queries more than two deep.

### The tools

`cairn lsp` and `cairn mcp` open the project a file belongs to. Definition, references, rename, completion, documentation and typed holes cross files. Rename still checks the project again afterwards and refuses if any name changed meaning. `cairn mcp` still reads nothing outside the folder it was started in.

## Why

- **"Your model writes" (decision 0032).** The fewest lines that can be wrong: no import lists to keep in step with the code, and no paths between files. Models write C# and Go, which both work this way, at least as reliably as languages with per-file imports.
- **The folder can't lie.** A namespace written in each file can disagree with where the file is. A listing of the folders is the map of the program.
- **Where a name comes from is a question for the tools.** `definition`, hover and the interface (decision 0040) answer it exactly. An import line answers it only as long as someone keeps the line true.
- **An ambiguous name is an error, not a matter of order**, because a formatter or an agent that sorts the `using` lines must not change what the program does.
- **`public` has one meaning.** If a member without it were private to its type, `public` would mean "outside the type" in one place and "outside the package" in another. Go has run on this rule at scale. Nothing changes for today's programs, which are one file and so one package.
- **One file runs code** because the order in which files initialise is a classic source of bugs that no message explains well. Warning C0236 exists for the same problem inside one file.

## Consequences

- Spec chapter 6 is rewritten to this, and chapter 1's notes on source files with it.
- `cairn.toml` is read for the first time. `cairn init` (Phase 8) is still how one is written; until then it is two lines by hand.
- New errors, each with a corpus program when built: an unknown namespace in a `using`; a name found in two opened namespaces; a statement or a computed `let` outside the entry file; a `public` signature that mentions a type that isn't; two folders that give one namespace. A name declared twice in one namespace is C0211 as now, naming both files.
- The test corpus gains folders that are projects. `examples/` gains a program of several files when the first milestone lands; `tests/examples.rs` checks single files until then.
- The fuzzer changes one file at a time. Changing a project's files together comes later.
- The playground stays one file.

## Open

- A short name for a namespace (`using Json = Std.Json;`).
- A declaration private to its file, for helpers. Today two helpers called `Clean` in two files of one folder are C0211, and the answer is a longer name.
- Constants that are records, lists or enum cases.
- Opening one name from a namespace and not the rest.
- Several packages worked on together in one repository, which waits for packages (Phase 8).
