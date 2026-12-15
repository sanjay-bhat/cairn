# 0061: The `uses` check as built: its codes, and what building it settled

- Status: accepted (v0)
- Date: 2026-12-07

## Context

Decision 0048 said what `cairn check` holds a program to: a call needs what its callee uses, a parameter whose function type has no `uses` clause is borrowed, an implementation may use fewer capabilities than its interface and never more, tests are given four capabilities and refuse the rest. Milestone 6 begins by building that check, before any binding that does I/O.

Building it met things that record didn't say, and two it said that turned out wrong.

- **The codes.** Decision 0048 kept C0260 to C0269 for these errors. Milestone 5 was built between that record and this work, and gave C0260 to `yield` outside a stream (decision 0060).
- **"No program that compiles today stops compiling"** was not so. Fifty-one programs in the test corpus wrote `uses Console`, which was never a capability (`Console.Print` is pure, chapter 3), and one kept two functions it had borrowed (`Compose`, which returns a lambda that calls both).
- **Where does a function type carry what it uses?** The compiler names a closure's Wasm type after the function type it is called through, and a generic function's copies after its type arguments.
- **What declares nothing?** Decision 0048 says a constant's value and a field's default use nothing. A property and a constructor have no clause either.
- **What does the standard library use?** Its namespaces are known to the compiler by name, not yet written in Cairn, so nothing declares that `Http.Get` uses `Net`.
- Smaller ones: a local function and a borrowed function; a value that may be either of two functions; what a lambda's type says where a type is already wanted; which capabilities a test refuses.

These were the builder's to decide: none changes what decision 0048 chose, and each takes the stricter reading where there were two, since a check that later accepts more breaks no program.

## Decision

### The codes

C0261 to C0269 are the `uses` errors; C0260 stays `yield`'s. Bindings (`extern`, host modules, `JsValue`) take their codes from C0270.

| Code | Says | Fix |
|---|---|---|
| C0261 | A call needs a capability its caller doesn't declare, in a function, a method or the entry file's statements | Writes it: after the parameters, onto the clause, or as a `uses` line. One fix for each body |
| C0262 | A name that isn't a capability, in a clause or in `[Allow(...)]`; `Nothing` anywhere but alone on a function type; a `uses` clause on a type that isn't a function | The nearest capability's name |
| C0263 | A function uses more than the type wanted allows; or two types differ only in what the function types inside them use | |
| C0264 | A borrowed function is kept; a lambda that uses one is kept; a local function uses one | Writes `uses Nothing` on the parameter's type, once for each parameter |
| C0265 | An implementation uses more than its interface's method | |
| C0266 | Warning: declared and not used, on a function, a method or the entry file's `uses` line | Removes it |
| C0267 | A test or an eval needs a capability tests aren't given | Writes `[Allow(X)]` before it |
| C0268 | A property, a constructor, a field's value or default, a constant's value, or a `ToString` or `CompareTo` method needs a capability; or one of those two methods has a `uses` clause | |

### What building it settled

- **A function type carries its capabilities, and two function types that differ only in them are one type to everything but this check.** `Func<int> uses Net` and `Func<int>` are the same Wasm type, the same key in a map of types, the same copy of a generic function. The `uses` rule compares them itself: fewer fit where more are allowed for the one function passed or assigned, and inside another type the two must agree exactly, as decision 0048 says.
- **A property, a constructor, a field's value and a field's default use nothing** (C0268), as a constant's value does. A class that needs a capability to be made is made by a function that declares it. A parameter's default value is part of its function, which declares what the value uses.
- **`ToString()` and `CompareTo(other)` use nothing, and can't have a `uses` clause** (C0268). The language calls them itself: `$"{order}"`, `Console.Print(order)`, `a < b`, a sort. Those are written in code that declares nothing, so a `ToString` that read a database would have run under a function that never said so. Found by probing after the first build: the check passed a program that did exactly that.
- **A constructor's parameters are kept, not borrowed**, as chapter 3 already says of a record's and a class's fields: what a constructor is given is there to be stored.
- **A local function can't use a borrowed function** (C0264). It has a name and can be kept, returned or passed anywhere, so the lambda's rule (borrowed too) would need every mention of the local function followed. It takes the function as a parameter of its own, or is written as a lambda where it is called.
- **A local function declares what it uses**, as any function does.
- **A lambda written where a function type is wanted takes that type's capabilities** when it uses no more than they allow, so `[() => 1]` is a `List<Func<int> uses Net>` where one is wanted. Without that, "inside another type the two agree exactly" would refuse every lambda in a list.
- **A value that may be either of two functions needs what either does**: the branches of an `if` or a `match`, and the items of a list nobody gave a type.
- **Tests and evals refuse every capability but the four they are given.** Chapter 3 named `Net`, `Serve`, `Dom`, `Fs` and `Ffi`; `Env` and `Spawn` are refused too. `[Allow(...)]` takes one capability or several, and a test may have more than one.
- **The entry file's `uses` line gets the warning too** (C0266), when none of its statements uses a capability it names. A capability one of the file's tests or evals uses isn't called unused: examples with a `uses` line and only evals keep theirs.
- **A file, a function or a test with a hole in it gets no C0266**, and nor does one that calls something the compiler can't see into (below).
- **The compiler holds a table of what the standard library's namespaces use**, until Phase 5 writes the library in Cairn and it declares its own: `Http.Serve` is `Serve`, the rest of `Http` is `Net`; `Llm`, `Agent`, `Chat` and `Score.Judge` are `Llm`; `Dataset` is `Fs`, except in a test or an eval, where the runner reads it (chapter 5); `Time` is `Clock`; `Random` is `Random`; `Dom` is `Dom`; `Console`, `Math`, `Assert`, `Score`, `Duration`, `Schema`, `Task` and `Crypto` use nothing.
- **A call the compiler can't see into is charged nothing**: a method of a value one of those namespaces gave back (`response.Json<Repo>()`, `agent.Run(...)`). It can't be charged rightly until the value has a type, which its binding gives it later in this milestone or in Phase 6. A method an `extend` block adds to a standard type (`extend int`) was such a call when this was first built; decision 0062 resolves them.
- **An unknown function's arguments are not held to the borrowing rule**: one error for the unknown name, and none for the function it was given.

### What changed in programs that compiled

- `uses Console` is C0262. The fifty-one corpus programs that wrote it lost the clause.
- A function that keeps a function it was given says so on the parameter: `Func<int, int> uses Nothing f`. `Compose` in the corpus does now.

## Why

- **Stricter first.** Each of these can be relaxed without breaking a program: a constructor that may declare `uses`, a local function that borrows, a table that charges a method on a response. None can be tightened later without breaking one.
- **Capabilities outside the type's identity** keeps the check out of the code generator. What a function uses decides nothing about how it is called at run time, and a closure made for a `Func<int>` field is the same object as one made for a `Func<int> uses Net` field.
- **A constructor that uses nothing** keeps `Pages(...)` what it looks like: making a value. Code that reads a database to make one says so in a function's name and clause, where a reader and `cairn why` find it.
- **The fix for a kept function writes `uses Nothing`**, not a capability: it is the one answer that is right whenever the function's callers give it pure functions, and where they don't, C0263 at the call says what it uses.

## Consequences

- Chapter 3 gains "Code that declares nothing", the table of codes and the table of what the library's namespaces use; its example shows C0261.
- `docs/errors.md` has the eight rows; the corpus has a program for each, and `run/uses.crn`.
- The module's own list of capabilities and what a host grants (decision 0048's "At run time") are not built by this: they come with `extern`, next in milestone 6.
- `cairn why` and `--emit reach` still read what the code says. They can now be told it is true: a program with no errors declares everything it reaches.

## Open

- Whether a constructor may declare `uses`. Nothing has asked for it yet.
- A request's own timeout, WebSockets, and `Std.Dom` events decided from event data stay open from decision 0048, for the bindings.
