# 0059: `Task.All`, `Task.Race` and `max:`, and how cancelling runs

- Status: accepted (v0)
- Date: 2026-12-07

## Context

Decision 0047 gave every task an owner, made cancelling unwind as `return` does, and named `Task.All(tasks)` and `Task.Race(tasks)`: the first waits for every task and cancels the rest if one fails, the second gives the first to finish and cancels the others. Decision 0057 adopted a limit on concurrent calls, written `Task.All(calls, max: 5)`, for milestone 5.

Building them left three questions only the maintainer could answer, and one that was the builder's.

- **What `max:` limits.** `Task.All(tasks)` is given tasks that are already running: by the time it sees them every call has been made, so a limit can't apply to them. A limit needs work that hasn't started.
- **What "fails" means.** A task's type says what it produces. Nothing but cancelling stops one early, so "if one fails" has to mean something a value can say.
- **What "first" means in a race of `Result`s.** The first to finish, or the first to succeed.
- **How cancelling reaches a task.** Decision 0047 says a cancelled task stops at its next `await` and unwinds as `return` does, releasing a `using` buffer on the way, and that it is not a panic.

## Options

For `max:`:

1. **Inputs and a function**: `await Task.All(names, n => Load(n), max: 5)`. `Task.All(tasks)` stays for tasks already running.
2. **A list of calls not yet made**: `Task.All(names.Select(n => () => Load(n)), max: 5)`. One `Task.All` for both, but a forgotten `() =>` starts every call at once, and nothing says so.
3. **A limiter value**: `let limit = Limit(5);` and `limit.Run(() => Load(n))`. The most general: two batches can share one limit. One more type, and more code for the common case.

For failing: (1) a task that gives an `Err` fails, and the first `Err` is the answer; (2) every task runs to its end and the answer holds every result.

For a race: (1) the first to finish, `Ok` or `Err`, as JavaScript's `Promise.race`; (2) the first `Ok`, as `Promise.any`.

## Decision

The maintainer chose the first of each.

- **`Task.All(tasks)`** waits for every task of a `List<Task<T>>`. **`Task.All(inputs, f, max: n)`** calls `f` on each input, at most `n` at a time, starting the next as one finishes, and waits for them all; without `max:` it starts them all. Either way the answer is in the order of the list, not the order of finishing.
- **An `Err` fails.** Over tasks that give a `Result<T, E>`, `Task.All` gives a `Result<List<T>, E>`: the first `Err` to arrive cancels the rest and is the answer, so `?` takes it. Over any other `T` it gives a `List<T>`. With `max:`, an input not yet started when an `Err` arrives is never started.
- **`Task.Race(tasks)`** gives what the first task to finish produced, `Ok` or `Err`, and cancels the others.
- **Cancelling waits.** Both cancel the tasks they don't keep and wait for them to stop before giving their answer, as an owner does when it finishes. Nothing they started is left running.
- **Each is a task of its own** and is awaited: `await Task.All(...)`.
- `max:` below 1 is taken as 1: a bad argument with a harmless answer gets it (decision 0041).
- `Task.Race` of an empty list panics, as `xs[0]` of one does: nothing can finish first, and waiting for ever would be worse. Decision 0041 lets a position panic only where the code shows one (brackets, a name ending in `At`, `Slice`); the maintainer chose to widen that list by this one name over making `Task.Race` give an `Option`, which every race would pay for, or taking tasks as arguments, which can't race a list built at run time.

How cancelling runs, which was the builder's to decide:

- **An owner is made only when one is needed.** An `async` call keeps a place for an owner and asks the host for one when the first task starts under it, in it or in a function it calls that isn't `async`. When the call finishes, by `return`, by running off its end or by being cancelled, its owner cancels what is still running and waits for it to stop. An `async` call that starts no task costs nothing more than before.
- **The program's statements and a test are owners too**, made the same way.
- **A cancelled task unwinds as `return`.** After each `await`, and after each plain call to an `async` function, the code asks whether the task it runs in is being cancelled; if it is, it returns from the function at once, through the same path a `return` takes, so each `using` buffer is released. What it returns is never read. No WebAssembly exceptions are needed, so this runs wherever JSPI does.
- **Which task the code runs in** is kept in the program, not the host: three globals, the task, its innermost owner, and whether it is unwinding, which the code saves before any call that can pause and puts back after. The host can't tell which paused stack it is resuming, so it can't keep them.
- **Awaiting a task that was cancelled cancels the one that awaits**, as decision 0047 says for a type that doesn't take `Err(Cancelled)`. No type takes it yet: `Cancelled` arrives with the first bindings that cancel (milestone 6), and with it `Err(Cancelled)`. At a root, the program ends with an error that says a task it awaited was cancelled (exit code 1), and a test fails.

## Why

- **`max:` on inputs and a function** is one line, has nothing to get wrong, and reads as what it does. A limit on calls already made can't limit anything; a list of unstarted calls is two arrows deep and fails silently when one is missing. A shared limit is a later need if one appears; this doesn't block it.
- **An `Err` fails** because a batch of model calls should stop spending once one has failed, and `?` then reads as it does on a single call.
- **The first to finish** is one rule for every type, and a call raced against a timeout reads plainly. "The first to succeed" is a different function, and can be added as one.
- **Owners made on demand** keep `async` calls cheap: most never start a task, and a call to the host per `async` call would be paid by all of them.
- **Unwinding by returning** reuses what `return` already does for `using` buffers, and every value has a default here, so a function can always return.

## Consequences

- Milestone 5's third checkpoint builds owners, cancelling, `Task.All` and `Task.Race`; streams follow.
- The host's part, in the loader: owners, tasks, which are waiting and which are being cancelled, and resuming a waiting task early to cancel it.
- A program can now end because a task it awaited was cancelled. Chapter 4 says how; `docs/errors.md` has no code for it, since it is not a compile error.
- A task started by a host's call into a function that isn't `async` (an exported function) has the root as its owner and is left running when the call returns, until roots for host calls are built with the bindings in milestone 6.

## Open

- `Err(Cancelled)`, with `Cancelled` and the bindings (milestone 6).
- A limit shared between batches, if programs ask for one.
- "The first to succeed", if programs ask for one.
