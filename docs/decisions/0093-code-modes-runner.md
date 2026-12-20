# 0093: Code mode's runner: tools as capabilities, refusal before running, steps and replay

- Status: accepted (v0)
- Date: 2026-12-20

## Context

[Decision 0090](0090-the-wedge.md) made code mode's first cut Phase 5's first milestone, and [decision 0092](0092-phase-5-plan.md) put a gate before it: models had to write code-mode programs in Cairn nearly as well as in TypeScript. The gate was met on 20 December 2026 (Cairn 96% first try against TypeScript's 100%, over two models), so the runner is built. This record is its design.

In code mode a model writes a small program that calls tools, in place of calling them one at a time. Every product that does this runs the program in a sandbox and finds out what it does by running it. What Cairn adds is the part before: the program is checked, what it can reach is known, and one that reaches past what it was granted never starts.

Most of what the runner needs exists. The npm package compiles in-process ([decision 0086](0086-milestone-7-scope-and-order.md)). A binding to a JavaScript function is checked where every value lands, an `async extern` waits for a promise, and a program reaches only the modules its host hands it ([decisions 0069](0069-bindings-checked.md) to 0071 and [0085](0085-bindings-fourth-cut.md)). `cairn why` finds the chain of calls that reaches a capability. `Std.Json` reads text strictly into a type. What is new: a capability a file declares, tools generated as Cairn declarations, a count of steps, and a trace.

## Options

Four questions went to the maintainer, each with two answers.

1. **How fine a tool's permission is.** One capability for each tool, grouped under its server; or two for each server, read and write, sorted by the server's own "read-only" hint.
2. **When a tool's definition is read.** Once, into a file the project keeps, pinned by a hash; or from the server at every run.
3. **A program that leaves out a `uses`.** Refused, with the line to add; or filled in by the runner.
4. **What a run hands back.** What the program printed and how it ended; or a typed value as well.

## Decision

The maintainer chose the first answer to each, on 20 December 2026. The rest is the builder's.

### 1. A tool is a capability of its own

A file can declare a capability that is a narrower one of the language's, as [decision 0045](0045-ten-features-from-two-researches.md) designed for packages. The first cut builds that for tools:

```cairn
capability Tracker.Search : Tool;
capability Tracker.Label : Tool;
```

- **`Tool`** is a new capability of the language: calling a tool the host handed the program. Nothing is declared `uses Tool` by hand; it is what every tool's capability is a narrower one of.
- **The dot rule holds** (chapter 3): `Tracker` covers `Tracker.Search`, so a `uses` clause or a grant can name one tool, a server's tools, or, with `Tool`, all of them.
- **A grant is still an import the program never receives.** Three things hold a program to its grant, any one of which is enough: the compiler refuses a call its caller's `uses` doesn't cover; the runner refuses, before making an instance, a program whose `uses` goes beyond the grant; and the instance is handed only the functions of the tools granted.

### 2. Tools are generated as Cairn declarations, once, and pinned

`cairn tools <server> <tools.json>` (and `declareTools` in the npm package) turns a server's tool list, as MCP's `tools/list` gives it, into one Cairn file the project keeps and reviews:

```cairn
// cairn:tools tracker 2026-12-20 (generated from the server's tool list: regenerate, don't edit)
capability Tracker.Search : Tool;
capability Tracker.Label : Tool;

public record Issue(long Id, string Title, List<string> Labels, bool Open);

public opaque record Tracker() {
    /// Search issues by state: "open", "closed" or "all".
    /// The server says: reads only.
    public static async Result<List<Issue>, ToolError> Search(string state) uses Tracker.Search { ... }

    /// Add a label to an issue.
    public static async Result<bool, ToolError> Label(long id, string label) uses Tracker.Label { ... }
}
```

- **Names:** a tool `search_issues` of a server the host calls `github` is `Github.SearchIssues`, under the capability of the same name. Two tools whose names come out the same are refused when generating, with both.
- **Parameters** come from the tool's input schema: a required property is a parameter, one that isn't is a `T?` parameter that defaults to `None`, passed by name (`perPage: 50`).
- **Types:** `string`, `long` for an integer, `double`, `bool`, `List<T>` for an array, a generated record for an object with named properties. Anything the first cut doesn't map (a choice of shapes, an object of any keys, a schema that names itself) is a `string` holding JSON text, which the program reads into a type of its own with `Json.Read<T>`.
- **Results:** a tool with an output schema gives that type; one without gives the text it returned, as a `string`. A tool that says it failed gives `Err(ToolError.Failed(message))`.
- **Arguments and results cross as JSON**, read strictly where they land, as `Std.Json` reads: an answer that doesn't fit its declared type is `Err(ToolError.Malformed(path, wanted, found))` and never reaches the program as a value.
- **`ToolError`** is a type the language declares, as `JsError` is: `Failed(string Message)`, `Malformed(string Path, string Wanted, string Found)` and `BudgetExceeded(string Capability, int Limit)`.
- **Pinned:** the file records a hash of each tool's whole definition (its name, description, schemas and hints). When the host passes the server's live list, a tool the program reaches whose definition no longer matches is refused before anything runs, naming the tool and the day it was pinned. A tool the program doesn't reach isn't compared, so a server may add tools. This is [decision 0068](0068-lessons-from-javascript-and-python-security.md)'s item 14.
- **What the server says of itself is shown as its word.** A description is a doc comment; a hint that a tool only reads is a line that begins "The server says". Neither decides anything.
- **A plain function is a tool too:** a host hands over JavaScript functions with a tool list it wrote, and no MCP server is needed.

### 3. A program is ordinary Cairn, and says what it uses

A code-mode program is one entry file: declarations, statements, and a `uses` line.

```cairn
uses Tracker.Search, Tracker.Label;

let open = (await Tracker.Search("open"))?;
var labelled = 0;
foreach (issue in open) {
    if (issue.Title.ToLower().Contains("crash") && !issue.Labels.Contains("bug")) {
        (await Tracker.Label(issue.Id, "bug"))?;
        labelled += 1;
    }
}
Console.Print($"Labelled {labelled} of {open.Count} open issues.");
```

- **A missing `uses` is an error, with the line to add** (the maintainer's choice). The runner changes nothing in a program: the compiler's fix for it is a suggestion, not one it is certain of, and a runner that filled it in would make code-mode Cairn a dialect. Safety doesn't rest on it; the grant decides what runs.
- **No `extern`.** A program binds no JavaScript of its own: one that declares an `extern` is refused.
- **Tools are all it is granted.** The first cut grants no other capability: no network, clock, randomness or files but through a tool. So a run is decided by the program's text and its tools' answers, which is what makes replay exact.
- **It prints what it has to say** (the maintainer's choice). The run's result is what the program printed, up to a limit, and how it ended. A typed value is left for later.

### 4. Checking, and refusing before anything runs

`check` compiles the program and returns the compiler's errors with their fixes, as `cairn check` does, and a **reach report**: each tool the program can call, the lines that call it, whether a call is inside a loop, and what the server says of the tool. A host shows that to a person, or holds it to a policy, and grants what was approved.

`run` then ends in one of five ways, and in the first two nothing of the program has run:

| Outcome | What happened |
|---|---|
| `errors` | The program doesn't check: the errors, with their fixes |
| `refused` | It checks, and reaches a tool its grant doesn't cover (each one, with the line that needs it), declares an `extern`, or reaches a tool whose pinned definition has changed |
| `finished` | It ran to its end |
| `panicked` | It stopped itself: the message, and the frames with their lines |
| `budget` | A limit was reached: which, and for steps the line |

- **Checking never runs the program** (decision 0068, item 14), and runs under the same limits of time and memory as a run.

### 5. Budgets

A run is given a budget, and every limit is the host's, never the program's:

- **Steps.** The compiler, asked to, counts the program's own control flow: one step at each entry to a function or a lambda the program wrote, and one at each turn of a loop. At the limit the program stops. **The count depends only on the program and what its tools answered**: not on time, the host, or the engine. A runaway program stops at the same step on every run, and a replay ends where its recording did.
- **Calls.** A limit on calls for a capability, a tool's or a server's. A call past it isn't made and gives `Err(ToolError.BudgetExceeded(...))`, so a program can say how far it got.
- **Time, memory and output.** Wall time for the whole run, a cap on memory, and a cap on what is printed.
- **What steps don't count:** work inside one call of the standard library, such as sorting a long list. Time and memory bound that. What the count costs is measured before it is promised, on the speed benchmarks.

### 6. Where it runs

- **In a worker by default**: a worker thread in Node, with its memory capped, and a web worker in a page. The host's thread is never blocked, and the limits of time and memory hold inside a single library call, since the host ends the worker. Tool calls cross to the host as messages.
- **Inline**, in the host's own thread, for hosts with no workers. There steps, calls and output are limited and time and memory are not, and the runner says so.
- **Edge workers** wait for the spike decision 0090 asks for: a worker may not compile WebAssembly from bytes.

### 7. The trace, and replay

With `record`, a run keeps a trace: the compiler's version, a hash of the program, the pinned hash of each tool it reached, the grant and the budget, then each tool call in order (the tool, its arguments and its answer as JSON, and the step it was made at), and how the run ended, with its count of steps and a hash of what it printed.

- **Replay runs the program with its tools answered from the trace**, and calls nothing. The nth call has to be the recorded tool with the recorded arguments; if it isn't, replay stops and says where the two parted.
- **A stale trace is refused** ([decision 0089](0089-research-batch-three.md), A-S3): a program or a reached tool that isn't the one recorded, saying what changed. A host may ask to replay a changed program against recorded answers, to try a fix.
- **Recording is off unless asked for**: a trace holds whatever the tools returned.
- **It is the first cut of Phase 5's trace**, with a version in it. Milestone 3 widens it to every capability, seals it, and gives each write a key.

### 8. The npm package

`cairn-lang/codemode` is the runner:

```ts
const runner = await createRunner({
  tools: { tracker: { declarations, call: fromMcp(client) } },   // or `functions: { search: async (args) => ... }`
});
runner.signatures;                       // what a model is shown: each tool's signature and doc comment
const checked = await runner.check(code);          // errors with fixes, and the reach report
const result = await runner.run(code, {
  grant: ["Tracker.Search", "Tracker.Label"],
  budget: { steps: 1_000_000, calls: { "Tracker.Label": 20 }, ms: 30_000, memoryMb: 256, output: 16_000 },
  record: true,
});                                      // { outcome, output, reach, steps, calls, trace, ... }
await runner.replay(code, result.trace); // the same again, with nothing called
```

- **No dependencies, as the package has none.** `fromMcp` takes any object with `listTools` and `callTool`, which an MCP client has, and names no package.
- **A primer goes with the signatures.** The gate taught Cairn with four chapters of the spec, about 20,000 tokens an attempt. The runner's primer has to do it in a fraction of that, and is held to the gate: the same tasks, with first tries still within the bar.

## Why

- **One capability for each tool** because the report a person approves should name what a program can do, and a server's "read-only" hint is the server's claim about itself. Grouping by the dot rule keeps a grant short where a host trusts a whole server.
- **Pinned** because a tool's description and schema are what the model reads and what the program is checked against. A server that changes them after review is the "rug pull"; a hash turns that into a refusal that names the tool.
- **Strict about `uses`** because there is one Cairn. The gate's programs were given their `uses` clause; whether models write the entry file's line unprompted is unmeasured, and the gate's tasks will measure it under the runner's own primer.
- **Printed output** because that is what a model reads next, and every other outcome is already typed.
- **Steps that count the program's control flow, not the engine's work**, because the promise is "the same step on every run". A count of instructions would vary with the compiler's version, and one that counted inside the library would vary with a hash's seed.
- **JSON at the tool's edge** because that is what a tool call is, and it makes the trace the exact text that crossed.
- **A worker by default** because a limit that only holds between the program's own steps is half a limit.
- **No other capability in the first cut** because exact replay then needs no recording of clocks or chance, and a program that needs the time can be handed a tool that tells it.

## Consequences

- The language gains `capability Name.Part : Parent;`, the capability `Tool`, and the type `ToolError`. Chapter 3 moves "capabilities a package declares" out of "Not in v0" for files of a project; a package's, with `public`, still come with packages.
- `cairn build` gains a count of steps a host can ask for, and a built module says each declared capability's parent, so a grant of `Tool` covers it.
- `cairn tools`, in the native command and the npm one; `cairn-lang/codemode` in the package.
- `cairn init --agent` leaves a generated tools file's doc comments out of `AGENTS.md`: they are a server's text, and that file is read as instructions (the security audit's 4-16).
- An example, `examples/16-code-mode/`, is decision 0090's demonstration: an issue tracker's tools, a task, and an issue that carries an instruction. It joins CI with the runner.
- Built in this order, each with its tests: declared capabilities and `Tool`; the generator; the count of steps, measured; the runner, with its worker and its limits; the trace and replay; the primer, held to the gate; then the spike on edge workers and the comparison with TypeScript and Monty.

## What the first cut doesn't do

- **It doesn't stop a granted tool being misused.** A program granted `Tracker.Close` can close every issue its budget of calls allows. Approving each call is `Manager`'s (milestone 8).
- **It doesn't follow data between tools.** A program granted a tool that reads and one that sends can send what it read. Tags on values are Phases 5 to 7 (decision 0045).
- **It doesn't bound a program before running it.** The reach report says a call is inside a loop; refusing a program that may call a writing tool an unknown number of times is [decision 0072](0072-serving-state-and-caches.md)'s item 18, in Phase 6.

## Open

- The budget's defaults, set when built from what the gate's programs use.
- Whether an integer the schema bounds within 32 bits is an `int`.
- A schema's choice of fixed strings as an enum, which needs a case to carry another name in JSON.
- A typed value as a run's result.
