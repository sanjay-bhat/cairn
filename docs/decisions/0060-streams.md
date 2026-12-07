# 0060: Streams: one run, ended by leaving, and `Select` that awaits

- Status: accepted (v0)
- Date: 2026-12-07

## Context

Decision 0047 settled what a stream is: `Stream<T>` is pulled; an `async Stream<T>` function produces one with `yield item;`; nothing of it runs until the first item is asked for, and it then runs on a stack of its own, paused at each `yield`; it has an owner, as a task has, from the moment it is made; leaving an `await foreach` early cancels the producer; `Where`, `Select` and `Take` are members of a stream.

Building them in milestone 5 left three questions that decision didn't answer, and the builder's own.

- **A second loop over the same stream.** Does it continue, or start the producer again?
- **A stream left early.** Decision 0047 says asking a stream whose owner has finished is as awaiting a cancelled task. It doesn't say what asking one whose loop was left early gives.
- **`Select` with a function that starts a task.** Is the new stream of the tasks, or of what each produced?

## Options

For a second loop: (1) one run per stream, as a JavaScript async generator: a second loop continues where the first stopped; (2) a stream is a recipe, as C#'s `IAsyncEnumerable`: each loop runs the producer from the start. The second can't be true of a host's stream (clicks, a response's body), which would make two kinds of stream.

After a loop is left early: (1) the stream has ended, and another loop gets no items; (2) it is a cancelled producer, and asking it cancels the code that asks, in turn.

For `Select`: (1) a function that gives a task is awaited for each item as it is pulled, and the stream is of what it produced; (2) the stream is of the tasks, and the loop awaits each.

## Decision

The maintainer chose the first of each.

- **One run per stream.** Calling an `async Stream<T>` function makes the stream and runs nothing. The first item asked for starts its producer; a second loop over the same stream continues where the first stopped. Calling the function again makes a new stream.
- **A stream left early has ended.** `break`, `return` or `?` out of an `await foreach` cancels the producer and waits for it to stop, and the stream gives no more items, as one that ran to its end. Only a stream whose owner has finished is a cancelled one: asking it cancels the code that asks, as decision 0047 says.
- **`Select` awaits.** `s.Select(f)` with an `f` that gives a `Task<U>` (an `async` function, or a lambda that awaits) is a `Stream<U>`: each item's task is awaited as the item is pulled, one at a time and in order. With any other `f` it is a `Stream` of what `f` gives.
- `Where(f)` keeps the items `f` says yes to; `Take(n)` gives the first `n` and then stops the stream it was made from (below 0 is 0).

The rules the checker keeps:

- **`yield` belongs in an `async Stream<T>` function or method**, and its value is a `T` (C0260 where it can't be, C0204 for a value of the wrong type). Not in a lambda: a lambda that awaits gives a task, not a stream.
- **A producer returns nothing.** `return;` ends the stream; `return x;` is C0213, as in any function that returns nothing.
- **A stream is looped over with `await foreach`.** A plain `foreach` over one is C0223, with the fix that adds `await`; `await foreach` over anything that isn't a stream is C0223 too. A stream isn't awaited (C0216), printed or compared.
- Calling a producer gives the stream itself, not a task of one.

How it runs, which was the builder's to decide:

- **A stream is the host's**, as a task is: what to run (a start, as for a task) and whose it is. Asking for an item pauses the loop until the producer yields one or ends; the producer starts on its own stack the first time, and is woken at its `yield` after that.
- **The producer is a task** in every other way: it has the stream's owner, it is cancelled as a task is and unwinds as `return` does, and it is checked for being cancelled after each `yield`.
- **Leaving a loop** runs on every way out of it, as a `using` buffer's release does: the loop's stream is closed there.
- **`Where`, `Select` and `Take`** are producers the program carries, one for each type, pulling from the stream they were made from and closing it when they stop.

## Why

- **One run** is what a host's stream can be, so there is one kind of stream; and it is what "an owner from the moment it is made" already implied.
- **Ended, not cancelled, after leaving**: leaving a loop is an ordinary thing a correct program does, and a stray second loop shouldn't end the program.
- **`Select` that awaits** is what a pipeline of model calls over a stream wants, written as it reads, and pulling keeps it to one call at a time.

## Consequences

- `yield` becomes a keyword, and leaves the reserved words (chapter 1).
- `Stream<T>` is a type of the language's own, no longer an undescribed library name.
- New error: C0260.
- A host's streams, and a stream handed to JavaScript as an async iterable, come with the bindings (milestone 6); `Llm.Stream` with the AI library (Phase 6).

## Open

- Running several items of a `Select` at once, as `Task.All`'s `max:` does, if programs ask for it.
- More members, from the list decision 0041 sets.
