# 0048: `uses` is checked; a function passed as an argument is borrowed; a binding always says what it uses

- Status: accepted (v0); how an `extern class`'s members are written is amended by [0085](0085-bindings-fourth-cut.md)
- Date: 2026-12-05
- Amends: [0005](0005-permissions.md) (its "capability polymorphism ... v0 requires the caller to name them" becomes borrowed parameters; its sixth rule gains `Serve` and `Dom` among what a test refuses) and [0045](0045-ten-features-from-two-researches.md) (items 1 and 6 read "a function without `uses` is pure" as this record states it, below)

## Context

Chapter 3 has had the rules for `uses` since decision 0005, and the parser has read every clause. The checker has never enforced one: until now no Cairn program could do I/O, so there was nothing to refuse. Milestone 6 gives programs `fetch`, the page, the clock and random numbers, and the phase's plan says the rule comes no later than the first of them.

Writing the rule down for a checker showed three things chapter 3 didn't settle, and two that earlier records left for this one:

- `names.Select(n => Load(n))` passes a function that uses `Net` to a library function that declares nothing. Chapter 3 put "a function that uses whatever its argument uses" under "not in v0"; with that, the line is an error, and so is `Http.Serve(handler)` (decision 0046) for any handler worth writing.
- An `extern` binds a JavaScript function the compiler can't see into. What it may claim was never said.
- Whether serving is `Net`.
- Which host gives `Std.Db` its SQLite and its Postgres (decision 0043).
- Which bindings are the first.

## Options

**A function passed as an argument.** Borrowed, and the caller pays for what it uses; or no pass-through, so library functions take only functions without `uses`; or named capability variables (`Func<T, U> uses C f ... uses C`), general and heavy.

**Serving.** A capability of its own, or part of `Net`.

**What an `extern` may claim.** Always a `uses` clause, `Ffi` when nothing else fits; or `Ffi` on every `extern` as well as what it declares; or trusted as written, pure when it says nothing.

## Decision

Chosen by the maintainer: **borrowed, and the caller pays; `Serve` is its own capability; an `extern` always has a `uses` clause.**

### The rule is checked

Milestone 6 begins with it, before any binding that does I/O exists.

- **Chapter 3's six rules are enforced by `cairn check`**: calls, lambdas, function types, interface methods, the `uses` line of an entry file, tests.
- **A `uses` clause names capabilities that exist.** An unknown name is an error.
- **A capability with a dot is a narrower one of the name before the dot.** A function that declares `Db` may call one that uses `Db.Read`; one that declares `Db.Read` may not call one that uses `Db`.
- **Declaring more than is used is a warning, with a fix that removes it**, except on an interface's method, an `extern`, and a function whose body still has a hole.
- **What a constant's value and a field's default are worked out from uses nothing**, as today.
- **The module's list of capabilities** is everything reachable from the entry file's statements and from each exported function.
- **Codes C0260 to C0269 are kept for these errors.** Chapter 3's example showed C0301, which the compiler has since used for "not built yet".

No program that compiles today stops compiling: nothing a program can call uses anything yet.

### A function passed as an argument is borrowed

```cairn
async List<Repo> LoadAll(List<string> names) uses Net {
    return await Task.All(names.Select(n => Load(n)));   // Select declares nothing
}
```

- **A parameter whose type is a function type with no `uses` clause is borrowed**, wherever a parameter is written: on a function, a method, a lambda, an interface's method, or inside a function type (the first `Func` in `Func<Func<int, int>, int>`). The function it is given may use anything, and **the call needs of its caller whatever the argument uses**. `LoadAll` needs `Net` because the lambda it hands to `Select` does.
- **Every mention of a borrowed function is one of two things**, wherever it is written, a lambda's body included:
  1. the function being called, `f(x)`;
  2. an argument, as it is, to another borrowed parameter.

  Anything else keeps it, and is an error with a fix: storing it in a field, a `let` or a collection; returning it, from the function or from a lambda (`() => f`); wrapping it (`Some(f)`, a tuple, a record); passing it to a parameter that isn't borrowed, which includes a parameter of a generic type `T`.
- **A lambda that mentions a borrowed function is borrowed too**, and the same two rules hold for every mention of it.
- **Only the outermost `uses` is relaxed.** The parameter and result types of a borrowed function are checked exactly, so a borrowed `Func<int, Func<int, int>>` is given a function whose own result uses nothing.
- **A generic parameter is not a function type.** `Id(n => Load(n))` makes `T` the lambda's exact type, `Func<string, Task<Repo>> uses Net`; the result has that type, and calling it needs `Net`.
- **Type arguments must match in `uses` exactly.** "Fewer capabilities fit where more are allowed" (chapter 3's third rule) holds where one function value is passed or assigned. `List<Func<int>>` and `List<Func<int> uses Net>` are different types and neither fits the other, since a list can be both read and added to.
- **Borrowed is read from the signature alone.** Nothing is worked out from a body, so a file is still checked against other files' interfaces as they are written (decision 0039), and a library can't change which it is without changing its signature.
- **A function type anywhere else means exactly what it says**: in a field, in a `let`, as an element, as a result. A record's and a class's fields, and an enum case's, are never borrowed, so what a constructor is given is kept:

  ```cairn
  class Cache {
      Func<string, Task<Repo>> uses Net loader;    // whoever calls it needs Net
  }
  ```

- **To keep a function it is given, a function says what that function uses in the parameter's type**, and then the type is exact: the argument may use that or less, and calling it needs that of whoever calls it. For a function that uses nothing, the clause is `uses Nothing`:

  ```cairn
  SortedList<T> Sorted<T>(Func<T, T, int> uses Nothing compare) => SortedList(compare);
  ```

  `Nothing` is a name only a function type's `uses` clause takes. It is the one addition to what can be written.
- **An interface's method is read the same way**, and so is the body that implements it, a default body included: a parameter the interface borrows can't be kept by an implementation.
- **For an `async` function, the call lasts as long as its task or its stream** (decision 0047). A stream's `Select` is an `async Stream` function: it calls what it borrowed each time an item is asked for, and never keeps it.

What this keeps true: **every piece of I/O happens under a function that declared it, or in work that such a function started.** A function without `uses` starts no I/O of its own. Given no function, task or stream that uses something, it is pure: the same arguments give the same result, which is what replay and durable runs (decision 0045) lean on.

A `Task` and a `Stream` are work that somebody holding the capability already asked for. Waiting for one, or taking the next item from one, needs nothing; decision 0047 keeps each inside the scope of the function that asked.

### `Serve`

| Capability | Grants |
|---|---|
| `Serve` | Answering HTTP requests the host hands the program (decision 0046) |

`Http.Serve` borrows its handler for as long as it serves, so the program that serves needs what its handler uses: `uses Serve, Db.Read` for a service that reads a database and calls nothing outside.

### Bindings

- **A binding is an `extern` declaration** (chapter 7):

  ```cairn
  [Js("confetti", module: "canvas-confetti")]
  extern void Confetti(ConfettiOptions options) uses Dom;
  ```

- **`async extern`** binds a function that returns a promise. With `signal: true` in its attribute it is also handed the host's signal that the task was cancelled, as its last argument, so its work on the host can stop too. The standard library's bindings all take it.
- **An `extern` always has a `uses` clause.** Code the compiler can't see can't claim to be pure. The standard library alone may bind a function with no capability, where what it does is fixed by its arguments (hashing).
- **Outside the standard library, an `extern` names a module, or declares `Ffi`.** A name with no module is a global of the host, and a global can be anything: `fetch` under another name. So only `Ffi` reaches one.
- **A program reaches only the modules it is handed.** Each module an `extern` names is an import the host fills in, `instantiate({ modules: { "canvas-confetti": confetti } })`. The module lists them beside its capabilities, with what the bindings to each claim to use, and a module the host doesn't supply is refused when the program loads. A host that hands a module over is vouching for what its bindings claim; nothing else is.
- **What crosses is checked where it lands.** A value from JavaScript is copied into the Cairn type the binding declares, by the mapping of decision 0049, and a value of the wrong shape never reaches Cairn code.
- **How a binding fails is in its type** (decision 0041). If its result is a `Result` whose error can be made from a `JsError`, an exception or a wrong shape is its `Err`. If not, either is a panic that carries the host's message.
- **A function handed to JavaScript is borrowed like any other, and the loader holds JavaScript to it**: called after the binding's call has finished (for an `async extern`, after its promise has settled or its task was cancelled), it throws. A task such a function starts belongs to the `async` call that made the binding's call (decision 0047). A binding whose JavaScript keeps a function says so as Cairn does, with a `uses` clause on the parameter's type, and then handing one over needs those capabilities of the caller, since the host will call it on the caller's behalf.
- **A function that comes from JavaScript has a `uses` clause on its type** that covers at least the binding's own. A function type with none, in what an `extern` returns or in what it passes to a callback, is an error: it would be JavaScript callable from a function that declares nothing.
- **A host object is an `extern class`** with no fields: a handle Cairn code can hold, pass and compare. Its members are `extern` functions that take it as their first parameter, with `method: true` in the attribute to call the JavaScript method of that name on it, and `get: true` or `set: true` for a property.
- **Outside the standard library, a binding to a member declares `Ffi`.** From one JavaScript object every other can be reached (its `constructor`, and from there anything), so no narrower claim about a member can be believed. Only a call to a function a module exports can claim less, and that is the claim its host vouches for. The standard library's own bindings to the page are written and reviewed with this in mind.
- **Holding a `JsValue` needs nothing**; reading it, calling it or turning it into a Cairn value needs `Ffi`.
- **`cairn build` writes into the loader only the host functions the module imports.** A program without `Net` has a loader with no `fetch` in it.

### The first bindings (milestone 6)

| Namespace | What | Capability |
|---|---|---|
| `Std.Http` | Requests over the host's `fetch`: `Get`, `Post`, `Send`; a body as text, as a typed value, as `Bytes`, or as a `Stream<Bytes>`; cancelling a task aborts its request | `Net` |
| `Std.Http` | `Http.Serve` (decision 0046) | `Serve` |
| `Std.Time` | The time now, a clock that never goes backwards, `Sleep`, a stream of ticks, and a task's `WithTimeout` | `Clock` |
| `Std.Random` | Numbers and bytes from the host's cryptographic generator. There is no weaker one | `Random` |
| `Std.Dom` | The page and canvas, in a browser. **Events arrive as streams** (`await foreach (click in button.Clicks())`), so the standard library hands the host no function to keep. What must be settled while the browser is still delivering the event is said when subscribing (`form.Submits(preventDefault: true)`) | `Dom` |
| `Std.Crypto` | The parts that hold no key: hashing, and verifying a signature (decision 0036) | none |
| `JsValue` | Untyped JavaScript | `Ffi` |

- **A stream from the host is not pulled at its source**: clicks and server-sent events arrive whether or not anyone is asking. Each such binding says what it holds meanwhile and what happens past that: events are kept in order up to a stated number, and frames keep only the newest.
- Each is Cairn code over a few `extern` declarations of the host's own functions. The names of the members are set with milestone 3's list (decision 0041); this table is which bindings exist.
- **`Fs` and `Env` wait for Phase 5**, with scoped grants and `Secret<T>`: a program that can read any file or any variable is what those are designed to prevent.
- **In a test**, `Clock` is a clock that moves on only when every task of the test is waiting, `Random` is seeded, and `Net`, `Serve`, `Dom`, `Fs` and `Ffi` are refused unless the test allows them (chapter 3's sixth rule, with `Serve` and `Dom` added).

### Where `Std.Db` gets its database (built in Phase 5)

- **Cairn ships no database driver, and its packages depend on none.** The loader has small adapters; the engine or the client comes from the host.
- **SQLite**: the runtime's own where it has one (`node:sqlite` on Node, and what Deno offers in its place); Cloudflare's own storage on Workers, within the limits decision 0043 lists; in a browser, a SQLite built for WebAssembly that the page hands to the loader.
- **Postgres**: on a server, a client the host application hands to the loader; the adapters cover the common ones. Not in a browser.
- **`cairn run` and `cairn test`** open SQLite themselves, from what `cairn.toml` names.
- Every call on a `Db` is `async` on every host, whatever the engine underneath.

Which versions, and whether each runtime's SQLite is stable enough to promise, is checked when Phase 5 builds it.

## Why

- **Borrowing is the least that makes the ordinary line compile.** Almost every function passed as an argument is called and forgotten, and for those nothing has to be written. Swift treats closures the same way for the same reason, and states what may be done with one as a short list, which is the form taken here: a list of what is allowed can't have a gap the way a list of what is forbidden can. Two reviews each found a gap in an earlier wording (a generic parameter, then a lambda that returns what it borrowed); the rule is now about every mention, with nothing said about where the mention is.
- **Read from the signature**, because the alternative, working out from each body what it keeps, would need every body checked before any interface was known, and would let a library's API change with nothing changed in its signature.
- **The caller pays** because the caller wrote the lambda, and is the one whose `uses` a reader looks at.
- **`Serve` apart from `Net`** because they are opposite risks: one lets data out, the other lets requests in. A pull request that adds either should show which.
- **An `extern` that must say something, and may name only what the host hands it,** closes the doors through which a function without `uses` could do I/O: a binding that claims nothing, a global under another name, and a JavaScript function that comes back in with a bare type. `Ffi` on every `extern` would be more honest still, and would mark whole programs for one small library.
- **Events as streams** keep the standard library inside its own rule: a handler is a loop in a function that declares what it uses, and ends when that function does.
- **One generator, the secure one**, because a second, faster one is the one that ends up making tokens.
- **No drivers of Cairn's own** keeps the package free of dependencies (decision 0049), and lets an application use the client it already trusts.

## Consequences

- Chapter 3's "capability polymorphism" leaves "not in v0": borrowed parameters are the v0 form, and named variables stay out.
- A function without `uses` that takes a function is pure only when given a pure one. Decision 0045's durable runs, and its sorting of tools by what they do, read "pure" that way: from the call, not from the signature alone. `cairn why` prints the same chain.
- Whether a lazy stream does I/O when pulled is decided by whoever built it, not by whoever pulls.
- **A list of functions is not borrowed**, nor an optional one. `Agent(tools: [GetOrder, CancelOrder])` in chapter 5 and example 09 keeps functions that use `Net`, and chapter 5's rule for it ("the caller must declare every capability the tools use") is a third rule that this record doesn't give a general form. Phase 6 designs it before `Agent` is built. Whatever it is, it allows more than this record does, so no program that passes milestone 6's check stops passing.
- Examples 07 to 10 are checked against the rule when it lands. 08 passes as written. 07 passes `cairn check`; under `cairn test` its top-level `let` fetches before each test (decision 0024), which a test refuses, so the fetch moves into a function then. 09 waits for the item above, and 10 reads a file in an `eval` that allows no `Fs`, which is wrong today and is fixed then.
- **A package's manifest and lockfile list the JavaScript modules its bindings name, beside its capabilities** (decision 0008), and an upgrade that adds one needs approval as one that adds a capability does. Built with packages, in Phase 8.
- `Nothing` can't be the name of a capability a package declares (decision 0045).
- A hand-written `async extern` that doesn't take the signal goes on working on the host after its task is cancelled; the Cairn side has stopped.
- Decision 0043's "which host gives which" is answered in outline, and its open items about Durable Objects and PGlite stand.

## Open

- How a value that holds functions (an agent's tools) is charged: with Phase 6.
- Whether a list or an option of functions can be borrowed as one function can.
- What `Std.Dom` offers where a decision has to be made from the event's own data while the browser is delivering it (a key shortcut that is sometimes let through). Options at subscription cover the fixed cases. Settled before the binding's members are, in milestone 6.
- Replaying calls the host makes into the program: with Phase 5's trace format.
- Which capability, if any, a request's own timeout needs, when the clock is the host's and the program never reads it.
- WebSockets, under `Net` and under `Serve`.
