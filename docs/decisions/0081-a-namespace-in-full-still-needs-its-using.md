# 0081: A standard namespace written in full still needs its `using`

- Status: accepted (v0); it settles a conflict between chapter 6 and [0077](0077-time-and-randomness.md), and changes neither record
- Date: 2026-12-14

## Context

Two rules of the language disagreed about one program.

Chapter 6 says: "Any declaration can be named in full with no `using`: `Acme.Orders.Find("A-17")`." That is how a project's own namespaces work.

Decision 0077, which brought the standard library's namespaces in as files of Cairn, says: "A file sees a namespace's types only if it opens it. Without `using Std.Time;`, `Time` is an unknown name (C0202) whose fix, adding the line, is certain." A namespace's code is joined to the program from the `using` lines, and nowhere else.

So `Std.Json.Json.Write(order)` fell between them. `cairn check` said nothing: the chain resolved to no name the checker knew, and an unknown base makes an unknown member, which is how the checker stays quiet about code a later phase will compile. Then the build refused it with `C0301: methods on code that uses the standard library can't be compiled to WebAssembly yet`, a message about something else. A type (`Std.Time.Duration`) and a pattern (`Std.Http.HttpError.TimedOut`) were `C0201: unknown type`, which at least said no, in the wrong words. A check that passes and a build that fails is the one thing the compiler promises not to do (decision 0034's chief promise, which the fuzzer holds it to).

## Options

1. **Keep chapter 6's rule for the standard library too**: the full spelling alone pulls the namespace's code into the program. Which namespaces a program joins would then come from uses inside bodies, not only the `using` lines, which the checker, the code generator and the database's per-file interfaces all read.
2. **The namespace has to be opened, and then the full spelling means what the short name means.** Without the `using`, it is C0202 or C0201 with the line to add as a certain fix.
3. **Refuse the full spelling for the standard library.** One rule to state, but it makes the standard library the one place a full name is not allowed.

## Decision

Chosen by the project's owner: the second.

- **A standard namespace's declaration may be written in full** — `Std.Json.Json.Write(x)`, `Std.Time.Duration`, `Std.Http.HttpError.TimedOut(d)` — **in a file that has opened that namespace.** It means exactly what the short name means there.
- **Without the `using`, it is an unknown name**: C0202 for an expression, C0201 for a type, each naming the namespace that has it, with `using Std.X;` as a certain fix. The short name has said that since 0077; now the full one does too.
- **Chapter 6's sentence gains a carve-out** for the standard library, and says why: a namespace's code is joined to the program from its `using` lines.
- This covers the three places a name is written: an expression, a type, and a pattern.

## Why

- **The half-resolved spelling was the worst of the three.** Whatever rule holds, a program must not pass `cairn check` and then fail to build.
- **`using` is what joins the code.** Making the full spelling work without one would mean the set of namespaces a program carries no longer comes from a list at the top of each file, but from every expression in it. That cost buys a spelling nobody prefers: `Std.Json.Json.Write(x)` says `Json` twice.
- **A carve-out is honest where silence was not.** The standard library's namespaces are files like any other (0077), but they are joined on a different trigger, and the spec now says so where a reader would look.
- **The error teaches the `using` line**, which is what a model writing Cairn needs: one certain fix, the same one the short name offers.

## Consequences

- The checker resolves `Std.X.Name` in an expression (`Checker::std_in_full`), in a type (`symbols::std_in_full`, which the resolver consults) and in a pattern (`case_pattern` drops the two names when the namespace is open). The code generator needed no change: it sees the name the checker resolved.
- `tests/corpus/run/namespace-in-full.crn` writes a program in full three ways; `C0202-namespace-in-full-unopened.crn` and `C0201-namespace-in-full-unopened-type.crn` are the errors without the `using`.
- Chapter 6 says the carve-out. `docs/phase-4.md` drops it from milestone 6's gaps.

## Open

- **A project's own namespace named in full inside a standard namespace's code** isn't a thing: the library's files open what they need. If a package ever ships namespaces of its own with the same joining rule, this decision is where to look.
- **What a call into the standard library is charged** is still by the names it is written with (`uses::std_needs`), so `Std.Time.Duration.Milliseconds(1500)`, which is arithmetic, is charged `Clock` like everything under `Time`. That coarseness is older than this record and waits for the library's own declarations to say.
