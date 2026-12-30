# 0146: What a package may do

- Status: accepted (v0); it settles point 3 of [0144](0144-phase-8-plan.md), builds the capabilities that [0045](0045-ten-features-from-two-researches.md) wanted a package to offer, and lets a declared capability ([0093](0093-code-modes-runner.md)) stand for the one it is narrower than
- Date: 2026-12-30

## Context

[Phase 8](../phase-8.md)'s promise is that you can use a stranger's code without trusting the stranger. The capabilities a program declares hold the whole of it: a program that says `uses Net` gives `Net` to everything in it. For your own code that is enough. A package that turns a title into a web address, in a program that also calls a payments service, could send the titles somewhere, and nothing in Cairn would mind.

Three things were found by trying.

- **"A package that uses more than its line allows doesn't build" is too strict.** A client of a payments service reads balances and makes refunds. Whoever wants only the first would have to allow both, or do without the package.
- **What is asked for by name is known only when the program runs.** `Net(api.stripe.com)` can't be checked against an address that a function was given. So the run has to know who is asking, at a moment when the package's code may have been started as a task, handed on as a value, or called by the library.
- **One JavaScript module's name is two packages' problem.** Each may have a `shapes`.

## Options for the run

- **A. Keep note, while the program runs, of whose code is running.** Every call from one package into another would change it and change it back, also when a call panics, waits, or is cancelled halfway. It costs every call, and each place it is forgotten is a hole.
- **B. Give each package a module of its own, with imports of its own.** WebAssembly would hold it. But generic code is compiled for the types it is used with, and those would have to cross between modules; `cairn build` would make one file for each package.
- **C. Give each package its own copy of the library's functions that ask for something by name.** Who is asking is settled when the program is compiled, from where the call is written.

## Decision

**A line in `[dependencies]` says what the package may do, and without that it may do nothing:**

```toml
[dependencies]
slugs  = { path = "../slugs" }
stripe = { path = "../stripe", uses = ["Stripe.Read(api.stripe.com)", "Env(STRIPE_REGION)"] }
charts = { path = "../charts", uses = ["Dom"], modules = ["./js/draw.mjs", "d3"] }
```

1. **`uses` is a list of capabilities, written as a grant writes them.** One that a grant has to say more of (`Fs`, `Env`) may stand alone here: as far as whoever has the line may go.
2. **What a package uses, and its line doesn't allow, nobody can use** (C0329): not call it, not take it as a value, not reach it through an interface or a function that the package hands out. The package builds all the same, and what it offers beside that can be used. The message names the line and what to add. It isn't among `cairn fix`'s repairs: a person decides whom to trust.
3. **A line bounds what the package itself depends on.** What a package's packages may do is what their line in its `cairn.toml` says, and no more than it may do itself. The lines of several who use one package add up.
4. **The run holds a package to what its line names** (option C). A call from the package's code goes to a copy of the library's function, which the loader holds to the line, beside the run's own grants and never in place of them. So for a host, a setting, a model or a folder: a refusal says which package, and what it is allowed. A redirect is held as the first address is.
5. **JavaScript is allowed by its name,** in `modules`: a file as the package's own `[modules]` writes it, or an npm package. Cairn can't hold it to anything, so only the program's own line allows it, also for a package that another one uses. A package's own files have names of their own in the build (`package:charts/shapes`). An npm package is the program's to list and to pin, one version for everybody.
6. **A package may have capabilities of its own to offer:** `public capability Stripe.Refund : Net;`. The name begins with the package's namespace (C0279). One that isn't `public` is the package's own (C0246), and a `public` function can't use it (C0247), since nobody could declare it.
7. **A declared capability stands for the one it is narrower than, where it was declared.** Inside `stripe`, a function that says `uses Stripe.Refund` may call `Http.Get`; everywhere else, calling it takes `Stripe.Refund`. It is so in any project. It doesn't hold for `Ffi`, `Tool`, `Agent`, `Reveal` and `EveryOwner`, which are asked for by their own name wherever they are used.

8. **A package's tests and evals run only where its folder is named.** They run with what the package's own `cairn.toml` grants them, which is right for its author and nobody else. `cairn test` on a project says which it left alone.

## Why

- **Refused where it is used, not where it is written,** because the author of a package can't know which half of it you trust. An honest package costs nothing to those who use its harmless part, and a dishonest one has to say what it does or doesn't compile.
- **Compiled in, not kept while running,** because then there is no moment at which the answer could be wrong: a task, a stream and a function handed on carry their own calls with them. It costs a program that has no such line nothing, and its module is the same byte for byte.
- **The line shows what was agreed to, in a file that is reviewed.** Deno's permissions and Node's are for a whole process, so people grant broadly ([the research](../research/2026-12-30-packages.md)).
- **JavaScript apart,** because putting it under `uses` would promise what nobody can keep.

## What this doesn't hold

- A package that may do nothing can still loop for ever, stop the program, print, or give a wrong answer.
- **What you hand a package, it has.** A function of yours that uses `Net` does so as yours, whoever calls it. An address or a path that a package gives you is asked for as yours, if you ask for it.
- A package that is allowed JavaScript can do whatever that JavaScript can.
- A package allowed a host can send that host whatever it was given.

## Consequences

- Nothing changes for a program without packages. In a project that declares capabilities of its own, some code that was refused is allowed (point 7).
- A package that is held to a name adds its copies to the module. One that makes requests, reads settings and reads files added 7 KB to it, before it is made smaller, and 2 KB to the loader. Nobody else pays.
- A folder that a run may write to may hold no package that it uses, as it may not hold the program's own code.

## Open

- A grant that names a package's own capability with a host, `--grant "Stripe.Read(api.stripe.com)"`, so that a run could refuse the refunds that the program is allowed. Today the grant is `Net(api.stripe.com)`, which covers both.
- Whether a refusal by a package's line belongs in the run's trace. The program is told, and the trace isn't.
