# 0047: `await` pauses the program's own stack; a task is a promise; streams are pulled

- Status: accepted (v0)
- Date: 2026-12-05
- Amends: [0045](0045-ten-features-from-two-researches.md), item 4 (which tasks the compiler refuses and which the running program ends; and "the function that started it" becomes the task's owner, below)

## Context

Chapter 4 describes `async`, `await`, cancellation and streams, and the checker has checked them since Phase 1. Nothing compiles them: every `async` function is C0301. Chapter 7 says how they would be compiled, "JSPI where the host supports it, and a compiler-generated state machine where it doesn't", and marks it "decision pending browser support".

That support is now reported (decision 0046, which says what was checked and what wasn't): waiting on a promise from WebAssembly in Chrome, Firefox, Safari, Node and Deno. Decision 0045 added a rule that has to be in place before any of this is built: a task doesn't outlive the function that started it.

## Options

**A. JSPI only.** `await` suspends the WebAssembly stack while a promise settles. An `async` function stays an ordinary function. One code path. An async program doesn't run on a host without JSPI.

**B. JSPI, and state machines where it is missing.** What the spec said. The compiler also rewrites every `async` function into a state machine, as C# does. Both are compiled into every program. A large compiler feature, two paths to test for every async program, and larger output.

**C. State machines only.** No dependence on the host. The same large feature, with slower and larger async code everywhere, and stack traces that stop at every `await`.

## Decision

Chosen by the maintainer: **A, JSPI only.**

### How it runs

- **An `async` function compiles to an ordinary function.** Nothing is rewritten.
- **`await F(x)`, a call awaited where it is made, is a plain call** on the caller's stack. Most awaits are this, and cost what a call costs.
- **A task is a promise.** A call to an `async` function that isn't awaited at once starts the function on a stack of its own and gives back a `Task<T>`, which on these hosts is a JavaScript promise:

  ```cairn
  let a = Summarize(first);          // started
  let b = Summarize(second);         // started, beside it
  let (x, y) = await (a, b);         // both
  ```

- **`await task` pauses the current stack** until the promise settles, and the host's event loop runs meanwhile.
- **The program's own stack is the state.** A panic inside async code shows every frame, with its file and line, as it does today.
- **A host function that returns a promise is awaited the same way**, so a binding (decision 0048) is declared `async` and nothing more.
- **An exported `async` function gives JavaScript a promise**, and so does an `async` function handed to JavaScript.

### Where `await` may be written

- In an `async` function, at the top level of the entry file, and in a `test`, which `cairn test` waits for.
- `Main` may be `async`.
- A lambda whose body awaits is async, and its type is a function that returns a `Task`.
- Being `async` needs no capability. What is awaited needs its own (`Net`, `Clock`).

### A task doesn't outlive its owner

Decision 0045 said a task "neither awaited nor returned by the end of its function is a compile error". The compiler can see that only in the plain cases; a task put in a list, or started inside a lambda that `Select` calls, it can't follow. So the rule has two halves, and the second covers what the first can't see.

- **What the compiler refuses**: a call to an `async` function as a statement with no `await`, and a `let` holding a task that nothing reads. The fix offered is `await`.
- **What the running program ends**: every task has an owner, and never outlives it.
  - **The owner is the nearest `async` call running when the task starts.** A function that isn't `async` owns nothing: a task started inside `Select`'s lambda belongs to the `async` function that called `Select`, which is why `Task.All(names.Select(n => Load(n)))` works.
  - **Where no `async` function is running, the owner is the root**: the entry file's statements, a test, or a call the host made into the program (an exported function, a request's handler, a function handed to a binding). A call from the host lasts until what it returned has settled.
  - **When its owner finishes, a task still running is cancelled, and the owner doesn't finish until it has stopped.**
  - **An `async` function whose result type mentions a task or a stream, anywhere in it, hands every task of its still running to its own owner when it returns.** Which functions those are is known from their types; the tasks are not picked out of the value.
  - **The host owns what it is handed.** A task in what an exported function returns is a promise the host holds, and runs until it finishes.
  - **A task may be stored**, in a list or a field. Storing it doesn't lengthen its life.
  - **Awaiting a task that was cancelled** gives `Err(Cancelled)` where the awaited task's type takes it. Where it doesn't, the task that awaits is cancelled in turn. Nothing panics. At a root that means the program ends with an error that says so, a test fails, or the host's promise is rejected.
  - **To JavaScript, a cancelled task is a promise rejected with a `CancelledError`.**
- **`Task.All(tasks)`** waits for every one; if one fails, the rest are cancelled. **`Task.Race(tasks)`** gives the first and cancels the others.
- **A budget is spent only by work something is waiting for** (chapter 3).

### Cancellation is not a panic

- **A cancelled task stops at its next `await` or `yield`**, or at once if it is waiting at one.
- **It unwinds as `return` does**: each block it is inside ends in order, so a `using` buffer is released (decision 0023). No frame on the way sees it and none can stop it.
- **The task's result is `Err(Cancelled)`** if its error type can be made from `Cancelled` (chapter 4), and otherwise it has none: it is over, and something that awaits it afterwards is cancelled in turn, as above.
- **The host is told.** Every binding in the standard library passes cancellation to the host, so a request or a model call is aborted there. A hand-written `async extern` receives the host's signal if it asks for it (decision 0048); one that doesn't goes on working on the host, though nothing in Cairn is waiting for it any longer.
- "Stopped" means the task's Cairn frames have ended. Nothing more can be promised of code the compiler can't see.

### A panic still ends the program

Chapter 2's rule doesn't change: a panic can't be caught, and it ends the program, whichever task it happens in. Every other task ends with it, and the host is given one error with the stack of the task that panicked.

- **An instance that has panicked is finished.** A later call into it is refused; the host makes a new one.
- **For a program that serves**, a panic in one handler ends the instance and every request in flight on it. The loader answers those with an error and starts a new instance for the next request. Keeping a panic to one request is Phase 5's question, with workers.

### Streams

- **`Stream<T>` is an async sequence that is pulled.** `await foreach` asks for the next item and waits. A producer written in Cairn runs only when asked, so a slow consumer slows it, with no buffer between them. A stream from the host (clicks, server-sent events) arrives whether or not anyone asks, and its binding says what it holds meanwhile (decision 0048).
- **An `async Stream<T>` function produces one with `yield item;`.** Nothing of it runs until the first item is asked for. It then runs on a stack of its own, paused at each `yield` until the next is asked for.
- **A stream has an owner as a task has**, from the moment it is made, started or not. When the owner finishes, a producer that has started is cancelled, and asking the stream for an item afterwards is as awaiting a cancelled task.
- **Leaving an `await foreach` early** (`break`, `return`, a `?`) cancels the producer.
- **A host's streams** (a response's body, server-sent events, clicks) arrive as `Stream<T>`.
- `Where`, `Select` and `Take` are members of a stream. Others wait for the list the application sets (decision 0041).
- `yield` becomes a keyword.
- Each item crosses from one stack to another and back, which costs more than a call. A stream is for things that arrive over time; a list that is already there is a `List`.

### On a host without JSPI

The module says it waits (decision 0046). The loader refuses at start: the program isn't run to its first `await` to fail there.

### Not in this decision

- Workers and `Spawn` (Phase 5).
- Recording the order in which tasks finish, for replay and for simulation (Phase 5's trace format, and decision 0045's `cairn test --sim`).
- The state-machine fallback. It is not built. If a host Cairn must run on never gets JSPI, it is a new record.

## Why

- **One path.** The state-machine rewrite is the largest compiler feature the spec called for, and it existed only for hosts that lacked JSPI.
- **The stack stays whole.** A paused stack keeps its frames, so a panic's trace, the line table (decision 0034) and a debugger read async code as they read any other. State machines lose that.
- **Plain calls for the common case.** `await F(x)` on the caller's stack means async code pays for concurrency only where it asks for it.
- **An owner for every task** is what makes "doesn't outlive" true of the tasks the compiler can't follow, and the nearest `async` call is the one owner that can wait for its tasks to stop.
- **Cancellation apart from panics**, because a panic is a bug and ends the program, and cancelling is an ordinary thing a correct program does many times a second. It has to release what a `return` would.
- **Pulling** gives streams backpressure without a rule about buffers, and makes leaving a loop early the same thing as cancelling.

## Consequences

- **An async program doesn't run on a host without JSPI**, older browsers included. A program that doesn't wait runs where it did. This is the cost of the choice, and the home page says which.
- Each started task has a stack. A program with a million waiting tasks is not what this design is for.
- The code generator needs a way to unwind a cancelled task through its blocks. How (WebAssembly's exceptions, or a check after each `await`) is milestone 5's to choose and measure.
- One panic ends every request an instance is serving. An edge worker starts instances cheaply; a long-lived server feels it more.
- Chapter 7's feature table loses its fallback row, and chapter 4 says how tasks run.
- `Task<T>` is a host value on JavaScript hosts. A standalone runtime (after v0.1, decision 0046) needs another representation, by then likely the stack-switching proposal.
- Every example that awaits (07 to 10) starts to compile as its bindings arrive.

## Open

- The largest number of tasks a program may have running, and what happens past it.
- `WithTimeout` and the rest of a task's members, with the standard library's list.
- A time limit for a `test` that never finishes waiting, as `cairn mcp`'s `test` has.
- Keeping a panic to one request or one task: Phase 5.
