# 0078: `Std.Http`: requests, serving, JSON names, and a plain function where a task is wanted

- Status: accepted (v0)
- Date: 2026-12-12

## Context

Milestone 6 owes `Std.Http` over the host's `fetch` and `Http.Serve` (decisions 0046 and 0048). Much of how serving behaves is already decided and is not reopened here:

- `Net` and `Serve` are separate capabilities, and the handler is borrowed (0048).
- The host decides where a program listens, on loopback by default, with limits before the handler (0072).
- A request body is JSON sent on purpose and decoded strictly, and a cross-site write is refused (0072).
- A panic ends its own request, each request in flight having an instance of its own (0072).
- A response is `no-store` unless declared public, and `Vary` comes from what the handler read (0072).
- A handler keeps no state (0072).
- A server benchmark against Rust, with a bar of 2× (0064).

What was open: the names, how JSON property names meet Cairn's `PascalCase` fields, what a handler's type is, the defaults a program gets without asking, and the order of building. Three things were found by trying the compiler:

- `Http.Serve(request => Response.Text("hi"))`, chapter 7's own example, can't check: a parameter of type `Func<Request, Task<Response>>` refuses a lambda that returns a `Response`.
- `examples/07-async-fetch.crn` decodes GitHub's `full_name` into a field `FullName`, which nothing yet says how to do.
- An `async extern` checks but doesn't build.

## Decision

Chosen by the project's owner: the surface as proposed, camelCase out and tolerant in for JSON names, and a plain function accepted where a task-returning one is wanted.

### Requests out, under `Net`

| Written | Gives |
|---|---|
| `await Http.Get(url)`, `Http.Post(url, body)`, `Put`, `Patch`, `Delete`, `Http.Send(request)`, each with `headers:` and `timeout:` | `Result<HttpResponse, HttpError>`. A response of any status is `Ok`; `Err` means none arrived |
| `response.Status`, `response.Ok` (a 2xx), `response.Header(name)`, `response.Text()`, `response.Bytes()`, `response.Json<T>()` | `Json<T>()` is `Result<T, HttpError>` |
| `Body.Json(value)`, `Body.Text(text)`, `Body.Bytes(bytes)` | What a request or a response carries |

```cairn
enum HttpError {
    Unreachable(string Why),
    TimedOut(Duration After),
    TooLarge(long Limit),
    TooManyRedirects(int Limit),
    Refused(string Why),
    Decode(string Path, string Wanted, string Found),
}
```

- **Every request has a timeout**, 30 seconds unless `timeout:` says otherwise, and cancelling its task aborts it.
- **A response is read up to 10 MB**; past that it is `TooLarge`. The host's configuration can raise it.
- **The loader follows redirects itself**, at most 5, one hop at a time, so that Phase 5's grants by host check every hop. A redirect from `https` to `http` is `Refused`.
- **Only `http` and `https`** are requested; any other scheme is `Refused`.
- Header names are compared without case, as HTTP has them.

### Requests in, under `Serve`

| Written | Gives |
|---|---|
| `await Http.Serve(handler)` | Serves until the host stops. The handler takes a `Request` and gives a `Response`, waiting or not |
| `request.Method`, `request.Path`, `request.Query(name)`, `request.Header(name)`, `request.Text()`, `request.Bytes()`, `request.Json<T>()` | `Query` and `Header` are questions (`string?`); `Json<T>()` is `Result<T, HttpError>`, strict |
| `Response.Text(text)`, `Response.Json(value)`, `Response.Bytes(bytes, contentType:)`, `Response.Status(code)`, `Response.Invalid(error)`, then `.WithStatus(code)`, `.WithHeader(name, value)`, `.Public(maxAge:)` | A response. `Invalid` is a `400` that names the JSON path and the kind of JSON wanted, in one shape |
| `Request.Get(path)`, `Request.Post(path, body)` and the rest, with `headers:` | A request made by hand: a test calls its handler with one, and no network or grant is involved |

- **The host writes one log line for each request**: method, path, status and duration (decision 0073's canonical line).
- **Limits before the handler**: a body of at most 1 MB, at most 100 headers, and JSON nested at most 32 deep, each raised by the host's configuration, never by the program.
- **Instances come from a pool** the host sizes; a request that finds none free waits in a bounded queue, and past it gets a `503`. The sizes are set when built, from decision 0064's benchmark.
- **A handler that keeps state is refused** by the check that refuses a `[Tool]` that does (C0295, widened).
- **Serving runs on Node, Deno and Bun** through `cairn run`, and anywhere the host calls a `handle(request)` the loader exports, which is how an edge worker serves. A browser can't serve.

### JSON names

- **Cairn writes camelCase**: a field `FullName` is the property `fullName`, in `Response.Json`, `Body.Json` and every other place Cairn writes JSON.
- **`[Name("stargazers_count")]` on a field gives it another name**, both ways. It comes now, from Phase 6 where decision 0049 had put it.
- **A server reads exactly those names.** `request.Json<T>()` is strict (decision 0072): a property that is neither a field's camelCase name nor its `[Name]` is an `Err` naming it and the nearest field.
- **A client reading someone else's API is tolerant.** `response.Json<T>()` matches a property to a field without regard to case, `_` or `-`, so `full_name`, `fullName` and `FULL-NAME` all fill `FullName`; an exact match wins, and two properties that would fill one field are an `Err`. Unknown properties are ignored, as decision 0072 has it. One argument, `strict: true`, makes a client's reading exact.
- **Two fields of one record whose names would meet** (`UserId` and `User_Id`) are a compile error where the record is decoded.
- An enum case travels by its name as written, and a case with data as `{ "kind": ..., ...fields }`, as values cross to JavaScript (decision 0071). `Patch<T>` reads a missing property as `Keep` and `null` as `Clear` (decision 0072).

### A plain function where a task-returning one is wanted

Where a function is given for a function type whose result is `Task<T>`, a function or a lambda whose result is `T` is accepted, and stands for one that gives a task already finished. So both of these are handlers:

```cairn
await Http.Serve(request => Response.Text("hi"));

await Http.Serve(request => {
    let order = await Orders.Find(request.Query("id"));
    return Response.Json(order);
});
```

It is a rule about function values, not about `Serve`: `Task.All(inputs, f, max:)` and any function that takes an `async` callback gain it. It changes nothing a function uses.

### How it is built, in this order

1. **`async extern`**, brought forward from `extern`'s fourth cut, with `signal: true` for cancelling. `Std.Http` is then Cairn code over `async extern`s of the loader's own functions (decision 0048), which only a standard namespace's file may bind without a `[modules]` entry.
2. **The plain-function rule.**
3. **JSON** through the checks values already cross by (decisions 0069 to 0071), with a reader in the loader that sees duplicate keys and keeps to the depth limit, which JavaScript's own can't, and `[Name]`.
4. **Requests out**, then **serving**, with the widened state check.
5. **The server benchmark against Rust** (decision 0064).
6. **A second cut, still in milestone 6: streamed bodies** both ways (`Stream<Bytes>`, lines, server-sent events), which a model's streamed reply needs.

## Why

- **Defaults a model can't forget.** A request with no timeout, a response read without limit and a redirect followed blindly are the usual mistakes in generated code; here each needs writing to turn off, not to turn on.
- **Strict where a program is reached, forgiving where it reaches.** A server that accepted `user_id` and `userId` alike would read a request differently from the proxy in front of it, which is the fault decision 0072 took from GraphQL's history. A client can't choose the names an API it doesn't own uses, and making every field carry an attribute is the noise decision 0041 argues against.
- **camelCase is what JSON over HTTP mostly is**, and what JavaScript and TypeScript callers expect.
- **A handler that waits for nothing is the first server anyone writes**, and the one a model writes most. Refusing it would make chapter 7's first example an error.
- **A handler is a function from a `Request` to a `Response`**, so a test calls it directly: no port, no network, no grant, and `cairn test`'s refusal of `Serve` stands.
- **`async extern` first** makes `Std.Http` ordinary Cairn, gives programs a feature they were owed, and tests it on the standard library before anyone else relies on it.

## Consequences

- `spec/07-runtime.md` gains the client's rules, the JSON names and the handler's shape; `spec/04-async.md` the plain-function rule. `docs/stdlib.md` lists `Std.Http`'s names for milestone 6.
- `[Name]` moves from Phase 6 to milestone 6. Schemas for models (Phase 6) use the same names.
- C0295's row widens to handlers when the check is built; the new errors (a record whose fields' names meet, `[Name]` misused) get their codes then.
- The loader's parts for requests, serving and JSON go in regions a module that imports none of them doesn't carry.

## Open

- Streamed bodies, in the second cut. WebSockets, later (decision 0072).
- Cookies, HTML forms and multipart bodies: with the framework, which checks an anti-forgery token (decision 0072).
- `cairn check --emit wire` (decision 0072, item 9) and `traceparent` on requests out (decision 0073): milestone 7.
- Which hosts a `Net` grant may reach: Phase 5.
- The pool's and the queue's sizes, from the benchmark.
- Whether `response.Json<T>()`'s tolerance should also be offered to an `extern`'s results.
