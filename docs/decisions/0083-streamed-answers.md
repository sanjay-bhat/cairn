# 0083: Streamed answers

- Status: accepted (v0); built 14 December 2026, the day it was designed; it is the second cut [0078](0078-http-requests-and-serving.md) names, for answers on both sides, and settles how a stream says it failed
- Date: 2026-12-14

## Context

Decision 0078 left streamed bodies to a second cut and gave it one line: "streamed bodies both ways (`Stream<Bytes>`, lines, server-sent events), which a model's streamed reply needs." Decision 0072 added two rules from other languages' histories: "a streamed response waits for its reader and gives up past a cap", and a stream that outlives its request checks who may listen, which comes with WebSockets and the framework. Bodies of bytes are built ([0082](0082-bodies-of-bytes.md)); nothing of streaming is.

What it is for, in order of need:

1. **A server sends a model's reply as it is written**, to a page that shows it word by word: server-sent events, mostly.
2. **A program reads a streamed reply** from a model provider, which is how every provider's API streams. `Llm.Stream` (Phase 6) will be written over it.
3. Large uploads to a server, and a client sending a body it produces as it goes. No use on the roadmap needs either yet.

A stream in Cairn is pulled ([0060](0060-streams.md)): `await foreach` asks for the next item, a producer runs only when asked, and leaving the loop cancels the producer and waits for it to unwind. Nothing in 0060 says how a stream fails: it gives items until it ends.

Two things were tried on the compiler as it stands, before anything was proposed:

- A record can carry a stream out of the function that made it. A handler returned one inside its answer; the caller pulled from it after the handler had returned; and when the caller left the loop after two items, the producer was cancelled where it stood, its `using` buffer released, without running another line.
- A stream whose items are `Result`s, fed by an `async extern`, reads with `?`: `await foreach (item in feed.Lines()) { let line = item?; ... }` gave three lines and `Ok(3)`, and on a feed that failed, one line and the `Err`.

So what follows needs no new language feature.

## Options

Four questions were put to the project's owner.

**How a handler sends a streamed answer.** (1) It returns a response that holds a stream, and the server pulls from it. (2) It is handed a writer and calls `Write` as it goes: familiar from Node and Go, but a handler is then no longer a function a test can call, and a slow reader needs a flush the programmer, or the model, has to remember.

**How a reader learns a stream failed halfway.** (1) Each item is a `Result`, and a failure is the last one. (2) The stream ends, and the program asks afterwards whether it failed: a tidier loop, and a cut-off reply taken for a whole one by whoever forgets to ask. (3) A panic: but a dropped connection is an ordinary thing.

**Which directions.** (1) Answers, on both sides: a server streams its answer, a client reads one. (2) Request bodies too: uploads past the limit, and a client sending a stream, which the engines behind Safari and Firefox can't do.

**A limit on time.** (1) Only on stalling: give up after 30 seconds in which nothing moves. (2) That, and five minutes in all unless the host raises it.

## Decision

Chosen by the project's owner: the first of each.

### A stream that can fail is a stream of `Result`s

- **Its failure is its last item**: after an `Err`, the stream has ended. A stream of plain items is one that can't fail short of a panic.
- This is a convention of the standard library, not a rule of the language, and it is the one `Llm.Stream` takes in Phase 6: chapter 5's `Stream<string>` becomes `Stream<Result<string, ModelError>>`.
- In a function that gives a `Result`, the loop reads `let chunk = item?;`. A producer has no `Result` to give (it returns nothing, 0060), so one that reads a failing stream decides what its own readers see: a last item of its own, or an end.

### A server's streamed answer, under `Serve`

| Written | Gives |
|---|---|
| `Response.Stream(bytes, contentType:)` | An answer whose body is a `Stream<Bytes>`, sent as each item comes. `application/octet-stream` unless said |
| `Response.Lines(lines, contentType:)` | The same from a `Stream<string>`: each item, then a line break. `text/plain; charset=utf-8` unless said; `application/x-ndjson` for JSON a line |
| `Response.Events(events)` | Server-sent events from a `Stream<ServerEvent>`, as `text/event-stream` |
| `ServerEvent(data, event, id)`, `ServerEvent.Of(value, event:)`, `event.Json<T>()` | An event: its data, and a name and an id if it has them. `Of` writes a value as JSON; `Json<T>()` reads one, as a client reads |

```cairn
async Stream<ServerEvent> Reply(string question) uses Llm {
    await foreach (item in Llm.Stream(question)) {
        if (item is Ok(chunk)) {
            yield ServerEvent(chunk, "token");
        } else {
            yield ServerEvent("the model stopped answering", "error");
            return;
        }
    }
    yield ServerEvent("", "done");
}

await Http.Serve(request => Response.Events(Reply(request.Query("q") ?? "")));
```

- **A handler is still a function from a request to a response.** It returns at once; the host pulls the stream afterwards. `WithStatus`, `WithHeader` and `Public` work on a streamed answer as on any other.
- **The status and the headers go out when the handler returns**, before the first item is asked for. Nothing that happens afterwards can change them.
- **The host asks for the next item when the last has been taken.** A slow reader slows the producer, with no buffer growing between them. An item of no bytes sends nothing, and isn't an end.
- **A reader who leaves ends the stream as leaving a loop does** (0060): the producer is cancelled where it waits and unwinds, its `using` buffers released and the tasks it owns cancelled, a model call among them.
- **A reader that takes nothing for 30 seconds is given up on**: the connection is cut and the producer cancelled. There is no limit on how long a stream that keeps moving may last. The host's configuration changes the first and may add the second; the program can do neither.
- **A panic in the producer cuts the connection.** The log has what was said and where, under the request's id, as for any panic. The answer isn't ended cleanly, so its reader sees a failure and never a short answer that looks whole.
- **The instance is the request's until its stream is over.** The pool's size is then also the most streams in flight. In a worker, where an instance is made for each request, the headers go out when the handler returns and the body's end when the instance has finished.
- **A `HEAD` request, and a status with no body** (`204`, `205`, `304`), close the stream unasked: the producer never starts.
- **Events are written so their data can't forge a field**: a line break in `Data` starts another `data:` line, which is the format's own way of carrying one, and a line break in `Event` or `Id` ends it there. An events answer is never `Public`, and carries `X-Accel-Buffering: no`, which the commonest proxy needs before it will pass a stream on as it comes. When one has sent nothing for 15 seconds the host sends a comment line, so that a proxy doesn't take a model that is thinking for a connection that is dead.
- **One log record for each request**, written when its stream is over: the status, the time in all, the bytes sent, and how it ended (finished, the reader left, the reader stalled, a panic).

### A client's streamed answer, under `Net`

| Written | Gives |
|---|---|
| `await Http.Stream(request, timeout:, idle:)` | `Result<HttpStream, HttpError>`, as soon as the status and headers have arrived. `timeout` (30 seconds) is for those; `idle` (30 seconds) is the longest wait for more of the body |
| `stream.Status`, `stream.Ok`, `stream.Header(name)` | As a response's |
| `stream.Bytes()` | `Stream<Result<Bytes, HttpError>>`: the body as it arrives |
| `stream.Lines()` | `Stream<Result<string, HttpError>>`: a line at a time, without its line break |
| `stream.Events()` | `Stream<Result<ServerEvent, HttpError>>`: server-sent events, read as the format says (data lines joined, comments passed over) |
| `await stream.Collect()` | `Result<HttpResponse, HttpError>`: the rest read whole, up to 10 MB, as `Send` reads a response. For a status that isn't a 2xx, whose body is an error to read and not a stream |

```cairn
async Result<string, HttpError> Ask(string url, string prompt) uses Net {
    let stream = (await Http.Stream(Request.Post(url, Body.Json(["prompt": prompt]))))?;
    var answer = "";
    await foreach (item in stream.Events()) {
        let event = item?;
        if (event.Event == "token") {
            answer = answer + event.Data;
        }
    }
    return Ok(answer);
}
```

- **Any status is `Ok(stream)`**, as with `Send`. Redirects, schemes and the caller's credentials on a redirect follow `Send`'s rules.
- **The failures, each a last item**: `Unreachable` when the connection ended before the body did, `TimedOut(idle)` when nothing arrived for that long, `TooLarge` when one line or one event passed 1 MiB, and `Decode` when a line or an event isn't UTF-8.
- **No limit on the whole**: that is what a stream is for. The limit is on one item, and the host's configuration raises it.
- **The body is read once.** `Bytes()`, `Lines()` and `Events()` are three ways of reading the same one, and the first asked for is the one that reads it; another finds a stream that has ended.
- **Leaving the loop, or cancelling the task, ends the request.**

### A test reads what a client would

- **`response.Received()`**, on the `Response` a handler gave, is the client's view of it, an `HttpStream`, with no network and no grant: the answer is written as the host would write it and read as a client would read it, so a test of a handler that streams events checks the events that would arrive.
- It works on any answer, so it is also how a test reads the bytes of `Response.Bytes`, which 0082 left open: `await response.Received().Collect()`, then `Bytes()`.

## Why

- **A returned stream keeps a handler a function.** That is what lets a test call it, and what lets the host own the three things generated code forgets: waiting for a slow reader, stopping when the reader has gone, and never ending a failed answer cleanly.
- **Stopping when the reader leaves is money.** A page closed halfway through a model's reply should end the model call. With a pulled stream that is the rule 0060 already has, and nobody has to write it.
- **A `Result` an item can't be forgotten.** The mistake to prevent is a reply cut off at a dropped connection and stored as the answer. Asking afterwards prevents it only in programs whose author remembered; one `?` an item prevents it in all of them.
- **Answers first, because they are what is needed.** A model's reply out to a page and a provider's reply in are both answers. A client that sends a stream can't be built on two of the engines Cairn promises, and an upload past the limit is a limit to raise, not a stream to design, until something needs it.
- **A limit on stalling, not on length.** A stream that moves is working: an agent that reports for twenty minutes is not a fault. One that has stopped moving is holding an instance for nobody. The pool bounds the rest.
- **The defaults for events are the ones learnt the hard way elsewhere**: a proxy that buffers, a proxy that drops a quiet connection, and data that carries a line break.

## Consequences

- `Std.Http` gains `Response.Stream`, `Response.Lines`, `Response.Events`, `ServerEvent`, `Http.Stream`, `HttpStream` and `Response.Received`. `Serve` itself, which is Cairn, pulls the stream and hands each item to the loader, which says when it has been taken or that the reader has gone.
- The loader's `serve` region learns to send a head and then pieces on each host (Node's own server; a `ReadableStream` in a `Response` on Deno, Bun and a worker), and its `http` region to hand a body over a piece at a time. The path a request of text takes is to be measured unchanged against `bench/serve`.
- Chapter 7 gains the rules above when they are built; chapter 4's example and chapter 5's `Llm.Stream` say `Result` items now.
- Tests on every host that serves: items arriving one at a time and not all at the end, a reader that leaves (the producer cancelled, counted by what it didn't do), a reader that stalls, a panic halfway, `HEAD`, events with line breaks in their data, and the client's three readings against a server that drops the connection, stalls, and sends a line too long.
- To be built in this order: the server's `Stream` and `Lines` on Node; the other three hosts; events, written and read; `Http.Stream`; `Received`; the limits and the quiet-connection line; the log record. Each with its tests.

## Open

- **Streamed request bodies**: uploads past the limit into a server, and a client that sends a stream. When something needs them.
- **WebSockets, and a stream that outlives its request** (decision 0072, item 23): with the framework.
- **Reconnecting to events**: `Last-Event-ID` and the format's `retry:` are neither sent nor read for the program. A client that wants to resume sends the header itself.
- **Compression** of a streamed answer: none. A host that compresses has to flush each item, which is its configuration's to say.
- **`Select` over several items at once** (0060's open question) would let a handler run model calls side by side into one stream.
- **Whether the language should know a failing stream**, so that a loop could be written `await foreach (line in stream.Lines())?`. The convention costs one `?` an item; a rule would cost a feature. Looked at again if the convention proves heavy once `Llm.Stream` is in use.
