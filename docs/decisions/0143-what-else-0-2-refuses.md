# 0143: five more things that were taken and did nothing

- Status: accepted (v0); it adds five lines to what [0141](0141-what-0-2-breaks.md) breaks in `0.2`, and changes what that says of `Task.All` in a generic function
- Date: 2026-12-30

## Context

[0141](0141-what-0-2-breaks.md) settled that `0.2` refuses what Cairn took and then didn't do. While it was built, and when two people who hadn't built it read it, five more came up. Each can break a program, so each belongs in `0.2` or has to wait for `0.3`.

1. **`Task.All` in a generic function.** What the tasks produce is a `T` there, so `Task.All` gives one for each, a `Result` like anything else. A function that dropped the answer, `await Task.All(tasks);`, had the batch end at the first `Err` instead, and a job that hadn't started never did. Reading the answer or not decided how much of the work was done.
2. **A field twice in one `with`.** `p with { X = 1, X = 2 }` worked out both and kept the last. The same in a call, `P(X: 1, X: 2)`, has always been an error.
3. **A capability twice in one `uses`.** The second said nothing.
4. **`--grant Nope`.** A grant is read before the program is, and a program may declare capabilities of its own, so a name that wasn't the language's was taken as one of those. It granted nothing, and nobody was told.
5. **The Vite plugin's options.** `cairn({ tpyes: "check" })` wrote the types beside a file, in the build that was to fail when they are behind.

## Options

For each: leave it, warn, or refuse it. For `Task.All` also: have a generic function stop at the first `Err` whether the answer is read or not, which would need it to know a type that it doesn't.

## Decision

All five are refused or put right, in `0.2`.

- **`Task.All` over tasks that produce a `T` runs every one,** whoever reads the answer. A function that wants the first `Err` says so in its types, `List<Task<Result<T, E>>>`. Outside generic code nothing changes: the first `Err` cancels the rest.
- **A field given twice in one `with` is C0206,** as an argument given twice is. No fix is offered, since one of the two was probably meant for another field.
- **A capability named twice in one `uses` is C0262,** on a function, a method, a function's type and a file's own line. `cairn fix` takes the second away. `uses Db, Db.Read` stays: those are two.
- **`--grant` names a capability,** the language's, or one that the program declares, or a group of those. Anything else ends the command with exit code 2 before anything runs: in `cairn run`, `cairn test` and `cairn eval`, and where a built program is started, `node app.mjs --grant Nope`. One that the program declares and doesn't use is still one.
- **The Vite plugin takes `grant`, `modules` and `types`,** and refuses another.

## Why

Somebody who writes any of the five believes that it does something. The first is the worst of them, since the work left undone shows nowhere. The other four are most often a slip of the hand, and the one who made it is there to be told.

## Consequences

- A built module's `cairn.parents` lists every capability the project declares, where it had only those the program uses. That is how a built program tells `Tracker.Label`, which it doesn't use, from `Tracker.Lable`.
- A script that gives one `--grant` list to many programs, with a name that only some of them declare, has to give each its own.
- **Left as they are,** since a warning can come in any `0.2.x`: a name in `cairn.toml`'s `grant` that is no capability grants nothing, and nothing says so. Neither does `instantiate({ grant: [...] })`, whose host may say one list to every program it runs. One capability twice in an `[Allow(...)]` or in one `--grant` is taken.
