---
name: cairn-code
description: Write, review or explain Cairn programs (.crn files) so they follow the Cairn language spec - C#-style syntax, Rust-style types, `uses` permissions, typed model calls, tools, tests and evals. Use whenever the user asks for Cairn code, an example program, a code review of a .crn file, or "how would I do X in Cairn", even if they don't say "spec".
---

# Writing Cairn

The compiler is partly built (see the roadmap in `docs/roadmap.html`): `cairn check` checks syntax and types, and `cairn run` runs numeric programs. Correctness still means **agreeing with the spec**. Never invent syntax: if the spec doesn't cover something, say so and suggest the closest supported form, or offer to spec it with the `cairn-spec` skill.

## Before writing

1. Read `spec/README.md`, then the chapters the task touches:
   - syntax and declarations: `spec/01-syntax.md`
   - types, Option, Result, match, generics: `spec/02-types.md`
   - anything that does I/O: `spec/03-permissions.md`
   - async, streams: `spec/04-async.md`
   - model calls, tools, agents, tests with recordings, evals: `spec/05-ai.md`
2. Find the closest example in `examples/` and match its style.

## Rules that are easy to get wrong

- **No `new`, no `null`, no exceptions.** Construct with `Point(1, 2)`. Absence is `T?` (`Option<T>`). Failure is `Result<T, E>` with `?`.
- **No `?:` ternary.** Use `if (c) a else b`, which is an expression.
- **`let` is immutable, `var` is mutable.** `foreach (x in xs)` has no `var`.
- **`match` must be exhaustive.** Case names can drop the enum prefix inside `match`.
- **A class constructor sets its fields first.** Every field without an initialiser is assigned by a statement directly in the constructor body (`this.name = name;`, or `label = if (vip) a else b;`), before any `return`, method call or other use of `this` (C0232).
- **Every function that does I/O declares `uses`.** Calling a `uses Net` function requires `uses Net` on the caller. The entry file declares its capabilities with a `uses ...;` line. `Console.Print` is pure.
- **Model calls need `uses Llm`.** Use `Llm.Ask<T>` with a record or enum `T`; put descriptions in `///` doc comments, because they become the schema.
- **Tools** are top-level functions marked `[Tool]` with a `///` description, and comments on their parameters. `Agent.Run<T>(prompt, tools: [GetOrder], model: "fast", outside: true)` (`using Std.Agents;`) lets a model call them, and needs `uses Llm, Agent` beside what the tools use; `Chat(tools: [...], model: "fast")` remembers from one question to the next. `outside:` has to be said each time, to a `Chat` too: `true` where the prompt holds anybody else's words, `false` where the program wrote it all. After text from outside, `approve:` says yes to calls that change something. A parameter of an opaque type, a `Db` or whoever is asking, is the program's to give, `CancelOrder with { db = db, me = me }`, and the model isn't told of it: never let the model name the customer it works for. To offer tools to somebody else's agent, answer it with `Mcp.Answer(request, [GetOrder], name: "shop")` (`using Std.Mcp;`, `uses Agent`) from `Http.Serve`, and check who is calling first.
- **Files** are `Std.Fs`: `(await Fs.ReadText("data/a.csv"))?` with `uses Fs.Read`, `Fs.WriteText` with `Fs.Write`, and `Fs.In("pages")` for a name somebody else chose. The run grants a folder, `--grant "Fs.Read(./data)"`, never plain `Fs`. What follows `--` on the command line is `args`, a `List<string>`; piped input is `await Console.ReadLine()`, a `string?`, with `uses Stdin`.
- **Rows that belong to somebody** say so in a migration, `-- owned: orders.customer_id by Customer`, where `Customer` is an `opaque record` in a file of its own with what makes one. A statement on such a table then needs `customer_id = {me}`, with a `Customer`, or it doesn't compile (C0319). `EveryOwner` in the `uses` clause is for the few functions that mean everybody's: don't add it to get past the error.
- **Tests** are `test "name" { ... }` blocks using `Assert.Equal`, `Assert.True`, `Assert.Near`. Tests that call a model or a web service need `[Replay("recordings/<name>.jsonl")]`; write its lines by hand (a request's failures too: `status`, `error`, `cut`), and leave `cairn test --record`, which costs money and sends real requests, to the user.
- **Evals** are `eval "name" foreach (row in Dataset.Csv<T>("evals/x.csv")) { ... }` with `Score.*` calls (`await Score.Judge(...)` alone asks a model) and a `[Pass(min: ...)]` threshold. Score what the program can look up (`Score.True`, a row in the database) before what a model has to judge. `[Hostile]` on a test asks what a taken-over model could make the tools do.
- **Naming:** `PascalCase` types, methods, properties and enum cases; `camelCase` locals and parameters.

## After writing

Run `cargo run -q -- check <file.crn>` (or `cairn check` if it's installed) and fix what it reports. Never get a check or a test to pass by weakening it: don't widen a `uses` clause, delete a test, or loosen an `Assert` (decision 0095). If something can't pass, say what fails and why. For programs that use numbers, strings, functions, control flow, records, classes, enums, tuples, generics and interfaces, `cargo run -q -- run <file.crn>` runs them; it says which phase brings anything it can't compile yet. Then check the code against each rule above and against the chapters you read. When reviewing someone else's Cairn, list every place it disagrees with the spec, citing the chapter.

If the user wants the program kept as an example, add it to `examples/` with the next number and list it in the table in `spec/README.md` (CI fails otherwise).
