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

A third came out of the independent review of this record: **whether a declaration can be kept to its own file.** Without it, a helper meant for one file is usable by the whole package, which matters most for the helpers of an `opaque` type (decision 0040). The choice was a `private` modifier, or leaving it for the second milestone.

## Decision

Option 1, chosen by the maintainer, with `public` meaning exported and nothing else, and `private` meaning this file only.

### Projects and single files

- **A project is a folder with a `cairn.toml`.** Its source is under `src/` and its tests under `tests/`. A program's entry file is `src/main.crn`; a library has none.
- **Every other `.crn` file is a program of one file**, exactly as today: one with no `cairn.toml` above it, and also one in a project's folder but outside `src/` and `tests/` (a script, a scratch file). The playground, the test corpus and the benchmark tasks stay as they are.
- **Finding the project.** `cairn check`, `build`, `run`, `test` and `fmt` look upward from where they're pointed for the nearest `cairn.toml`, and no higher than a folder that holds a `.git` (a file or a folder: a worktree's is a file). A `cairn.toml` inside another project's folder starts its own project: the nearest one wins, and the outer project doesn't include it.
- A file under a project's `src/` or `tests/` is always checked as part of its project.
- In Phase 4 the manifest is read for two keys, `name` and `namespace` under `[package]`. The rest of chapter 6's manifest (dependencies, `uses`, `[llm]`) is accepted and not acted on until its phase.

### Namespaces

- **A package's root namespace** is its name in `PascalCase` (`acme-support` gives `AcmeSupport`), or what `namespace = "Acme"` in `cairn.toml` says.
- **A folder under `src/` is a namespace**, named after the folder in `PascalCase` (`order_lines` and `order-lines` both give `OrderLines`; two folders that give one name is an error). `src/lookup.crn` is in `Acme`; `src/orders/lookup.crn` is in `Acme.Orders`. Folders nest.
- **A file's own name is not part of any name.** Files are how a namespace is split up, and nothing more: moving a declaration between two files of one folder changes no other file.
- **A namespace and a type can't have the same full name.** `src/order.crn` declaring a type `Order` beside a folder `src/order/` is an error that names both, or `Acme.Order.Empty` could mean two things.
- **Nothing is named after a root namespace the package can see**: its own, `Std`, or a dependency's. A type called `Acme` or `Std` would cut its file off from every full name under that root.

### What a file sees

- **Its own namespace**, whichever file a declaration is in, in any order.
- **Namespaces it opens**: `using Acme.Orders;` at the top of the file, for that file only. The path is always written in full. A namespace does not see its parent's names without a `using`.
- **The prelude**: the built-in types, `Option` and `Result` with their cases, `Console`, `Math` and `Assert`, as today.
- **Any declaration by its full name**, with no `using`: `Acme.Orders.Find("A-17")`.

A bare name is looked for in the file's own scopes, then its namespace, then the namespaces it opens, then the prelude. A name found in the file's own namespace wins over one from a `using`. **A name found in two opened namespaces is an error** that lists both, with the full names offered as fixes. The order of `using` lines never changes what a program means.

The first part of a dotted name is looked for as a bare name first (a local, a type, a namespace's member), and only then as a root namespace.

What a declaration may share a name with among the language's own is unchanged: `Some`, `None`, `Ok`, `Err` and `panic` can't be declared (C0111), and decision 0024's rule for `Assert` stands.

**The standard library's namespaces** (`Std.Json`, `Std.Http` and the others the examples open) are named by the library's list (decision 0041). Until that list is accepted, a `using` of a namespace under `Std` is not checked, as today, so no example breaks when modules land.

Namespaces of one package may refer to each other freely, in a circle if they like. Signatures are always written out (chapter 2), so what a file offers is known from reading it alone, and nothing has to be checked in an order.

### Three levels: `private`, the package, `public`

One rule for every declaration, top-level or member:

| Written | Usable from |
|---|---|
| `private` | The file it is written in |
| nothing | Anywhere in the package |
| `public` | Other packages too |

So a class's field with no modifier can be read from the package's other files, and not from another package. **`public` means exported and nothing else.**

- **A record's fields and an enum's cases are the type.** They are as visible as it is: a `public record Order(string Id, Money Total)` can be built and read wherever `Order` can be named. They take no modifier of their own. (A type that needs more than that is `opaque`, decision 0040.)
- **A member is never more visible than its type.** `public` on a member of a type that isn't `public` changes nothing.
- **A signature names only what its readers can see.** A declaration may mention only types at least as visible as itself: in its parameters and result, a record's fields, an enum's cases, its `where` bounds and the interfaces it implements. So a `public` function can't return a type that isn't `public`, and nothing outside a file returns one of its `private` types.

**`private` is the file's own.**

- A `private` function, type, constant or member can be named only in the file it is written in. An `extend` block in another file is another file.
- Two files of one namespace may each have a `private` declaration with the same name.
- What a file declares for itself wins over what its namespace gives it. When a `private` declaration shares a name with one its namespace offers, the file's own is used, and a warning names both.
- A file's interface leaves its `private` declarations out, so changing one, signature and all, checks no other file again.
- In a program of one file it is allowed and changes nothing.

`private` was a reserved word, and C#-trained models write it by habit. Its meaning here is Swift's `fileprivate` and Kotlin's top-level `private`, not C#'s "this type": a type and its helpers in one file can use each other's private parts.

**To the host**, a build exports the `public` functions of the package being built, and not those of its dependencies. One in the root namespace is exported under its own name, as today. One in a deeper namespace is exported under its path below the root, so `Acme.Orders.Find` is `Orders.Find`, and two functions called `Find` in two namespaces can't collide. Generic functions aren't exported. What else may cross to a host, and how types cross, is for the second round of Phase 4's design.

### Only the entry file runs code

- **`src/main.crn` holds the program's statements and its globals**, as chapter 1 says of an entry file.
- **The entry file is the top of the program: it sees its namespace, and nothing sees it.** No other file can name its globals, its functions or its types. Code that other files need belongs in another file. Its `public` functions are still exported to the host, which can only call them once the program has started.
- **Every other file holds declarations and constants.**

A **constant** is a top-level `let` outside the entry file. The compiler works it out, so that nothing runs:

- Its value is a literal, or operators on literals and other constants: `let MaxRetries = 3;`, `let Timeout: int = MaxRetries * 500;`.
- **Its type is written, unless its value is a single literal**: a number (with a minus sign or without), a string, `true` or `false`. A `public` constant always has its type written, as every public declaration does (chapter 2). So what a file offers is still known from reading that file alone.
- Constants may refer to each other in any order and across files. A constant that depends on itself, however far round, is an error that names the circle.
- A constant whose arithmetic overflows or divides by zero is an error when compiled, not a panic when run.
- A `var`, or a `let` whose value calls something, belongs in the entry file or in a function.

No file's code runs before another's, and no other file can reach into the one that runs, so there is no order of initialisation between files to get wrong.

### Tests

- **A file under `tests/` is a guest of the namespace its folder mirrors**, as the entry file is of the root. A file in `tests/orders/` sees `Acme.Orders` as if it were in it, whether or not `src/orders/` exists. Nothing sees the guest: two test files may each have a `Fixture`.
- **A guest's own declaration wins over its namespace's, with a warning that names both.** Otherwise a helper called `Find` in a test file would quietly be what the file's tests call, in place of the `Find` they were written to test.
- A guest holds declarations, tests, and top-level `let`s and `var`s, which are made afresh for each of its tests (decision 0024). It holds no other statements.
- Helpers that several test files share go in `src/`. Nothing in the program reaches them, so a build leaves them out.
- `test` blocks may still live beside the code in `src/`. For a `test` block in `main.crn`, the entry file's statements run as they do for a single file today. For a test anywhere else they don't run, and nothing that test can see depends on them, since nothing sees the entry file.
- Files under `tests/` are never part of a build. `cairn check` and the language server check them.

### The build and the database

- **`cairn build` is whole-program** (decision 0004). Every file of the project goes into one module. What can't be reached from the entry file, or from a `public` declaration of the package being built, is left out.
- **The query database stays our own.** It gains:
  - the project as an input (which files there are, and each one's namespace);
  - an **interface** query for each file: what other files can use of it, with signatures and without bodies, positions, doc comments or anything `private`. For a constant it holds the type and the expression as written;
  - one step for the whole project that works every constant out from the interfaces, and finds the circles.

  A file's check is keyed by its own text, the interfaces it read and the constants it used. Editing a function's body, a comment or a private helper changes no interface, so no other file is checked again. This is the "early cutoff" decision 0014 planned.
- **Salsa was reconsidered and not taken.** The dependency structure is still a short fixed chain (text, interface, constants, check, build), the compiler has to fit in 3 MB as WebAssembly (decision 0007), and it would add a dozen dependencies. It is reconsidered again if queries start reading each other in ways that chain doesn't describe.

### The tools

`cairn lsp` and `cairn mcp` open the project a file belongs to. Definition, references, rename, completion, documentation and typed holes cross files. Rename still checks the project again afterwards and refuses if any name changed meaning.

`cairn mcp` still reads nothing outside the folder it was started in (decision 0031). It treats a file as part of a project only when the project's `cairn.toml` is inside that folder. Otherwise the file is checked on its own, and the answer says so.

## Why

- **"Your model writes" (decision 0032).** The fewest lines that can be wrong: no import lists to keep in step with the code, and no paths between files. Models write C# and Go, which both work this way, at least as reliably as languages with per-file imports.
- **The folder can't lie.** A namespace written in each file can disagree with where the file is. A listing of the folders is the map of the program.
- **Where a name comes from is a question for the tools.** `definition`, hover and the interface (decision 0040) answer it exactly. An import line answers it only as long as someone keeps the line true.
- **An ambiguous name is an error, not a matter of order**, because a formatter or an agent that sorts the `using` lines must not change what the program does.
- **`public` has one meaning.** If a member without it were private to its type, `public` would mean "outside the type" in one place and "outside the package" in another. Go has run on this rule at scale. Nothing changes for today's programs, which are one file and so one package.
- **`private` is the file, not the type**, because the file is already the wall for `opaque` (decision 0040): one boundary to learn, and the one a reviewer reads. It also ends an error models were paying for: `private` was a reserved word they write by habit.
- **One file runs code** because the order in which files initialise is a classic source of bugs that no message explains well. Warning C0236 exists for the same problem inside one file.
- **Nothing sees the entry file**, because hiding only its globals wasn't enough: the review showed that one of its functions, called from another file or from a test, reads a global that was never set, a null in a language that has none. C#'s file of top-level statements is closed off in the same way.
- **A constant is worked out by the compiler**, because "no file's code runs" has to be true: `let Big = 2147483647 + 1;` passes `cairn check` today and panics when run.
- **A test file is a guest**, because a helper called `Fixture` in two test files, or a new declaration in `src/` that happens to share a test helper's name, should not break the tests. It warns, because quietly testing the helper in place of the real thing is worse than a message.
- **The search for a project stops at `.git`**, so a stray `cairn.toml` in a home folder can't claim every repository below it.

## Consequences

- Spec chapter 6 is rewritten to this, and chapter 1's notes on source files with it.
- `cairn.toml` is read for the first time. `cairn init` (Phase 8) is still how one is written; until then it is two lines by hand.
- New errors, each with a corpus program when built:
  - an unknown namespace of the project's own in a `using`;
  - a name found in two opened namespaces;
  - a statement, a `var` or a computed `let` outside the entry file;
  - a constant with no written type that isn't a single literal, one that depends on itself, and one whose arithmetic doesn't fit;
  - another file naming something the entry file declares;
  - a `private` name used from another file;
  - a signature that mentions a type less visible than itself;
  - something named after a root namespace;
  - two folders that give one namespace, and a folder and a type with one full name.

  A name declared twice in one namespace is C0211 as now, naming both files. One new warning: a file's own declaration (a `private` one, or a guest's) hiding one its namespace offers.
- `private` becomes a keyword and leaves chapter 1's list of words reserved for later. `protected` stays there.
- The test corpus gains folders that are projects. `examples/` gains a program of several files when the first milestone lands; `tests/examples.rs` checks single files until then.
- The fuzzer changes one file at a time. Changing a project's files together comes later.
- The playground stays one file.

## Open

- A short name for a namespace (`using Json = Std.Json;`).
- Constants that are records, lists or enum cases.
- Opening one name from a namespace and not the rest.
- Several packages worked on together in one repository, and whether two packages may share a root namespace, which wait for packages (Phase 8).
- Where evals live and what they see (`evals/`, Phase 7).
