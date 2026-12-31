# 3. Permissions

Status: v0 draft. The decision and its reasoning are in [decision 0005](../docs/decisions/0005-permissions.md); this chapter is the rules.

## The `uses` clause

<!-- unchecked: a fragment: assumes `Order` -->
```cairn
async Result<Order, NotFound> GetOrder(string id) uses Net { ... }

async Result<Review, ModelError> Triage(string text) uses Llm { ... }

int Add(int a, int b) => a + b;   // no clause: pure
```

A function without a `uses` clause can compute, allocate, and call other functions without a `uses` clause. It can't do I/O, read the time, or draw random numbers.

The clauses have been read since Phase 1, and `cairn check` holds every program to the rules below since Phase 4's milestone 6, before the first binding that does I/O ([decision 0048](../docs/decisions/0048-uses-checked-and-the-first-bindings.md); what building it settled is [decision 0061](../docs/decisions/0061-the-uses-check-as-built.md)). What the module says of itself and what the host grants ([At run time](#at-run-time)) are [decision 0063](../docs/decisions/0063-what-a-run-is-granted.md).

## Capabilities

| Capability | Grants |
|---|---|
| `Net` | Outbound HTTP requests, to the hosts a grant names or to any public one ([At run time](#at-run-time)). The library opens no WebSocket yet: a program that needs one binds JavaScript's |
| `Serve` | Answering HTTP requests the host hands the program ([chapter 7](07-runtime.md#serving-http)). Being reached is a different risk from reaching out, so neither includes the other |
| `Llm` | Model calls through the host's configured providers |
| `Agent` | Running tools a model picks ([chapter 5](05-ai.md#agents)): `Agent.Run` and `Chat` need it beside `Llm`, and `Mcp.Answer`, whose model is somebody else's, alone. What each tool may do is what it uses, declared by whoever names it |
| `Fs` | Files, in the folders a grant names, through `Std.Fs`: reading them (`Fs.Read`) and changing them (`Fs.Write`). `Fs` is both, and neither of the two includes the other ([chapter 7](07-runtime.md#files)) |
| `Stdin` | Reading what is typed or piped into the program, `Console.ReadLine()` and `Console.ReadAll()` ([chapter 7](07-runtime.md#what-a-program-is-handed)) |
| `Env` | The settings and secrets the host names, one by one ([chapter 7](07-runtime.md#settings-and-secrets)). Having a secret isn't reading it |
| `Reveal` | Reading a secret as text, `key.Reveal()`. No other capability covers it |
| `Clock` | The current time, and timers |
| `Random` | Non-deterministic random numbers (seeded generators are pure) |
| `Dom` | The browser page, pointed only at its own site: an address on another site, in anything that loads or sends one, needs `Net` too |
| `Spawn` | Starting workers |
| `Ffi` | Untyped JavaScript: turning a `JsValue` into a Cairn value, a member of a host object bound outside the standard library, and a global of the host |
| `Tool` | Calling a tool the host handed the program, such as an MCP server's. Each tool has a capability of its own, a narrower one of `Tool` ([Capabilities a file declares](#capabilities-a-file-declares), [decision 0093](../docs/decisions/0093-code-modes-runner.md)) |
| `Db` | The project's database through `Std.Db`: reading alone is `Db.Read`, and changing rows needs `Db`, which reads too; a grant that names tables or caps rows comes later ([chapter 8](08-databases.md)) |
| `EveryOwner` | Reaching the rows of every owner, in a table that has one, without saying whose ([chapter 8](08-databases.md#whose-rows)). `Db` doesn't cover it |

`Console.Print` is pure: output goes to a host-provided sink and can't be read back. So is `args`: whoever starts the program handed it over. Reading the input is neither, since somebody else wrote it.

## Capabilities a file declares

Built in Phase 5's first milestone ([decision 0093](../docs/decisions/0093-code-modes-runner.md), from [decision 0045](../docs/decisions/0045-ten-features-from-two-researches.md)), for tools, whose capabilities and functions `cairn tools` generates ([chapter 5](05-ai.md#code-mode)).

<!-- unchecked: a fragment: the function `Tracker.Search` is a tools file's, which `cairn tools` generates (decision 0093) -->
```cairn
capability Tracker.Search : Tool;
capability Tracker.Label : Tool;

async Result<int, ToolError> CountOpen() uses Tracker.Search {
    let open = (await Tracker.Search("open"))?;
    return Ok(open.Count);
}
```

- A file declares a capability with a name of two parts or more and, after the colon, the capability of the language it is a narrower one of. Whatever is granted or declared for the wider one covers it: a function that declares `Tool` may call one that uses `Tracker.Search`.
- The dot rule holds for a declared name as for the language's: `Tracker` covers `Tracker.Search` and `Tracker.Label`, in a `uses` clause and in a grant, and needs no declaration of its own.
- A declared capability is seen by the whole project. In a package, `public` offers it to those who use the package: `public capability Stripe.Refund : Net;` ([below](#packages)). Without the word it is the package's own (C0246), and no `public` function of it may use it (C0247). A package's capabilities begin with its namespace (C0279), so, with one parent to a group, all of them are narrower ones of the same: `Rates.Read : Net` beside `Rates.Keep : Fs` is refused, since `uses Rates` would be both. What isn't of that kind, a package uses by the language's own name.
- **It stands for the one it is narrower than, where it is declared:** in the project or the package that has it, a function that says `uses Stripe.Refund` may do what `uses Net` may, and whoever calls that function needs `Stripe.Refund` ([decision 0146](../docs/decisions/0146-what-a-package-may-do.md)). It doesn't for `Ffi`, `Tool`, `Agent`, `Reveal` and `EveryOwner`: those are declared by their own name wherever they are used.
- A name of one part, one whose first part is the language's (`Net.Mine`), a parent that isn't the language's, the same name twice, and two parents in one group are each an error (C0279). `Agent` and `EveryOwner` came after v0.1.0, so a project may have a group of either name: `Agent` where it opens no `Std.Agents`, and `EveryOwner` anywhere, which is then the project's name and lifts nothing.
- **A tool's capability is declared by the file generated from its server's tool list** (`cairn tools`, [chapter 5](05-ai.md#code-mode)): one for each tool, each a narrower one of `Tool`, so that a grant names exactly the tools a program may call.

## Checking rules

1. **Calls:** calling a function that uses capability *C* requires the caller to declare *C*.
2. **Lambdas** infer their capabilities from their bodies. Calling one needs them, as calling any function does. A lambda written where a function type is wanted takes that type's clause when it uses no more than it, so `[() => 1]` is a `List<Func<int> uses Net>` where one is wanted.
3. **Function types** carry capabilities: `Func<string, Task<Order>> uses Net`. A function value with more capabilities than its type allows is a compile error, except for a borrowed parameter (below).
4. **Interface methods** declare capabilities in their signatures. An implementation may use fewer, never more.
5. **Top-level statements** get the capabilities declared by a `uses` line at the top of the entry file:

   ```cairn
   uses Net, Llm;

   let review = await Triage(input)?;
   ```

   A `Main` function declares them in its own clause instead.
6. **Tests and evals** declare nothing. They run with `Clock` and `Random` made deterministic, `Llm` answered from recordings or, in a `[Hostile]` test, by a stand-in for a model that was taken over (chapter 5), `Db` granted on a fresh database for each test (chapter 8), `Fs` on a folder of its own ([chapter 7](07-runtime.md#files)), and every other capability refused (`Net`, `Serve`, `Stdin`, `Env`, `Dom`, `Spawn`, `Ffi`) unless a test opts in with an attribute such as `[Allow(Net)]`, which takes one capability or several. A test with `[Replay]` has `Net` and `Env` too: its requests are answered from its recording ([chapter 5](05-ai.md#tests-with-recorded-web-calls)), and nothing leaves it.

Smaller rules:

- A `uses` clause names capabilities that exist, the language's or ones the project declares, each once; an unknown name is an error, and so is one that the clause has named already ([decision 0143](../docs/decisions/0143-what-else-0-2-refuses.md)).
- A capability with a dot is a narrower one of the name before the dot: a function that declares `Db` may call one that uses `Db.Read`, and not the other way round. There was a `Db.Write` until `0.2` ([decision 0141](../docs/decisions/0141-what-0-2-breaks.md)): how many rows an `update` changed says what was there, so writing alone can't be held to.
- Declaring a capability the body doesn't use is a warning, with a fix that removes it. An interface's method, an `extern` and a function with a hole in it are left alone. The entry file's `uses` line is held to the same; a capability one of the file's tests or evals uses isn't called unused.
- Where a value may be either of two functions, it needs what either does: the branches of an `if` or a `match`, and the items of a list nobody gave a type.
- A local function declares what it uses, as any function does.

## Code that declares nothing

Only a function, a method and the entry file's statements have somewhere to write a `uses` clause. Code that runs without being called by name uses nothing:

- a property;
- a constructor;
- the value a field starts with, and a field's default value;
- a constant's value (a top-level `let` of a source file, chapter 6);
- a `ToString()` and a `CompareTo(other)` method, which the language calls itself: wherever a value is printed or put in a string, and wherever two are compared or a list is sorted. A `uses` clause on one is an error.

A parameter's default value is part of its function, which declares what the value uses. A class that needs a capability to be made is made by a function that declares it:

<!-- unchecked: a fragment: assumes `Store` -->
```cairn
class Pages {
    Store store;
    int size;

    public Pages(Store store, int size) {
        this.store = store;
        this.size = size;
    }
}

Pages Open(Store store) uses Db.Read => Pages(store, store.Count("pages"));
```

## Functions passed as arguments

<!-- unchecked: a fragment: assumes `Repo` -->
```cairn
async List<Repo> LoadAll(List<string> names) uses Net {
    return await Task.All(names.Select(n => Load(n)));   // Select declares nothing
}
```

- **A parameter whose type is a function type with no `uses` clause is borrowed**, wherever a parameter is written: on a function, a method, a lambda, an interface's method, or inside a function type (the first `Func` in `Func<Func<int, int>, int>`). The function it is given may use anything, and the call needs of its caller whatever that function uses. `LoadAll` needs `Net` because the lambda it gives `Select` does.
- **Every mention of a borrowed function is one of two things**, wherever it is written, a lambda's body included: the function being called, `f(x)`; or an argument, as it is, to another borrowed parameter. Anything else keeps it and is an error with a fix: storing it in a field, a `let` or a collection; returning it, from the function or from a lambda (`() => f`); wrapping it (`Some(f)`, a tuple, a record); passing it to a parameter that isn't borrowed, a parameter of a generic type `T` included.
- **A lambda that mentions a borrowed function is borrowed too**, and the same two rules hold for every mention of it. A local function can be kept, so it can't use one: it takes the function as a parameter of its own.
- **Only the outermost `uses` is relaxed.** The parameter and result types of a borrowed function are checked exactly.
- **Type arguments must match in `uses` exactly.** Rule 3's "fewer fit where more are allowed" holds where one function value is passed or assigned; `List<Func<int>>` and `List<Func<int> uses Net>` are different types, and neither fits the other. A generic parameter `T` given a lambda takes the lambda's exact type, `uses` and all.
- **Borrowed is read from the signature alone**, never from a body, so it is part of what other files are checked against (chapter 6) and can't change without the signature changing.
- **A function type anywhere else means exactly what it says**, by rule 3: in a field, a `let`, an element or a result. The fields of a record and a class, and of an enum's case, are never borrowed, so what a constructor is given is kept:

  ```cairn
  class Cache {
      Func<string, Task<Repo>> uses Net loader;    // whoever calls it needs Net
  }
  ```

- **To keep a function it is given, a function writes what that function uses on the parameter's type**, and the type is then exact: the argument may use that or less, and calling it needs that of whoever calls it. For a function that uses nothing the clause is `uses Nothing`, a name only a function type's clause takes:

  ```cairn
  SortedList<T> Sorted<T>(Func<T, T, int> uses Nothing compare) => SortedList(compare);
  ```

- An interface's method is read the same way, and so is every body that implements it, a default body included.
- For an `async` function the call lasts as long as its task or its stream (chapter 4).
- A function handed to JavaScript through a binding is borrowed in the same way, and the loader holds JavaScript to it ([chapter 7](07-runtime.md#javascript-interop)).

So every piece of I/O happens under a function that declared it, or in work such a function started. A function without `uses` starts no I/O of its own; given no function, task or stream that uses something, and reaching no top-level value that changes, it is pure. A function that writes a top-level `var`, changes or reads a top-level value of a type that can change (a class, `List`, `Map`, `Set`, `Deque` or `Buffer`), or calls one that does, keeps state: the checker works this out from the calls as it does `uses`, those nothing writes (a `ToString` in an interpolation, a constructor, a method behind an interface) among them, and counts as state what it can't see into (a function value or an interface's value that isn't given a lambda, a function's name or a value that can't change where it is declared), and a handler given to `Http.Serve`, a `[Durable]` function, a `[Tool]` and compile-time evaluation refuse it ([decision 0072](../docs/decisions/0072-serving-state-and-caches.md); built in milestone 6). The entry file's own statements may still change top-level values. A `Task` and a `Stream` are work somebody holding the capability already asked for: waiting for one, or taking a stream's next item, needs nothing, and chapter 4 keeps each inside the scope of the function that asked.

A list of functions isn't borrowed, nor an optional one. A `Tool` (chapter 5) is charged where its name is written, to whoever writes it there. Its type doesn't say what it uses, so whoever runs tools a model picks declares `Agent`, which is held by these rules like any capability: a function type without it can't hold an agent, wherever its tools came from ([decision 0125](../docs/decisions/0125-an-agent-and-when-it-asks.md)).

## Error messages

Missing capabilities are errors with a fix:

```text
error[C0261]: `Summarize` calls `Llm.Ask`, which uses Llm
  --> src/summary.crn:12:18
   |
12 |     return await Llm.Ask<Summary>(prompt);
   |                  ^^^^^^^^^^^^^^^^^^^^^^^^ uses Llm
help: declare it on `Summarize`
 9 | async Result<Summary, ModelError> Summarize(string text) uses Llm {
```

A fix is shown with the lines it changes, as it would leave them, unless its words say it all ("insert `;`") or it is long ([decision 0122](../docs/decisions/0122-a-fix-shows-the-line-it-writes.md)).

The same error is available as JSON for tools and coding agents (`cairn check --format json`).

| Code | Says |
|---|---|
| C0261 | A call needs a capability its caller doesn't declare. The fix writes it: on the function, or in the file's `uses` line |
| C0262 | A name that isn't a capability or is in the clause twice, `Nothing` out of place, or a `uses` clause on a type that isn't a function |
| C0263 | A function uses more than the type wanted allows, or two types differ in what the function types inside them use |
| C0264 | A borrowed function is kept. The fix writes `uses Nothing` on the parameter's type |
| C0265 | An implementation uses more than its interface's method |
| C0266 | A warning: a capability declared and not used. The fix removes it |
| C0267 | A test or an eval needs a capability tests aren't given. The fix writes `[Allow(...)]` |
| C0268 | Code that declares nothing needs a capability |

Until the standard library's own files declare what they use, the compiler holds a table for its namespaces: `Http.Serve` uses `Serve` and the rest of `Http` uses `Net`; `Llm`, `Agent`, `Chat` and `Score.Judge` use `Llm`; `Dataset` uses `Fs`, except in a test or an eval, where the runner reads it ([chapter 5](05-ai.md)); `Time` uses `Clock`; `Random` uses `Random`; `Dom` uses `Dom`. A call the compiler can't yet see into, a method of a value one of those gave back, is charged nothing.

## At run time

- The compiler writes the program's capabilities into a custom section of the Wasm module, `cairn.uses`, one to a line, and turns each one into a set of imports. For each one the project declared, used or not, a second section, `cairn.parents`, says what it is a narrower one of (`Tracker.Search Tool`), so that a host granting `Tool`, or the group `Tracker`, covers it. A program that doesn't declare `Net` doesn't import any network function. The list is the entry file's `uses` line and `Main`'s clause, and for a library the clauses of its exported functions; a capability a wider one in the list covers is left out (`Db` and not `Db.Read`).
- **The host grants capabilities at load time, and grants nothing it isn't told to** ([decision 0063](../docs/decisions/0063-what-a-run-is-granted.md)). If it grants fewer than the program declares, loading fails with an error that names the missing ones, and a host that runs from a command line exits with code 2. Nothing fails halfway through a run. A grant covers what is narrower, as a `uses` clause does: `Db` grants `Db.Read`.
- **`cairn run` is a host like any other.** It grants nothing by default: `cairn run --grant Net app.crn` grants a capability (the flag can be given more than once, or with a list, `--grant Net,Db.Read`), and so does `[run] grant = ["Net"]` in a project's manifest ([chapter 6](06-modules-and-packages.md#a-package)); the two add up. A program a run doesn't grant enough is refused before it is started, with the command that would run it. A built program started directly takes the same flag: `node app.mjs --grant Net`. The flag names a capability, the language's, one that the program declares, or a group of those; for anything else nothing is run ([decision 0143](../docs/decisions/0143-what-else-0-2-refuses.md)).
- **`cairn test` gives every test its six** with no flag: `Clock`, `Random`, `Llm`, `Db` and `Fs`, each a stand-in, and `Agent`, whose tools may use what the test may. (A project with a group of its own called `Agent`, from before there was one, allows it by name.) A test's `[Allow(Net)]` asks for more, and the run has to grant it, with `cairn test --grant Net` or `[test] grant = ["Net"]`. A grant that names hosts or settings holds its tests to them, as it holds a run: a test says `[Allow(Net)]`, and `--grant "Net(localhost:8080)"` says which host, a server on this machine included. A test that asks for a capability the run doesn't grant isn't run: it is named in the report with the flag that would run it, counted in the summary (`"status": "not_run"` and a top-level `"not_run"` in `--format json`), and doesn't fail the run. Nothing else in the file gets what it asked for: whatever calls for it, the file's own statements among them, is stopped there.
- `cairn mcp`'s `run` grants nothing and has no way to.
- **A grant of `Net` can name hosts** ([decision 0100](../docs/decisions/0100-a-key-is-used-not-read.md)); the program says `uses Net` whichever they are.

  | Grant | Reaches |
  |---|---|
  | `Net(api.example.com)` | That host, at the port of `http` or `https` |
  | `Net(*.example.com)` | Every name under it, and not `example.com` itself |
  | `Net(localhost:8080)`, `Net(localhost:*)` | That host at one port, or at any |
  | `Net` | Any public host |

  This machine, private networks and the addresses where a cloud answers a machine about itself are refused, however they are spelled, unless a grant names that very host. The address a name leads to is checked as the connection is made, so a public name for a private address is refused too; the exception is a cloud's own, which only a grant of the address reaches. Every redirect is held to the same rules. The program gets `HttpError.Refused`, whose text says what to grant. In a shell the parentheses need quotes: `--grant "Net(api.example.com)"`.
- **`Env` is granted by name only,** `Env(PORT)`; plain `Env` isn't a grant. A secret is named with where it may go, `cairn run --secret STRIPE_KEY=api.stripe.com` or `[run.secrets]` in the manifest, and naming it is the grant ([chapter 7](07-runtime.md#settings-and-secrets)).
- **`Llm` can be granted for one model,** by the name the run gives it: `Llm(fast)`. `Llm` alone is every model the run names, with `--model` or `[llm.<name>]` in the manifest ([chapter 5](05-ai.md#models-and-providers)). Neither gives the program `Net`, or the key.
- **`Fs` is granted by folder** ([decision 0132](../docs/decisions/0132-files-arguments-and-input.md)): `--grant "Fs.Read(./data)"` lets the program read what is in `data`, `Fs.Write(./out)` make, change and take away what is in `out`, and `Fs(./shop)` both. The folder is found from the project's, or from where the command is run for a program that is one file, and it has to be there. One to read and one to write are enough for a program that says `uses Fs`. Plain `Fs` lets a binding of the program's own say `uses Fs`, as it did in v0.1, and names no folder: a program that uses `Std.Fs` is refused with it. The other way round, a folder's grant also lets such a binding run, and its JavaScript isn't held to the folder. What a grant to write may not hold, and what a program can't reach inside a folder, is in [chapter 7](07-runtime.md#files).
- **`Stdin` is refused with `--listen stdio`,** where the program's input is an agent's messages.

## Budgets

Whoever grants a capability can limit it: the host when it loads a program, or code that hands a narrower grant to code it calls, such as an agent loop. A limit can cap the number of calls, the total time, and for `Llm` the tokens and money spent (decision 0016).

- A function declares only what it uses (`uses Llm`), never how much. The limit belongs to the grant.
- A call past its budget returns a typed `BudgetExceeded` error, like a network failure, so the program can handle it.
- The syntax is designed in Phase 5, together with scoped capabilities (below), which narrow a grant the same way.

Phase 5's first milestone builds the first of these, for a program a host runs in code mode ([chapter 5](05-ai.md#code-mode), [decision 0093](../docs/decisions/0093-code-modes-runner.md)):

- **Steps.** The compiler, asked to, counts the program's own control flow: one step at each entry to a function or a lambda the program wrote, and one at each turn of a loop. At the host's limit the program stops. The count depends only on the program and on what its tools answered, never on time, the host or the engine, so a program that runs away stops at the same step on every run. Work inside one call of the standard library isn't counted; limits of time and memory bound it. Built: `cairn build --steps` makes a module that counts, which exports `cairn.steps`, the steps left, for its host to set (`instantiate({ steps })`, and `stepsTaken()` after); `cairn run --steps 1000000` runs one with that many and says how many it took. Entering the program is its first step. With none left, the next stops it, reported as `error: the program took all N of its steps` with the line, exit code 1. A module built without `--steps` counts nothing and costs nothing, and a host that asks it to keep to a number is refused. Measured on the speed benchmarks (20 December 2026): up to 11% slower on the tightest loops, nothing measurable elsewhere, and modules 4 to 6% larger.
- **Calls.** A limit on the calls of a tool's capability, or of a server's. A call past it isn't made, and gives `Err(ToolError.BudgetExceeded(capability, limit))`. The arguments of a run's calls have a limit between them too; one that would pass it isn't made, and gives `Err(ToolError.Failed(why))`.
- **Time, memory and what is printed**, each with a limit the host sets. A program's objects and its buffers (`Bytes`, `Buffer<T>`) are each held to the one for memory.

## Record and replay

Every source of difference between two runs goes through a capability, so a host can record what each capability call returned and play it back:

```text
cairn run --record run.trace app.crn
cairn replay run.trace
```

A replayed run makes no model calls or network requests and behaves exactly as the recorded one did, so a failure seen once can be reproduced as often as needed. `Ffi` results are recorded when they're plain data; a program that passes functions or live objects through `Ffi` can't be replayed exactly, and `cairn replay` says so. Traces hold whatever the program read, including secrets, so recording is off unless asked for (decision 0016).

**Tool calls are recorded first** (Phase 5's first milestone, [decision 0093](../docs/decisions/0093-code-modes-runner.md)). A program a host runs in code mode is granted tools and nothing else, so its run is decided by its text and what its tools answered. Its trace holds a hash of the program, the pinned hash of each tool it reached, and each call in order with its arguments and its answer; replaying it calls nothing, stops where the program and the recording part, and refuses a program or a tool that isn't the one recorded, saying what changed. The trace has a version: milestone 3 widens it to every capability. Built (20 December 2026) in `cairn-lang/codemode`: `run(code, { record: true })` gives the run's `trace` (the compiler's version, the program's hash, each reached tool's pinned hash, the grant and the budget, then each call with its arguments, its answer or its failure, a call refused by its budget included, and the step it was made at, then how it ended, its steps and a hash of what it printed), and `replay(code, trace)` runs it again answered from the trace, calling nothing, and says whether it `matches`. A replay that parts from its trace ends as `diverged`, saying which call, what was recorded there and what was asked. A trace of another program, compiler or tool definition is refused as stale; `changed: true` tries a changed program, or a newer compiler, against the recorded answers.

Decision 0045 adds to this, each built in the phase named:

- **Shadow replay** (once somebody asks for it, [decision 0131](../docs/decisions/0131-phase-7-plan.md)): `cairn replay run.trace --live Llm` answers every capability from the recording except those named, which run for real. A new model or prompt meets recorded inputs with no side effects.
- **Durable runs** (Phase 9, if work saved with the data doesn't do instead, [decision 0131](../docs/decisions/0131-phase-7-plan.md)): a `[Durable]` function saves its trace at each capability call and resumes by replaying it, after a crash or a wait of days. A function without `uses` that keeps no state is pure, so what runs between calls is the same each time; the trace holds a hash of the function's code, and resuming on changed code is an error.
- **A key for each write** (the trace format, after v0.1): the runtime gives each write a key made from the run and the call's place in it, and a resumed run doesn't send again a write that was recorded as sent.
- **Where a value came from** (not placed yet): the host tags values that came from `Net`, `Fs`, a tool or a model, and a grant's policy can refuse a tagged value at a call ("the `to` of `SendEmail` may not come from fetched content").
- **Spans** (Phases 5 and 6): the same layer emits OpenTelemetry spans for every capability call, with secrets redacted.

## Tools and agents

A function marked `[Tool]` is something a model may be given to call ([chapter 5](05-ai.md#tools)). Whoever hands it over declares all it uses, as if they had called it. Once text from outside is in an agent's conversation, each call of a tool that could change something needs a yes from the program ([chapter 5](05-ai.md#when-it-asks-first), [decision 0125](../docs/decisions/0125-an-agent-and-when-it-asks.md)).

A tool a host hands a program is the other direction: a function the program calls, under a capability of its own that is a narrower one of `Tool` ([above](#capabilities-a-file-declares)).

## Packages

A package may do what the line for it in `cairn.toml` allows, and nothing without one ([decision 0146](../docs/decisions/0146-what-a-package-may-do.md), [chapter 6](06-modules-and-packages.md#dependencies)):

```toml
[dependencies]
slugs  = { path = "../slugs" }                                              # nothing
stripe = { path = "../stripe", uses = ["Stripe.Read(api.stripe.com)"] }     # its reads, from there
charts = { path = "../charts", uses = ["Dom"], modules = ["./js/draw.mjs"] }
```

1. **What a package's code uses beyond its line can't be used** (C0329): no call of it, no value made of it, no function that the package writes on the spot and hands out, and no method by which a type of the package's is an interface's. A function that nobody may call may itself call anything, so the package builds, and the rest of it can be used.
2. **A capability is written as in a grant,** with a host, a setting, a model or a folder where it takes one. `Fs`, `Fs.Read`, `Fs.Write` and `Env` may stand alone: as far as whoever has the line may go. One of the package's own may name a host.
3. **Nobody gives more than they have.** What a package may do is what the line of each who uses it allows, within what that one may do; where several use it, all of those together. The program may do anything that its run is granted.
4. **The run holds a package to the names.** A request, a setting, a question to a model or a file that code of the package's asks for has to be in its line and in the run's grants. If it isn't, it fails as an ungranted one does (`Refused`), and says which package it was. Whose code it is goes by where it is written: a task, a stream or a function that a package starts or hands on is held as the package is, and a function that you hand a package is yours.
5. **JavaScript is allowed by its name, by the program itself.** `modules` lists the files, as the package's own `[modules]` writes them, and the npm packages that a package may bind ([chapter 7](07-runtime.md#javascript-interop)). Cairn can hold JavaScript to nothing, so a package can't allow it to another: the program needs a line for that one too. A global of the host's needs `Ffi` (C0273).

**An update that asks for more than before is refused** until you say yes ([chapter 6](06-modules-and-packages.md#packages-from-the-registry), [decision 0147](../docs/decisions/0147-getting-a-package.md)). A package's tests run only where its folder is named, and then with what its own `cairn.toml` grants them.

## Not in v0

- Scoped capabilities in a `uses` clause: `Net("api.example.com")`, `Fs("./data")`. The syntax is reserved. A grant names hosts for `Net` and folders for `Fs` ([above](#at-run-time)); in a clause they come after v0.1 ([decision 0096](../docs/decisions/0096-v0-1-ends-at-phase-5.md)).
- Named capability variables (`Func<T, U> uses C f ... uses C`). Borrowed parameters cover a function that is called and not kept; one that is kept names what it uses.
- A grant that names a declared capability with a host, `Stripe.Read(api.stripe.com)`, so that a run could allow a client's reads and refuse its refunds. A package's line in `cairn.toml` can ([above](#packages)); a run's grant is of `Net(api.stripe.com)`, which covers both.
