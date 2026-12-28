# Cairn language specification — v0 draft

This is the source of truth for what Cairn is. The compiler checks the whole language and compiles a growing part of it, phase by phase along the [roadmap](../docs/roadmap.html); [docs/phase-2.md](../docs/phase-2.md) says what compiles today.

When the spec and an example disagree, the spec wins and the example is a bug. When the spec changes a decision, a new [decision record](../docs/decisions/README.md) explains why.

## Chapters

| # | Chapter | Covers |
|---|---|---|
| 1 | [Syntax](01-syntax.md) | Files, lexical rules, declarations, statements, expressions, grammar sketch, differences from C# |
| 2 | [Types](02-types.md) | Built-in types, records, classes, enums, Option, Result, patterns, generics, interfaces |
| 3 | [Permissions](03-permissions.md) | The `uses` clause, capabilities, checking rules, load-time grants |
| 4 | [Async and streams](04-async.md) | `async`/`await`, cancellation, `Stream<T>`, workers |
| 5 | [AI building blocks](05-ai.md) | Schemas from types, `Llm.Ask<T>`, tools, agents, replay, evals |
| 6 | [Modules and packages](06-modules-and-packages.md) | Namespaces, `cairn.toml`, dependencies from git, publishing |
| 7 | [Runtime and hosts](07-runtime.md) | Wasm mapping, hosts, feature detection, JS interop, size |
| 8 | [Databases](08-databases.md) | `Std.Db` for SQLite, SQL checked against the migrations, transactions, the `Db` capability; Postgres later |

## Sample programs

Phase 0 is done when these ten programs exist and agree with the spec. Each is a complete program with its own tests.

| File | Shows |
|---|---|
| [01-hello.crn](../examples/01-hello.crn) | Top-level statements, string interpolation |
| [02-two-sum.crn](../examples/02-two-sum.crn) | `Option`, `Map`, tuples, `is` patterns, `test` blocks |
| [03-shapes.crn](../examples/03-shapes.crn) | Enums with data, exhaustive `match`, interfaces, `extend`, default methods |
| [04-bfs-grid.crn](../examples/04-bfs-grid.crn) | Records with methods, `Deque`, `Set`, `while ... is Some(...)` |
| [05-json-parser.crn](../examples/05-json-parser.crn) | A recursive enum, a class with state, `Result` and `?` |
| [06-generics.crn](../examples/06-generics.crn) | Generic classes and functions, bounds, interface values |
| [07-async-fetch.crn](../examples/07-async-fetch.crn) | `async`/`await`, `uses Net`, error conversion with `From` |
| [08-ai-triage.crn](../examples/08-ai-triage.crn) | **AI:** typed structured output, schemas from doc comments, every way a model gives no answer, and tests that answer from [a file](../examples/recordings/08-ai-triage.jsonl), offline: `cairn test examples/08-ai-triage.crn` |
| [09-ai-agent-tools.crn](../examples/09-ai-agent-tools.crn) | **AI:** `[Tool]` functions, an agent with a typed answer, and a person asked before an order is cancelled, tested from [a file](../examples/recordings/09-ai-agent-tools.jsonl): `cairn test --grant Net examples/09-ai-agent-tools.crn` |
| [10-ai-eval.crn](../examples/10-ai-eval.crn) | **AI:** `eval` blocks over [a file of examples](../examples/evals/routing.csv), exact and model-graded scores: `cairn eval examples/10-ai-eval.crn` |
| [11-numbers.crn](../examples/11-numbers.crn) | Numbers, loops and `match` on tuples: what `cairn run` compiles in Phase 1 |
| [13-chat-server.crn](../examples/13-chat-server.crn) | **Serving:** a reply streamed as server-sent events, a word at a time, answering the browser's preflight (decision 0085) |
| [14-chat-page.crn](../examples/14-chat-page.crn) | **A page:** `Std.Dom` and `Std.Http` together, text that never becomes markup, a reply shown as it streams in (decision 0085) |
| [12-shop/](../examples/12-shop/) | **A project:** several files, a namespace for each folder, `using`, `private`, constants, and tests under `tests/` (decision 0039) |
| [15-shared-rules/](../examples/15-shared-rules/) | **Cairn in a JavaScript app:** an order's rules written once, asked by a form in the browser through the Vite plugin and again by the server through the built module (decisions 0049 and 0086) |
| [16-code-mode/](../examples/16-code-mode/) | **A model's program, read before it runs:** an MCP server's tools as permissions, a program that obeys a planted instruction refused before anything runs, a runaway loop stopped at the same step twice, a person asked before a call, and a run replayed with the server off (decisions 0093 and 0097) |
| [17-orders/](../examples/17-orders/) | **A service with a database:** migrations, SQL checked against them, a transaction that takes stock and writes the order or does neither, an order sent twice that is one order, and tests with a database each (decision 0113) |
| [18-help-desk/](../examples/18-help-desk/) | **An agent with a database:** a model that answers a shop's customers and can cancel their orders, and theirs only: its tools are given who is asking, which it is never told of, and SQL that doesn't say whose rows it means doesn't compile (decisions 0128 and 0129) |

## Open questions for v0

- Scoped capabilities such as `Net("api.example.com")`
- Code mode: the budget's defaults, whether a bounded integer is an `int`, a schema's fixed strings as an enum, and a typed value as a run's result ([decision 0093](../docs/decisions/0093-code-modes-runner.md))
- Which model providers ship adapters in v0.1 ([chapter 5](05-ai.md#models-and-providers))
- Each host's exact versions, from CI, and whether an edge worker needs a setting to wait on a promise ([decision 0046](../docs/decisions/0046-hosts.md))
- How many tasks may run at once, and a time limit for a test that waits ([decision 0047](../docs/decisions/0047-async.md)); keeping a panic to one request is settled by [decision 0072](../docs/decisions/0072-serving-state-and-caches.md)
- How a value that holds functions is charged, such as an agent's `tools:`; whether a list of functions can be borrowed; WebSockets ([decision 0048](../docs/decisions/0048-uses-checked-and-the-first-bindings.md))
- An option inside an option seen from TypeScript, and another name for a field ([decision 0049](../docs/decisions/0049-npm-and-typescript.md))
- How an `opaque` type takes part in schemas and typed model output ([decision 0040](../docs/decisions/0040-what-a-module-shows.md))
- A short name for a namespace (`using Json = Std.Json;`), and a declaration private to its file ([decision 0039](../docs/decisions/0039-modules-across-files.md))
- Lists in order element by element, `SortDescending`, and `Take`: candidates for the standard library's list ([decision 0051](../docs/decisions/0051-the-standard-library-list.md))
- `is not` binding and list patterns, a record before milestone 5 ([decision 0052](../docs/decisions/0052-research-batch-one.md))
- Whether `Std.Db` has an unchecked form for SQL built at run time, and what it needs ([decision 0043](../docs/decisions/0043-databases.md))
- How Postgres's column types map to Cairn types, and whether a project may have two databases ([chapter 8](08-databases.md))
- The policy language for values tagged by where they came from, how far a tag follows a value, and whether `[Durable]` is an attribute or a kind of function ([decision 0045](../docs/decisions/0045-ten-features-from-two-researches.md))
- The application framework's name, and whether `cairn new` takes its templates from packages ([decision 0044](../docs/decisions/0044-a-framework-for-ai-services.md))
