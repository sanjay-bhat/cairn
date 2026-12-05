# 3. Permissions

Status: v0 draft. The decision and its reasoning are in [decision 0005](../docs/decisions/0005-permissions.md); this chapter is the rules.

## The `uses` clause

```cairn
async Result<Order, NotFound> GetOrder(string id) uses Net { ... }

async Result<Review, ModelError> Triage(string text) uses Llm { ... }

int Add(int a, int b) => a + b;   // no clause: pure
```

A function without a `uses` clause can compute, allocate, and call other functions without a `uses` clause. It can't do I/O, read the time, or draw random numbers.

## Capabilities

| Capability | Grants |
|---|---|
| `Net` | Outbound HTTP and WebSocket connections |
| `Llm` | Model calls through the host's configured providers |
| `Fs` | Files: a host-chosen directory on servers, OPFS in browsers |
| `Env` | Environment variables and secrets |
| `Clock` | The current time, and timers |
| `Random` | Non-deterministic random numbers (seeded generators are pure) |
| `Dom` | The browser page |
| `Spawn` | Starting workers |
| `Ffi` | Calling untyped JavaScript through `JsValue` |
| `Db` | The project's database through `Std.Db`: reading (`Db.Read`) and changing rows (`Db.Write`, which includes reading); a grant can name tables and cap rows ([chapter 8](08-databases.md), Phase 5) |

`Console.Print` is pure: output goes to a host-provided sink and can't be read back.

## Checking rules

1. **Calls:** calling a function that uses capability *C* requires the caller to declare *C*.
2. **Lambdas** infer their capabilities from their bodies, and the enclosing function must declare them when it calls the lambda.
3. **Function types** carry capabilities: `Func<string, Task<Order>> uses Net`. A function value with more capabilities than its type allows is a compile error.
4. **Interface methods** declare capabilities in their signatures. An implementation may use fewer, never more.
5. **Top-level statements** get the capabilities declared by a `uses` line at the top of the entry file:

   ```cairn
   uses Net, Llm;

   let review = await Triage(input)?;
   ```

   A `Main` function declares them in its own clause instead.
6. **Tests and evals** declare nothing. They run with `Clock` and `Random` made deterministic, `Llm` answered from recordings, `Db` granted on a fresh database for each test (chapter 8), and `Net`, `Fs` and `Ffi` refused unless a test opts in with an attribute such as `[Allow(Net)]`.

## Error messages

Missing capabilities are errors with a fix:

```text
error[C0301]: `Summarize` calls `Llm.Ask`, which uses Llm
  --> src/summary.crn:12:18
   |
12 |     return await Llm.Ask<Summary>(prompt);
   |                  ^^^^^^^^^^^^^^^^^^^^^^^^ uses Llm
   |
help: declare it on `Summarize`
   |
 9 | async Result<Summary, ModelError> Summarize(string text) uses Llm {
   |                                                          ++++++++
```

The same error is available as JSON for tools and coding agents (`cairn check --format json`).

## At run time

- The compiler writes the program's capabilities into a custom section of the Wasm module and turns each one into a set of imports. A program that doesn't declare `Net` doesn't import any network function.
- **The host grants capabilities at load time.** If it grants fewer than the program declares, loading fails with an error that names the missing ones. Nothing fails halfway through a run.
- Hosts configure what a capability reaches: which model providers `Llm` routes to, which directory `Fs` sees, and in a later version which hosts `Net` may contact.

## Budgets

Whoever grants a capability can limit it: the host when it loads a program, or code that hands a narrower grant to code it calls, such as an agent loop. A limit can cap the number of calls, the total time, and for `Llm` the tokens and money spent (decision 0016).

- A function declares only what it uses (`uses Llm`), never how much. The limit belongs to the grant.
- A call past its budget returns a typed `BudgetExceeded` error, like a network failure, so the program can handle it.
- The syntax is designed in Phase 5, together with scoped capabilities (below), which narrow a grant the same way.

## Record and replay

Every source of difference between two runs goes through a capability, so a host can record what each capability call returned and play it back:

```text
cairn run --record run.trace app.crn
cairn replay run.trace
```

A replayed run makes no model calls or network requests and behaves exactly as the recorded one did, so a failure seen once can be reproduced as often as needed. `Ffi` results are recorded when they're plain data; a program that passes functions or live objects through `Ffi` can't be replayed exactly, and `cairn replay` says so. Traces hold whatever the program read, including secrets, so recording is off unless asked for (decision 0016).

## Tools and agents

A function marked `[Tool]` exposes its capabilities to the agent loop (chapter 5). A host can require human approval before a model triggers any tool that uses `Net`, `Fs` or `Ffi`.

## Packages

A package's manifest lists the capabilities its public API uses. The lockfile records them for every dependency, and `cairn add` and upgrades show them. An upgrade that adds a capability fails until it's approved (decision 0008).

## Not in v0

- Scoped capabilities: `Net("api.example.com")`, `Fs("./data")`. The syntax is reserved, and is designed with budgets in Phase 5.
- Capability polymorphism: a higher-order function that uses "whatever its argument uses".
- User-defined capabilities.
