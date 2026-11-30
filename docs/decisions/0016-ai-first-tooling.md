# 0016: Typed holes, an MCP server, capability budgets, and record and replay

- Status: accepted
- Date: 2026-11-30

## Context

Decision 0001 makes Cairn a language for building AI software and one that coding agents write well. Most of what that meant so far is in place or planned: typed model calls, tools, evals, `uses` permissions, JSON errors with fixes, and `llms.txt`.

Agents and AI programs also have needs that existing languages ignore, because those languages were designed for people who remember their codebase and debug by watching a program run:

- An agent writes code best by **planning first and filling in second**, and fixes code by reading what the compiler says.
- An agent **can't see the editor**. It explores code with `grep` and guesses at types.
- An AI program **spends money and time** on every model call, and a loop that goes wrong can spend a lot.
- An AI program **gives different answers each run**, so a failure seen once is hard to reproduce.

The maintainer chose four features to address these.

## Decision

### 1. Typed holes (Phase 3)

`todo()` stands for code not written yet. It fits anywhere, and its type is whatever is expected there. `cairn check` accepts it with a warning that says what the hole needs:

```text
warning[C0231]: unfinished code
  --> bfs.crn:12:20
   |
12 |     let path = todo();
   |                ^^^^^^ needs a `List<Cell>`
   = note: in scope with that type: `visited`, `queue`
```

- In JSON output, the warning carries the expected type and the names in scope that have it, so an agent can fill the hole without guessing.
- `todo("why")` takes an optional message.
- A program with holes builds and runs. Reaching a hole stops it with `panic: not written yet` and the message.

### 2. `cairn mcp` (Phase 3)

A built-in [Model Context Protocol](https://modelcontextprotocol.io) server that coding agents connect to. It answers from the same query database as `cairn lsp` (decision 0014), so its answers match the editor's:

| Tool | Returns |
|---|---|
| `check` | Errors and warnings, with fixes and hole types |
| `type_at` | The type of the expression at a position |
| `definition`, `references` | Where a name is declared and where it's used |
| `outline`, `docs` | A file's declarations; a type's or function's documentation |
| `test` | Runs tests and returns results |
| `explain` | What an error code means, with a wrong and a fixed example |

### 3. Budgets on capabilities (Phase 5, with model costs in Phase 6)

Whoever grants a capability can limit it: the host when it loads a program, or code that hands a narrower grant to code it calls, such as an agent loop. Limits cover the number of calls, total time and, for `Llm`, tokens and money.

- Using a capability past its budget returns a typed error (`BudgetExceeded`) from that call, like a network failure. It doesn't crash the program, so it can be handled.
- Functions keep declaring only *what* they use (`uses Llm`), never how much. The limit is a property of the grant.
- The exact syntax is designed in Phase 5, together with scoped capabilities such as `Net("api.example.com")`, which work the same way.

### 4. Record and replay (Phase 5)

Every source of difference between runs already goes through a capability: `Llm`, `Net`, `Fs`, `Env`, `Clock`, `Random`, `Dom`. So the host can record what each capability call returned:

- `cairn run --record run.trace` saves every capability call and its result.
- `cairn replay run.trace` runs the program again with the recorded results instead of real ones. It makes no model calls and no network requests, costs nothing, and behaves exactly the same each time.
- An agent can debug a failure that happened once by replaying it as often as it needs.
- `Ffi` (untyped JavaScript) can return anything. Its results are recorded when they can be stored as data; a program that passes functions or live objects through `Ffi` can't be replayed exactly, and `cairn replay` says so.
- Phase 7's tests with recorded model calls are built on the same traces.

## Why these four

- **Holes and `cairn mcp`** change how an agent works on Cairn code: plan, then ask the compiler, then fill in. Both are cheap, because the checker already knows each expression's expected type and the query database already answers questions about a program.
- **Budgets and replay** deal with the two things that make AI programs hard to run safely: spending without limit and failing unpredictably. Cairn can offer them because its permissions already route every side effect through the host, which other languages don't do.

## Consequences

- New warning code C0231 (Phase 3), added to `docs/errors.md` when it's implemented.
- The roadmap gains two steps in Phase 3, two in Phase 5 and a model-cost budget in Phase 6.
- Traces contain whatever the program read, which can include secrets from `Env` or private data from `Fs` and `Net`. Recording has to be switched on explicitly, and trace files have to be treated like the data in them.

## Open

- Budget syntax, decided in Phase 5 together with scoped capabilities.
- The trace format, and whether traces can be edited to test "what if the model had said this".
- Ideas considered but not chosen now: contracts (`requires`/`ensures`) with generated property tests, `cairn explain` as a separate command, snapshot assertions, and doc examples that are compiled and tested.
