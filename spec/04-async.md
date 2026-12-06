# 4. Async and streams

Status: v0 draft.

## async and await

```cairn
async Result<User, HttpError> LoadUser(string id) uses Net {
    let response = await Http.Get($"https://api.example.com/users/{id}")?;
    return response.Json<User>();
}
```

- An `async` function's declared return type is the value it produces. Callers see `Task<T>` and `await` it. C# writes `async Task<User>`; Cairn writes `async User`.
- `await` is only allowed inside `async` functions and top-level statements.
- On JavaScript hosts a `Task<T>` is a promise. Awaiting suspends the Wasm stack using JSPI where the host supports it, and a compiler-generated state machine where it doesn't (decision pending browser support; see chapter 7).
- `await (a, b)` awaits several tasks at once and returns a tuple. `Task.All(list)` and `Task.Race(list)` work on lists.
- **A task doesn't outlive the function that started it** ([decision 0045](../docs/decisions/0045-ten-features-from-two-researches.md)). A `Task` that is neither awaited nor returned by the end of its function is a compile error, and cancelling a function cancels the tasks it started. A budget (chapter 3) is spent only by work someone is still waiting for.

## Cancellation

Every `async` function can be cancelled. A cancelled task stops at its next `await` and returns `Err(Cancelled)` if its error type implements `From<Cancelled>`, or traps otherwise. Model calls and HTTP requests forward cancellation to the host so the request is actually aborted.

```cairn
let task = Summarize(longText);
let result = await task.WithTimeout(Duration.Seconds(30));   // uses Clock
```

## Streams

`Stream<T>` is an async sequence. Model output, server-sent events and file lines are streams.

```cairn
async void PrintAnswer(string question) uses Llm {
    await foreach (chunk in Llm.Stream(question)) {
        Console.Write(chunk);
    }
}
```

- `await foreach` consumes a stream.
- An `async Stream<T>` function produces one with `yield item;` (`yield` is reserved in v0 and lands with streams in Phase 4).
- Streams have the usual operators: `Where`, `Select`, `Take`, `Buffer`.

## Workers

`Spawn` starts a worker that shares no memory with its parent: Wasm GC objects can't be shared between threads yet. Messages are copied. Only types marked `Transferable` (records and enums made of transferable fields, `Bytes`, `Buffer<T>`) can be sent. Details arrive with Phase 5.
