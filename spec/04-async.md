# 4. Async and streams

Status: v0 draft.

## async and await

<!-- unchecked: a fragment: assumes `User` -->
```cairn
async Result<User, HttpError> LoadUser(string id) uses Net {
    let response = await Http.Get($"https://api.example.com/users/{id}")?;
    return response.Json<User>();
}
```

- An `async` function's declared return type is the value it produces. Callers see `Task<T>` and `await` it. C# writes `async Task<User>`; Cairn writes `async User`.
- `await` is allowed inside an `async` function, in the entry file's top-level statements, and in a `test` or an `eval`, which `cairn test` and `cairn eval` wait for. Anywhere else it is an error (C0258): a function that isn't `async` can't wait. `Main` may be `async`. A lambda whose body awaits is async: calling it starts a task, so its type is a function that gives a `Task<T>`, and it can't be passed where a function that gives a plain value is wanted (C0204). An `await` inside a lambda inside it belongs to that lambda.
- Being `async` needs no capability. What is awaited needs its own.
- **A plain function stands where a task-returning one is wanted** ([decision 0078](../docs/decisions/0078-http-requests-and-serving.md)): where a function type whose result is `Task<T>` is wanted, a lambda whose result is a `T`, wherever it is written, and a function passed as an argument, are each one that gives a task already finished. So `Http.Serve(request => Response.Text("hi"))` is a handler, as is one that awaits, and `Task.All(inputs, n => n * 2)` works on a function that waits for nothing. A lambda that gives the task itself (`x => Load(x)`) is left as it is. A function of the wrong shape is reported as the function it is.
- `await (a, b)` awaits several tasks at once and returns a tuple of what they produce, in the order written. They are all running before the first is waited for, calls written inside the parentheses included. Tasks that all produce nothing give nothing; a tuple can't hold `void`, so a task that produces nothing among ones that do is awaited on its own.
- **`Task.All(tasks)`** waits for every task of a `List<Task<T>>` and gives what they produced, in the list's order whatever order they finish in. **`Task.All(inputs, f, max: n)`** calls `f`, an `async` function or a lambda that starts a task, on each input, at most `n` at a time, starting the next as one finishes; without `max:` it starts them all. `max:` below 1 is taken as 1 ([decision 0059](../docs/decisions/0059-task-all-race-and-cancelling.md)).
- **An `Err` fails a batch.** Over tasks that give a `Result<T, E>`, `Task.All` gives `Result<List<T>, E>`: the first `Err` to arrive cancels the rest, an input not started yet is never started, and the `Err` is the answer, so `?` takes it. Over other tasks it gives `List<T>`, and over tasks that produce nothing, nothing. **In a generic function it goes by what the function's own types say:** over a `List<Task<T>>` it gives a `List<T>`, one for each task, also where `T` turns out to be a `Result`, and over a `List<Task<Result<T, E>>>` the first `Err`. Each task is run there, whoever reads the list: `await Task.All(tasks);` leaves none of them out ([decision 0143](../docs/decisions/0143-what-else-0-2-refuses.md)).
- **`Task.Race(tasks)`** gives what the first task to finish produced, `Ok` or `Err`, and cancels the others. Of an empty list it panics: nothing can finish first.
- Both wait for what they cancel to stop before they give their answer, and each is a task of its own, awaited as any other.

<!-- unchecked: a fragment: assumes `names` -->
```cairn
let repos = await Task.All(names, n => Load(n), max: 5)?;   // at most 5 requests at once
let reply = await Task.Race([Ask(fast), Ask(slow)]);         // the slower one is cancelled
```

## How it runs

Built in Phase 4's milestone 5 ([decision 0047](../docs/decisions/0047-async.md)).

- **An `async` function compiles to an ordinary function.** Nothing is rewritten into a state machine.
- **`await F(x)`, a call awaited where it is made, is a plain call** on the caller's stack.
- **A task is the host's promise.** A call to an `async` function that isn't awaited at once starts it on a stack of its own and gives back a `Task<T>`.
- **`await task` pauses the current stack** until the promise settles (JavaScript Promise Integration, JSPI), and the host's event loop runs meanwhile. A panic in async code shows every frame, as anywhere else.
- **A task runs at once, as far as its first pause.** Starting one runs it on its own stack until it waits for something or finishes, and then the code that started it goes on. Two tasks take turns only where they wait, and at one more place: code that starts 256 tasks without waiting pauses for a moment, because each task started holds some of the engine's stack until then (Node overflowed at about 1,300).
- **A program where every task waits for another** can't go on: the loader ends it with `error: every task of this program is waiting for another, and none can go on` and exit code 1.
- `await await t` awaits a task of a task.
- **A host without JSPI doesn't run a program that waits.** The module says that it does, and the loader refuses it at start, naming what is missing (chapter 7). A program waits if it starts a task or awaits one; one whose every `await` is on a call where it is made never pauses, and runs wherever WebAssembly GC does, as a program with no `async` in it.

- **A lambda that awaits, an `async` function used as a value, and an `async` method called through an interface** start a task when called, as a direct call does. Awaited where it is called, each is a plain call on the caller's stack, as a named function is: an interface's method through the interface's table, and a function value through a second way in, which every function value that gives a task carries beside the one that starts a task. So `await handler(request)` starts nothing, whatever `handler` holds. The one exception is a function that gives a task it didn't wait for, a lambda (`x => Fetch(x)`) or a named function that isn't `async` (`Task<Page> Get(string url) => Fetch(url)`): called and awaited, it still starts that task, and the `await` waits for it.

Built so far (milestone 5): `async` functions and methods, through an interface too, lambdas that await, `async` functions used as values, `await` on a call and on a task, `await` of several, an `async` `Main`, the entry file's statements and tests that wait, the refusal on a host that can't, owners and cancelling, `Task.All` and `Task.Race` ([decision 0059](../docs/decisions/0059-task-all-race-and-cancelling.md)), and streams ([decision 0060](../docs/decisions/0060-streams.md)). Not yet: `Err(Cancelled)` (with the bindings, milestone 6). A task started by the host's call into a function that isn't `async` (an exported one) is left running when the call returns, until the bindings give such calls their own owners.

## A task doesn't outlive its owner

([Decision 0045](../docs/decisions/0045-ten-features-from-two-researches.md), as [decision 0047](../docs/decisions/0047-async.md) amends it.)

- **The compiler refuses a task left unused** (C0259): a call to an `async` function as a statement with no `await`, a `let` or `var` holding a task that nothing reads, and `let _ = ...` of one. The call may stand behind an `if`, in a `match` or a loop, or at the end of what gives nothing back (`if (urgent) Send(note);`). For the call alone the fix offered is `await`.
- **Every task has an owner: the nearest `async` call running when it starts.** A function that isn't `async` owns nothing, so a task started inside `Select`'s lambda belongs to the `async` function that called `Select`.
- **Where no `async` function is running, the owner is the root**: the entry file's statements, a test, or a call the host made into the program (an exported function, a request's handler, a function handed to a binding).
- **An owner is made when it is first needed**, by the `async` call (or root) that starts its first task; one that starts none costs nothing more.
- **When its owner finishes, a task still running is cancelled, and the owner doesn't finish until it has stopped.**
- An `async` function whose result type mentions a task or a stream, anywhere in it (a type argument, or a field of a record, a class or an enum's case), hands every task of its still running to its own owner when it returns. So does a producer whose items do. The host owns what it is handed: a task in what an exported function returns runs until it finishes.
- A task may be stored, in a list or a field; storing it doesn't lengthen its life.
- **Awaiting a task that was cancelled** gives `Err(Cancelled)` where the awaited task's type takes it. Where it doesn't, the task that awaits is cancelled in turn; nothing panics. At a root the program ends with `error: this program waited for a task or a stream that was cancelled` and exit code 1, and a test fails. To JavaScript a cancelled task is a promise rejected with a `CancelledError`.
- A budget (chapter 3) is spent only by work something is still waiting for.

## Cancellation

Every `async` function can be cancelled.

- A cancelled task stops at its next `await` or `yield`, or at once if it is waiting at one. After every `await`, and after every plain call to an `async` function, the code asks whether its task is being cancelled (decision 0059).
- **It unwinds as `return` does**: each block it is inside ends in order, so a `using` buffer is released. No frame on the way sees it or can stop it. It is not a panic.
- The task's result is `Err(Cancelled)` if its error type implements `From<Cancelled>`. Otherwise it has none, and something that awaits it afterwards is cancelled in turn.
- The standard library's bindings pass cancellation to the host, so a model call or an HTTP request is actually aborted. A hand-written `async extern` does if it takes the host's signal (chapter 7).

**A panic is different, and unchanged** (chapter 2): it can't be caught and ends the program, whichever task it happens in. An instance that has panicked is finished, and the host loads a new one. For a program that serves, the host gives each request in flight an instance of its own, so a panic ends its own request, which gets a `500`, and the others carry on; sharing an instance between requests is a setting the program's configuration names, never the default ([decision 0072](../docs/decisions/0072-serving-state-and-caches.md); its memory is measured by decision 0064's benchmark).

- A task that panics before its first pause ends the program there: the code that started it doesn't run another line.
- From the moment the host knows of a panic, no paused stack is resumed, no task is started, and no call into the program is taken. What each was waiting for is let go: a request is dropped and a sleep is over, so nothing keeps a program that has ended. A stack the host had already resumed can run as far as its next `await`, and no further.
- The host is given the one panic, with the stack of the task it happened in.

<!-- unchecked: a fragment: assumes `Summarize` -->
```cairn
let task = Summarize(longText);
let result = await task.WithTimeout(Duration.Seconds(30));   // uses Clock
```

A task has that one method and no other member. It is work, not a value: a member of what it will give is asked of what `await` gives, `(await task).Count`, and `task.Count` is an error (C0203), as `task.ToString()` is.

## Streams

`Stream<T>` is an async sequence. Model output, server-sent events and file lines are streams.

```cairn
using Std.Ai;

async Result<void, ModelError> PrintAnswer(string question) uses Llm {
    await foreach (item in Llm.Stream(question)) {
        Console.Write(item?);
    }
    return Ok(());
}
```

- **A stream that can fail is a stream of `Result`s, and its failure is its last item** ([decision 0083](../docs/decisions/0083-streamed-answers.md)): a model's reply, a body arriving over the network. `item?` reads one in a function that gives a `Result`, so a reply cut off halfway can't be taken for a whole one. It is the standard library's convention, not a rule of the language: a stream of plain items is one that can't fail short of a panic.

- **A stream is pulled.** `await foreach` asks for the next item and waits. A producer written in Cairn runs only when asked, so a slow consumer slows it, with no buffer between them. A stream from the host arrives whether or not anyone asks, and its binding says what it holds meanwhile.
- An `async Stream<T>` function produces one with `yield item;`. Calling it makes the stream and runs nothing: nothing of it runs until the first item is asked for; it then runs on a stack of its own and pauses at each `yield` until the next is asked for. `return;` ends it, and it returns nothing else (C0213).
- **`yield` belongs in an `async Stream<T>` function or method** (C0260), and its value is a `T`. Not in a lambda: a lambda that awaits gives a task.
- **A stream runs once** ([decision 0060](../docs/decisions/0060-streams.md)): it is never started again. Two loops pulling from it at once share its items, each item going to one of them; once a loop over it has stopped, by running to the end or by leaving early, the stream has ended and another loop gets nothing. Calling the function again makes a new stream.
- **A stream is looped over with `await foreach`**, and only a stream is (C0223). It isn't awaited, printed or compared.
- A stream has an owner as a task has, from the moment it is made. When the owner finishes, a producer that has started is cancelled, and asking the stream for an item afterwards is as awaiting a cancelled task.
- **Leaving an `await foreach` early**, by `break`, `return` or `?`, cancels the producer and waits for it to stop. The stream has then ended, as one that ran to its end: another loop over it gets no items. Only a stream whose owner finished is cancelled in the sense above.
- A host's streams (a response's body, server-sent events, a button's clicks) arrive as `Stream<T>`, and a `Stream<T>` handed to JavaScript is an async iterable.
- `Where`, `Select` and `Take` are members of a stream, each making a new one that pulls from it. **`Select` with a function that starts a task** (an `async` function, or a lambda that awaits) is a stream of what each task produced, awaited one at a time as items are pulled. In a generic function that knows only that `f` gives a `U`, it is a stream of those, tasks too. `Where` and `Take` of a stream of tasks wait for none of them. `Take(n)` stops the stream it pulls from after `n` items; below 0 is 0. Others wait for the standard library's list (decision 0041).

Built in milestone 5: everything above but a host's streams and a stream handed to JavaScript, which came with the bindings (milestone 6), and `Llm.Stream`, which came in Phase 7 ([decision 0135](../docs/decisions/0135-answers-as-they-are-written.md)).

## Workers

`Spawn` starts a worker that shares no memory with its parent: Wasm GC objects can't be shared between threads yet. Messages are copied. Only types marked `Transferable` (records and enums made of transferable fields, `Bytes`, `Buffer<T>`) can be sent. Details arrive with Phase 5.
