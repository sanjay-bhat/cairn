# 7. Runtime and hosts

Status: v0 draft.

## Compilation model

- `cairn build` compiles a whole program, including dependencies, into one Wasm module plus a small JS loader (decision 0004).
- Generic code is instantiated per type and deduplicated. Unused code is removed.
- Binaryen's `wasm-opt` then optimises the module with its Wasm GC passes: the highest level for release builds, a fast one for development (decision 0011).
- From Phase 3, CI tracks benchmarks against TypeScript, Kotlin/Wasm and Rust, next to the size budget.
- **Memory has two kinds** ([decision 0003](../docs/decisions/0003-memory-wasm-gc.md)): objects are collected by the host's garbage collector, and `Bytes` and `Buffer<T>` live in linear memory and are freed at the end of their block where the compiler can tell, or by `using` ([decision 0023](../docs/decisions/0023-scoped-buffers.md)). Cairn has no lifetimes. **What the collector costs a server is measured** from Phase 4's milestone 6 against the same service in TypeScript and in Rust, under load, and a miss that is the collector's is what opens a change to the memory model ([decision 0064](../docs/decisions/0064-memory-at-scale.md)). The bar depends on the kind of host ([decision 0079](../docs/decisions/0079-the-servers-bars-by-host.md)). On a JavaScript engine, whose own memory before the first request is many times a native program's peak, Cairn is held to the same service in TypeScript on the same host, compiled to JavaScript first as one is deployed ([decision 0080](../docs/decisions/0080-the-typescript-the-bar-is-against.md)): its slowest 1% of requests within 1.25× TypeScript's, and its peak memory no more. `cairn run` starts Node with the engine's young generation capped, since the engine sizes it by the machine and not by what the program needs. For a native host, which is not built, the target is the slowest 1% within 1.5× Rust's and peak memory within twice Rust's, and it is a target until it has been measured. The measurement, where it stands against these, and what each number was traced to, is in [bench/serve](../bench/serve/README.md).
- The module carries a custom section with the program's capabilities (chapter 3), and from Phase 4 which host features it needs (the `cairn.needs` section, a name to a line: `jspi` for a program that waits) and which JavaScript modules its `extern` declarations name (below). A development build also carries `cairn.lines`, a table of which line each instruction came from, so a panic's stack names the file, line and column of every frame (decision 0034); a release build leaves it out.

## Mapping to WebAssembly

| Cairn | Wasm |
|---|---|
| `record`, `class` | GC `struct` with a field per declared field. Record fields are immutable; class fields are mutable |
| `enum` | A base GC struct holding a tag (the case's position). Each case with data is a final subtype that adds its fields; a case without data is the base struct |
| tuple | GC `struct`, one type per list of element types |
| `List<T>` | GC struct holding a GC array and a count |
| closures | GC struct with a function reference and captured values |
| interface values | GC struct: object reference plus vtable reference |
| `string` | `externref` JS string, or GC `i16` array (decision 0006) |
| `Buffer<T>`, `Bytes` | Linear memory region plus length |
| `Task<T>` | `externref`, the host's promise. What it settles with is the task's value in a one-field GC struct, so one import (`task_await`) and one export (`cairn.task.run`) serve every type |
| a call that starts a task | A GC struct holding a function reference and the call's arguments, handed to the host (`task_start`), which runs it on a stack of its own |
| capabilities | Imported host functions, grouped by capability |

All struct types of a module are in one recursive type group, so they can refer to each other. References to them are nullable in Wasm, so locals and globals can start empty, but Cairn code never sees a null: the checker makes sure every field is set before it's read (decision 0017).

## Hosts

| Host | v0.1 | Run in CI today (`scripts/test-hosts.mjs`): ten programs that don't wait, two of them `async`, and six that wait, on tasks and on streams | Notes |
|---|---|---|---|
| Browsers | Yes | Chromium 159, Firefox 159, and Safari on GitHub's macOS runner (through `safaridriver`), all waiting | Chrome/Edge 119+, Firefox 120+, Safari 18.2+ (Wasm GC). Waiting needs newer ones: Firefox 153 by Mozilla's notice; Chrome 137 and Safari 27 are reported |
| Node | Yes. A program that waits: from 24.20 | Node 22, 24 and 26: 24 and 26 wait, 22 runs the ten that don't and refuses the six that do at start (exit code 2) | Node 22 and later; waiting needs a release with JSPI on, which 24.20 was the first of the 24s to be |
| Deno | Runs, not promised ([v0.1's promises](../docs/promises.md)) | Deno 2.9.6, waiting | Reported to have what a program that waits needs from 2.4 |
| Edge workers (Cloudflare Workers first) | Yes | `workerd` of 2026-12-03, waiting with no setting | A worker may not compile WebAssembly from bytes: its own module imports the `.wasm` and passes it to `instantiate` as `module` |
| Bun | Runs, not promised | Bun 1.4.5, waiting | Its engine is Safari's |
| Wasmtime and other standalone runtimes | After v0.1 | | As a component (`cairn build --component`), each capability an import of the matching WASI interface |
| iOS and Android, web view | Yes | | A web app, or an app that wraps a web view (Capacitor) |
| iOS, Android and Google TV, native apps | After 1.0 | | A Cairn module inside an app whose screens are SwiftUI or Compose ([decision 0138](../docs/decisions/0138-the-road-to-1-0.md)). Nothing has run on a phone or a TV yet |
| Smart TVs | Device-dependent | | Tizen, webOS and Android TV web apps, where the browser engine supports Wasm GC |
| Apple TV, smart watches | Not planned | | No Wasm GC engine available to apps |

A host provides the imports for the capabilities it grants, chooses model providers for `Llm` and the folders `Fs` reaches, and refuses to load a program that declares capabilities it won't grant.

**A host is promised only when CI runs a program on it** ([decision 0046](../docs/decisions/0046-hosts.md)): one with an `await` and a stream in it, unchanged on each: headless Chrome and Firefox, Safari itself on a macOS runner, Node, Deno and `workerd`. The table's third column is what CI's `hosts` job runs today. Since milestone 5 that program, `tests/corpus/run/streams.crn`, runs on every host but Node 22, with five more that wait, and Node 22 must refuse all six; two programs that are `async` but never pause, one awaiting only calls and one making a stream it never pulls, run on every host, Node 22 included.

## The loader

- `cairn build` writes one module and one loader, and the loader is the same on every host: it finds out where it is and takes what it needs from there. No flag chooses a host.
- It holds only the host functions the module imports. A program without `Net` has a loader with no `fetch` in it.
- **It checks once, when the program starts, that the host has every feature the module says it needs**, and refuses with a message naming the feature and the versions that have it. Nothing fails halfway through a run for want of one. A binding a host doesn't have (the page, outside a browser) is refused the same way.
- It takes the module as bytes or already compiled, for hosts that don't compile at run time.

## Hashing

Each instance of a program hashes `Map` and `Set` keys under a seed it draws from the host, so keys that arrive in a request can't be chosen to collide ([decision 0046](../docs/decisions/0046-hosts.md)).

- **The hash is SipHash-1-3**, the keyed hash Rust and Python use for the same purpose, over a number's bytes or a string's UTF-16 units; a tuple, a record or an enum combines its parts' hashes. A `bool` or a `byte` has too few values to fill a table with, and isn't keyed.
- **The seed is 128 bits from the host's random numbers** (`crypto.getRandomValues`), drawn the first time the program hashes a key: never at start, where an edge worker has none to give, and never before the program makes a map or a set.
- **A seed added to a simpler hash wouldn't do.** A table uses a hash's low bits, and in a multiply-and-add hash a change in a key's high bits never reaches them, whatever the seed: keys could still be chosen to land in one place. Which keys collide has to depend on the seed, and a keyed function designed for that is what makes it so.
- **The seed never shows.** Maps and sets keep the order their keys were added (decision 0020), so no output, test or recording depends on it; it needs no capability and is not recorded. The module exports its three hash functions (`cairn.hash.int`, `cairn.hash.long`, `cairn.hash.string`) so that a test can hold them to SipHash's own answers; it exports no seed.
- **This is not `Std.Crypto`** (below). It guards how fast a table is, not a message, and its steps are additions, rotations and exclusive-ors, with no branch and no lookup that depends on the seed. It has to be in the module: the platform's keyed functions are asynchronous, and finding a key in a map can't wait.

## Serving HTTP

```cairn
using Std.Http;
uses Serve;

await Http.Serve(request => Response.Text($"hello from {request.Path}"));
```

Built ([decision 0078](../docs/decisions/0078-http-requests-and-serving.md)) on Node, Deno, Bun and Cloudflare's `workerd`, which CI holds to the same answers; streamed and binary bodies are the part still to come.

- A program serves by handing the host a function from a `Request` to a `Response`. It needs `Serve`, and whatever its handler uses (chapter 3). The handler may wait or not: a plain function stands where a task-returning one is wanted (chapter 4).
- **A request has** `Method`, `Url`, `Path`, `Query(name)`, `Header(name)`, `Text()`, `Bytes()` and `Json<T>()`; **a response is made by** `Response.Text`, `Response.Json`, `Response.Bytes(bytes, contentType:)`, `Response.Status` or `Response.Invalid`, then `WithStatus`, `WithHeader` and `Public(maxAge)`. `Request.Get(path)`, `Request.Post(path, body)` and the other verbs make a request by hand, and a response says what it is (`StatusCode`, `Header(name)`, `Content`), so a test calls its handler directly, with no network and no grant.
- **A request's body is text or bytes, by its `Content-Type`** ([decision 0082](../docs/decisions/0082-bodies-of-bytes.md)). One sent as text (any `text/` type, JSON, a URL-encoded form, or no type) has to be UTF-8, or it is refused before the handler. Any other type (`image/png`, `application/octet-stream`, `multipart/form-data`) reaches the handler as the bytes that were sent. `request.Bytes()` gives either as bytes, and `request.Text()` gives either as text, reading bytes that aren't UTF-8 as U+FFFD, as a browser's `text()` does. `request.Json<T>()` wants `application/json` whichever it was, and is an `Err` for bytes that aren't UTF-8. `Body.Bytes` and `Response.Bytes` copy the buffer they are given, so it stays the caller's to change or free, and `Bytes()` gives a buffer of the caller's own each time. Streamed request bodies are not built.
- **A streamed answer is a stream the handler returns** ([decision 0083](../docs/decisions/0083-streamed-answers.md)): `Response.Stream(bytes, contentType:)` from a `Stream<Bytes>`, `Response.Lines(lines, contentType:)` from a `Stream<string>` (each item, then a line break), and `Response.Events(events)` from a `Stream<ServerEvent>`, as `text/event-stream`. Its status and headers go out when the handler returns; the host asks for the next item when the reader has taken the last, so a slow reader slows the producer with nothing growing between them. A reader who leaves ends the stream as leaving a loop does: the producer is cancelled where it waits, and so are the tasks it owns, a model call among them. A reader that takes nothing for 30 seconds is given up on; nothing limits how long a stream that moves may last. A panic in the producer, or the server stopping, cuts the connection, so the reader sees a failure and never a short answer that looks whole. A `HEAD` request, and a status with no body, never start the producer. An events answer is never `Public`, carries `X-Accel-Buffering: no`, and has a comment line sent when nothing has gone for 15 seconds; a line break in an event's data starts another `data:` line, and one in its name or id ends it. The request's one log record is written when its stream is over, with the bytes sent and how it ended (`finished`, `left`, `stalled`, `panic`, `stopped`, `empty`). The instance is the request's until then, so the pool's size is also the most streams in flight. The host's configuration changes the two times (`serve.stall`, `serve.quiet`); the program can't.
- **Each request in flight has an instance of the program to itself.** An instance runs the entry file's statements up to `Http.Serve`, then answers one request after another; the host keeps a pool of them (256 unless it says otherwise), each made when a request first needs it, a request that finds none free waits in a bounded queue (as long as the pool, 256), and past that it gets a `503` with `Retry-After`. The sizes are from decision 0064's benchmark: an instance costs about 110 KB and 0.6 ms to make, and a queue as long as the pool keeps a waiting request to about one request's time more. So what comes before `Http.Serve` runs once for each instance, not once for the program.
- `Http.Serve` is `async` and finishes when the host stops serving: an interrupt (`SIGINT`, `SIGTERM`) stops the listening; a request waiting for an instance, or reaching the server after, gets a `503`; a request in flight is let finish, a streamed answer running on, for up to 10 seconds the host's configuration sets (`serve.drain`), and what is left then is cut off, a `503` for an answer not yet given ([decision 0084](../docs/decisions/0084-a-stop-lets-requests-finish.md)). Then `Http.Serve` returns in each instance, and the statements after it run. The handler is borrowed for that long. **`cairn run` hands an interrupt or a request to stop sent to it alone on to the program**, as `docker stop` and Kubernetes send one to the process they started, and ends as the program did: 0 for one that stopped serving, 130 or 143 for one the signal ended. A terminal's Ctrl-C reaches both, so the program takes the same signal twice within a second for one; a second after that ends it at once. A program that computes without pausing hears neither, so `cairn run` ends one that serves when it has shown no sign of life for 10 seconds since it was told to stop, or is still running a second after it was told again, and exits with 130 or 143 ([decision 0107](../docs/decisions/0107-a-stop-and-a-pin-are-kept.md)).
- A program is started once it is serving: the loader's start is over when the entry file's statements have finished or have reached `Http.Serve`. On an edge worker the program starts with the first request, so nothing of it runs or waits before one.
- **In a worker, each request has an instance made for it.** A worker's host (Cloudflare's, a browser's) ends what a request started when the request is over, and lets no other request wake it. So there an instance answers one request, its `Http.Serve` returns, the rest of the program runs, and the answer goes out when it has finished. A host that knows better says so (`serve: { fresh: false }`).
- **The host decides where it listens.** The program names no port and no address: on an edge worker the platform calls the handler (`serve.handle(request)`), and elsewhere the loader listens where the host's configuration says: `cairn run --listen 127.0.0.1:3000`, the same flag on a built program, `CAIRN_LISTEN`, or `PORT`, and `127.0.0.1:8080` with none of them. A program that offers its tools ([chapter 5](05-ai.md#your-tools-for-other-agents)) also takes `--listen stdio`, and then opens no port: messages come over its input and output. An address that isn't this machine's own is refused at start ([decision 0072](../docs/decisions/0072-serving-state-and-caches.md)); saying that TLS or a layer that authenticates stands in front, which would allow one, isn't built yet. Where the loader listens itself, it answers only to this machine's own names at the port it listens on (`127.0.0.1` and the rest of `127.0.0.0/8`, `[::1]`, `localhost` and names under `.localhost`) and to names the host lists (`CAIRN_HOSTS`, or `serve.hosts`), for a proxy in front: a request for any other `Host` is refused with `421`, since a page whose name is made to point at this machine would otherwise reach the server as its own origin (DNS rebinding). A request that changes something (any method but `GET`, `HEAD` and `OPTIONS`) sent from a page whose `Origin` isn't one of those names is refused the same way. A worker handed its requests (`serve.handle`) is left to its platform.
- **`cairn run` starts Node with the engine's young generation capped**, at 8 MB a half (`--max-semi-space-size=8`), for every program and not only one that serves ([decision 0079](../docs/decisions/0079-the-servers-bars-by-host.md)). V8 lets that part of its heap grow to what the machine has, not to what the program needs, and a server that allocates steadily fills it. The program's owner says otherwise by setting the size themselves in `NODE_OPTIONS`, and then `cairn run` passes none. A built program started with `node` directly is started as Node starts anything: give it the same flag to have the same memory. The engine doesn't let a running program set it.
- **Limits come before the handler, and before the caller is known**: a body over 1 MiB is a `413`, more than 100 headers a `431`, a body sent as text that isn't UTF-8 a `400`, and JSON nested past 32 levels an `Err`. The bodies still arriving at a server hold at most 64 MiB between them: one that finds no room is a `503` with `Retry-After: 1`. A request has two minutes to arrive in, and under Node its headers have 20 seconds; Deno and Bun don't let a host say how long headers may take. (`serve.bodies` and `serve.arrive` in the host's configuration change the two.) Tighter limits for a caller not yet identified wait for identity, and a streamed response's cap for streamed bodies.
- **A request body is JSON sent on purpose.** A `POST` a browser could send from another site without asking first (no header of the page's own, and no `Content-Type` or a form's) is refused with a `403` before the handler runs; `PUT`, `PATCH` and `DELETE` a browser always asks about first. A `POST` with no `Content-Type` or a form's is refused as well, whatever other headers it has, when the browser says it comes from another site: `Sec-Fetch-Site: cross-site`, or, without that header, an `Origin` that isn't the request's own host (`Host`, or `X-Forwarded-Host` from a proxy) or is `null`, which any site's sandboxed page sends. A tool or a webhook sends neither. Serving forms, with an anti-forgery token, isn't built. `request.Json<T>()` takes `application/json` and `+json`, and decodes strictly: a property `T` doesn't have is an `Err` naming it and the nearest field, and two equal keys are refused. `Response.Invalid(error)` turns that `Err` into a `400` saying where, what was wanted and what was found, with no Cairn name in it. Where Cairn is the client, unknown properties are ignored.
- **A panic ends its own request** (chapter 4), and the instance it happened in, which the pool replaces. A response never carries a panic's message, a stack, a file name or a Cairn name: the host logs them under a request id, and the `500` carries the id, in `X-Request-Id` and in its body.
- **A response is `Cache-Control: no-store` unless it is declared public.** `Public(maxAge)` is set aside, with a warning in the log, when the handler read `Authorization` or `Cookie`: the response goes out `no-store`. The host writes `Vary` from the headers the handler read, and `Cache-Control`, `Vary`, `Content-Length`, `Trailer` and the connection's own headers are the host's whatever the handler set. An answer that can't be sent is a `500`, or a dropped connection when part of it has gone, with an `ERROR` in the log; no other request is touched. A header whose name or value would start another header is dropped.
- **A handler keeps no state** (chapter 3), so nothing it does reaches another request: one that reads or changes a top-level value that can change, itself or through what it calls, or a lambda that does so to a variable from outside itself, is an error (C0295). So is one that reaches, from outside itself, a function value, an interface's value or a type parameter's that the checker can't follow: a function that another function made (`Http.Serve(Make())`), or `let store: Store = ...` where the value's own type can change, may keep what one caller sent and give it to the next. A `let` given a lambda, a function's name or a value of a type that can't change is followed, and stays allowed. A constant it only reads is no state. Nor is what the checker can see never changes: a list, a map, a set or a deque written out in a top-level `let`, of values that can't change, which the file only indexes, loops over, asks by the language's own members (`Get`, `Contains`, `Count`, `Select` and their like, and none an `extend` adds) or writes as JSON; a `Response` made there whole, not a stream; and an object of a class of the entry file whose fields hold values that can't change and are assigned only by its constructor, on the object it is making. One use that isn't among these, such as passing the list to a function, and it is state again.
- **The host writes one log record for each request** ([decision 0073](../docs/decisions/0073-logging.md)): the event `http.request` from the logger `Std.Http`, with the method, the path, the status, how long it took and the request's id. Where the loader itself listens (`cairn run` on Node), the record is written once the answer has been handed to the connection, in the same turn of the host's loop, so that no caller waits for a line it never sees; a host that calls `serve.handle` has the record by the time it has the answer. A server that stops writes every record still owed before it has stopped.
- **A cancelled call never leaves its connection to the next caller.** Once a request has been written on a pooled connection (a database's, a cache's), cancelling the task that wrote it never returns the connection to its pool until the reply has been read and dropped; past the adapter's limit the connection is closed. Where the protocol carries request ids, each reply is checked against its request.
- **JSON is written in camelCase** ([decision 0078](../docs/decisions/0078-http-requests-and-serving.md)): a field `FullName` is the property `fullName`, and `[Name("full_name")]` on a field gives it another name both ways (C0298 when written wrong). A server reads exactly those names. A client reading an API it doesn't own (`response.Json<T>()`) matches a property to a field without regard to case, `_` or `-`, an exact match winning and two properties for one field an `Err`; `strict: true` makes it exact.
- **`Std.Json` is the reading and writing itself**, built: `Json.Write(value)` gives the text, and `Json.Read<T>(text)` a `Result<T, JsonError>`, exact unless `strict: false`. A `JsonError` says where (`$.items[2].cents`), what was wanted and what was found.

  ```cairn
  using Std.Json;

  record Repo(string FullName, [Name("stargazers_count")] int Stars, string? Description);

  string Card(string body) {
      let read = Json.Read<Repo>(body, strict: false);
      return if (read is Ok(repo)) $"{repo.FullName}: {repo.Stars}" else "not a repository";
  }
  ```

  | Cairn | JSON |
  |---|---|
  | `int`, `byte`, `long`, `float`, `double` | A number. A `long` keeps every digit, read and written. JSON has no `NaN` and no infinity: writing one is a panic that says where it is (from `0.2`, [decision 0141](../docs/decisions/0141-what-0-2-breaks.md); it was written `null`), and a `double?` says that there may be no number |
  | `bool`, `string` | `true` or `false`; a string |
  | A record | An object, a property for each field. A `None` is left out |
  | An enum's case | Where no case of the enum carries data, its name: `"Red"`. Where any does, every case is an object whose `kind` is its name, beside its fields: `{"kind": "Car", "doors": 4}`, and `{"kind": "Bicycle"}` for one with none |
  | `T?` | The value, or nothing: a property left out, or `null` |
  | `List<T>`, `Set<T>`, a tuple | An array. A set given an item twice is an `Err` |
  | `Map<string, V>` | An object. Any other `Map<K, V>`: an array of pairs |
  | `Result<T, E>` | `{ "ok": true, "value": ... }` or `{ "ok": false, "error": ... }` |
  | `Patch<T>` | Left out for `Keep`, `null` for `Clear`, the value for `Set` |

  What JSON can't carry is refused where it is written or read (C0299): a class, a buffer, a `Deque`, a function, a task, an opaque type, two fields of a record a client would take for one property, and a type parameter, since the type has to be known there. The reader is the loader's own, since JavaScript's can't see a key given twice, keeps no limit on depth and loses a `long` past 2^53: a key given twice is an `Err`, and so is a value nested more than 32 deep. A number that reading would change is an `Err` too: a `long` is exact in digits alone, however large, and with a fraction or an exponent only up to 2^53 (`9007199254740993.0` is refused, since a `double` has already lost its last digit), and a number no `double` holds (`1e400`) is not read as a `double`.
- **Requests out need `Net`**, built: `Http.Get`, `Post`, `Put`, `Patch`, `Delete` and `Send` give a `Result<HttpResponse, HttpError>`, where a response of any status is `Ok` and `Err` means none arrived. Every request has a timeout, 30 seconds unless `timeout:` says otherwise; a response is read up to 10 MB; the loader follows at most 5 redirects itself, one hop at a time, never from `https` to `http`, and without the caller's `Authorization` or `Cookie` once the origin changes; only `http` and `https` are requested. Cancelling a task aborts its request. In a browser the browser follows redirects, since a page's script can't see one; where a run is granted hosts by name, or the request carries a secret, a redirect there is `Refused`. Which hosts a request may reach is the grant's to say ([chapter 3](03-permissions.md#at-run-time)), and `auth:` sends a secret with it ([Settings and secrets](#settings-and-secrets)).

  ```cairn
  using Std.Http;
  using Std.Time;

  record Repo(string FullName, [Name("stargazers_count")] int Stars);

  async Result<Repo, HttpError> Load(string name) uses Net {
      let response = await Http.Get($"https://api.github.com/repos/{name}", headers: ["Accept": "application/json"], timeout: Duration.Seconds(5L))?;
      return response.Json<Repo>();
  }
  ```

  A body is `Body.Json(value)`, `Body.Form(["amount": "500"])` (as an HTML form sends one, each name and value encoded), `Body.Text(...)` or `Body.Bytes(...)`; `Http.Encode(text)` makes a text safe as one part of an address. Every member is in [the standard library's page](../docs/standard-library.md).

  `response.StatusCode`, `response.Ok` (a 2xx), `response.Header(name)` (whatever its case), `response.Text()`, `response.Bytes()` and `response.Json<T>()`, which reads as a client reads (above) unless `strict: true`. **`await Http.Stream(request, timeout:, idle:)`** gives an `HttpStream` as soon as the status and headers have come, any status being `Ok` as with `Send`: its body is read once, as bytes (`Bytes()`), lines (`Lines()`, without their line breaks) or server-sent events (`Events()`, read as the format says: `data:` lines joined, comments and `retry:` passed over, the last id kept until another is given, and an event the body ends in the middle of dropped), each a stream of `Result`s whose failure is its last item: `Unreachable` when the connection ends before the body, `TimedOut(idle)` when nothing more arrives for `idle` (30 seconds), `TooLarge` for a line or an event over 1 MiB, `Mismatch` for one that isn't UTF-8 (reported at the piece it arrived in). `Collect()` reads the rest whole, up to 10 MB. Reading it needs nothing: the request was made by whoever could. Leaving the loop that reads it ends the request, and so does starting none within `idle`. `response.Received()`, on a handler's `Response`, is the same view of it with no network, for a test. A response is text when it says it is (or says nothing) and is UTF-8, and bytes otherwise, which `Text()` reads with U+FFFD for what isn't UTF-8 and `Bytes()` gives as they came. A body is `Body.Json(value)`, `Body.Text(text)` or `Body.Bytes(bytes, contentType:)`.
- Built in milestone 6, buffered bodies first and streamed ones after.

## Settings and secrets

Built in Phase 5's third milestone ([decision 0100](../docs/decisions/0100-a-key-is-used-not-read.md)).

```cairn
using Std.Env;
using Std.Http;

async Result<HttpResponse, HttpError> Charge(Secret<string> key, int cents) uses Net
    => await Http.Post("https://api.stripe.com/v1/charges", Body.Form(["amount": $"{cents}"]), auth: Auth.Bearer(key));

string Port() uses Env => match Env.Get("PORT") {
    Ok(port) => port,
    Err(_) => "8080",
};

Result<Secret<string>, EnvError> Key() uses Env => Env.Secret("STRIPE_KEY");
```

- **`Env.Get(name)`** gives a setting as text, for a host that grants `Env(name)`. `EnvError.Missing(name)` says it isn't set, and `EnvError.Refused(name, why)` that the host doesn't grant it, or lists it as a secret.
- **`Env.Secret(name)`** gives a `Secret<string>`, for a host that names that secret and where it may go. The program holds no text: the host keeps it. In a page it is always `Refused`, since whoever opens a page can read what it holds.
- **`Secret<T>`** is a type of the language, seen without a `using`. It shows as `Secret(***)` wherever a value becomes text, inside any other value too. It has no `==` and no order (C0204), no JSON (C0299), nothing to say in a log (C0304), no place in a request's body (C0305), and doesn't cross to a binding's JavaScript (C0274). `Secret.Of(value)` makes one from what the program has, such as a token in an answer; what it was made from isn't hidden.
- **`Auth`** says how a request sends one: `Auth.Bearer(key)`, `Auth.Basic(user, password)`, or `Auth.Header("x-api-key", key)`. Every method of `Http` takes `auth:`, and so do `Request`'s, for `Http.Send` and `Http.Stream`. The host puts the text in as the request leaves:
  - A secret named with `crypto:hmac`, `crypto:seal` or `crypto:sign` is a key that `Std.Crypto` may use for that, and goes nowhere unless a host is named too ([Cryptography](#cryptography)).
  - A secret of the host's goes only to the hosts named for it, in `Authorization` or in the one header named for it (`"api.example.com in x-api-key"`). One the program made goes to any host it may reach.
  - Never over plain `http`, except to this machine, and never on to another origin in a redirect.
  - The white space at a key's ends isn't sent, except in a password of `Basic`.
  - A secret of the host's is taken out of every answer the run is given, whichever host it comes from and whether or not the request carried it ([decision 0111](../docs/decisions/0111-every-answer-is-cleared.md)): its text as it is, under the escapes of JSON, JavaScript, a URL or a page, and in base64 or hex, whatever stands around it there (its `Basic` form is one), and any of these inside another, each shown as `***`. A request that fails says why in the loader's own words, never the engine's. So does a program that never asks for the secret. How long such a run's answers were isn't said (`content-length`), and a streamed line that ends in a letter or a digit is kept until one that doesn't has come, since a key in base64 could go on there. Where every line ends so, as in CSV without quotes, they come some 4 to 8 KB at a time, or when the answer ends. A service that sends slowly, or waits for an answer to such a line before it sends another, should send JSON or server-sent events: until something is let go the program has nothing, and `idle` ends a request whose service has gone quiet. One of fewer than eight characters isn't taken out, since it would match by chance.
  - Such a host is asked for whole answers, uncompressed: a request with `Range` or `If-Range` is `Refused`, and so is an answer that is a part (`206`) or in a coding the host can't undo, since half a key looks like nothing.
  - A streamed answer from one arrives a line at a time or, where a stretch holds no line break, about 4 KB behind, once 8 KB are there (more, for a key of over 85 bytes, and for one of several lines whether or not there are line breaks). One that costs far more to read than it is long, as only text made to does, ends there with `***`. How it is cut up says nothing about the key.
- **`key.Reveal()`** gives the value and uses `Reveal`, which nothing else covers. `cairn why Reveal` lists every function that can.
- **The headers that say where a request goes and where it ends** are the host's, with or without a secret: a `Host`, `Content-Length`, `Transfer-Encoding`, `Connection`, `Keep-Alive`, `Proxy-Connection`, `Upgrade`, `TE`, `Trailer` or `Expect` of the program's own is `Refused`, unless it is the `Host` or `Content-Length` the host would write.
- `cairn test` gives a test no secrets. A function that takes a `Secret<string>` is tested with one made by `Secret.Of`.

**What this doesn't promise:** a service that repeats a key in some other form (reversed, in halves, as hex) gets past the host, a key used within its host can do all it can do there, and a binding's JavaScript has the host's whole power.

## Files

Built in Phase 7 ([decision 0132](../docs/decisions/0132-files-arguments-and-input.md)), on Node, Deno and Bun. A browser and an edge worker have no files, and refuse a program that uses them when it loads.

```cairn
using Std.Fs;

uses Fs;

// cairn run --grant "Fs.Read(./data),Fs.Write(./out)" titles.crn
let titles: List<string> = [];
await foreach (line in Fs.Lines("data/films.csv")) {
    if ((line?).Split(",") is [title, _]) {
        titles.Add(title);
    }
}
(await Fs.WriteText("out/titles.txt", titles.Join("\n")))?;
```

- **Reading, `Fs.Read`:** `ReadText` and `ReadBytes` give a whole file, `Lines` a stream of its lines, `List` what is in a folder, by name, and `Info` a file's size and when it changed, or `None`. **Changing, `Fs.Write`:** `WriteText` and `WriteBytes` put a whole file in place of what was there, `AppendText` adds at its end, `MakeFolder` makes one and those above it, and `Delete` takes away a file, or a folder with nothing in it.
- **Each gives a `Result`,** with `FsError`: `NotFound(Path)`, `Refused(Why)`, `NotText(Path)`, `TooLarge(Limit)` or `Failed(Why)`. Text is UTF-8. A file that isn't is `NotText`, never text with holes in it.
- **A path** is relative to the project's folder, or to where the command is run for a program that is one file, or absolute. It has to be in a folder the run was granted ([chapter 3](03-permissions.md#at-run-time)).
- **`Fs.In("pages")` is a `Folder`,** with the same calls. No name given to it leads out: `Fs.In("pages").ReadText(name)` is safe with a `name` that a visitor sent. It grants nothing by itself.
- **A save takes the old file's place whole.** Whoever reads meanwhile finds the old one or the new one. Its mode stays as it was; an access list, which macOS and Windows have, isn't carried over. A file that is only for reading isn't saved over. `AppendText` adds to the file itself, so a disk that fills may leave a part of what was added.
- **What isn't reached in a granted folder:**
  - anything through a link, wherever it leads. The granted folder may be a link itself, and where it leads is settled before the program runs: not out of the project it is in, nor out of the folder paths start from, nor, for a path such as `../shared`, out of the folder its dots come to, nor to a name that starts with a dot which the grant doesn't have;
  - a name that starts with a dot, unless the grant names it (`Fs.Read(./data/.cache)`), and `List` leaves it out. An unseen character before the dot makes no difference;
  - what isn't a file or a folder: a pipe, a device. The program isn't made to wait for one;
  - the project's database, under any name, whether or not the program has one: only `Std.Db` opens it ([chapter 8](08-databases.md)), and a copy of it beside it, which `cairn db` makes there, is reached by nothing: a copy in another folder is a file like any other;
  - on Windows, a name the system reads as another: `NUL`, `a.txt:hidden`, `a.txt.`, `ENV~1`; on a Mac, one with a character (`U+F000` to `U+F0FF`) that some disks take for a dot or a colon.
- **What a folder granted to write may not hold:** `cairn.toml`, `cairn.lock`, `.cairn`, `package.json`, `package-lock.json`, `node_modules`, `.git`, the program, the JavaScript it is handed and what that imports by a path written out in it, there already or not, and a project's `src`, `tests`, `db` and `AGENTS.md`, with the files under its `[modules]`, and the same of each package that its `[dependencies]` lead to. A project is any folder with a `cairn.toml`, above the granted one, above where paths start or above the program's own file, whoever starts the program. A program that could change those could change what its next run is granted. Such a run is refused before it starts, and before any JavaScript it is handed is run. A project further down in a granted folder isn't looked for: grant a folder that holds only data.
- **It may hold `evals` and `recordings`,** which are data: rows, and what models answered. Whoever grants those lets the program change what the next `cairn test` and `cairn eval` are judged by.
- **No `cairn.toml` is written or taken away,** in any folder: it would make a project of that folder, and the next run would be held to it. Nor is a `package.json`, a `package-lock.json` or a `node_modules` in the very folder paths start from. A visitor may name a file as they like, and can't stop the next start.
- **Limits:** 64 MiB for a file read or written whole, 1 MiB for a line, 100,000 names for a folder, 100 folders in a path.
- **A call that is given up on** (`WithTimeout`, a race that is lost, a visitor who leaves) closes what it had open, and begins no change afterwards. A step the system was already doing may still finish, so a line can be added just as its time runs out.
- **While another program changes the folder:** on Linux and macOS a folder is held by what is open and not by its name, so one that is swapped for a link, or one above it, gives nothing from outside and has nothing changed there. On Windows, and on a Mac's exFAT or FAT disk, what was opened is compared with its name five times over before a byte is read or written, so that nothing outside is read, listed or overwritten unless the folder is swapped ten times, each at its moment; and one swap at that very moment could have an empty file or folder made elsewhere, or a file taken away. A save there keeps its new file open until it has its name, since Windows moves no folder that a file is open in; elsewhere it makes the file in a folder of its own, and names it from there. [The threat model](../docs/threat-model.md) says what else isn't held.
- **In `cairn test`,** each test has a folder of its own, with a copy of the project's `tests/files` in it, where its paths start. No grant is asked for, it may write 256 MiB in all, and what it changes is gone afterwards. `tests/files` may not be a link.
- **From JavaScript:** `instantiate({ grant: ["Fs.Read(./data)"], files: { folder: "/srv/shop" } })`. `folder` is where paths and grants start, this process's own if it isn't said; `program` is a list of what no grant to write may hold besides the names above. A host that hands the program JavaScript of its own (`modules`) lists its files there: the loader is given functions, and can't know where they came from.

## What a program is handed

**Its arguments** are what follows `--`, as `args` or as `Main`'s one parameter ([chapter 1](01-syntax.md#source-files)). They need no permission.

```text
cairn run --grant "Fs.Read(./data)" films.crn -- data/films.csv 1979
node films.mjs --grant "Fs.Read(./data)" -- data/films.csv 1979
```

- **Nothing after `--` is read as an option,** by either command or by a built program, whether or not it uses `args`: a script may hand on a text it was given. Bun takes a `--` that comes first for its own, so there it is written twice: `bun films.mjs -- -- data/films.csv`.
- A built program that uses `args` refuses a word before `--` that is no option (exit code 2), and `cairn run` refuses a second file. A forgotten `--` isn't passed over.
- From JavaScript: `instantiate({ args: ["data/films.csv"] })`. Every instance a server makes gets a list of its own, and a handler may not change it (C0295).
- In `cairn test` it is empty.

**Its input** is what is typed or piped in, with `uses Stdin`:

```cairn
uses Stdin;

var longest = "";
while (await Console.ReadLine() is Some(line)) {
    if (line.Length > longest.Length) {
        longest = line;
    }
}
Console.Print(longest);
```

- `Console.ReadLine()` gives a `string?`: the next line without its line break, or `None` once there is no more. `Console.ReadAll()` gives all that is left.
- It is read only when asked for. Two tasks that ask take turns, and a line one of them has given up on (`task.WithTimeout(...)`) stays for the next.
- It is UTF-8: a byte that isn't becomes `U+FFFD`, and a mark at its start is left out. A line, or all that is left, of more than 64 MB is a panic, and so is an input that can't be read, as a folder can't.
- From JavaScript a text can stand in for it: `instantiate({ input: "one\ntwo" })`. A host with no input, as a browser, has to give one. In `cairn test` it is empty.

## Logs

```cairn
record Order(string Id, int Cents);

void Charge(Order order, int cents) {
    Log.Info($"charging {order.Id} for {cents}");
    Log.Error($"refused {order.Id}", error: "card declined");
}
```

- **`Log` is in the prelude and uses nothing**, like `Console` ([decision 0073](../docs/decisions/0073-logging.md)). `Debug`, `Info`, `Warn` and `Error` take a message written at the call, a literal or `$"..."`, which the compiler splits into a fixed template, the record's `event`, and named, typed attributes. A string made while running is an error (C0296), so every record of one kind has one template to search by.
- **Each value in the message is a name or a chain of members** (C0297), and that names its attribute: in snake case, joined by dots, as OpenTelemetry writes them (`{order.Id}` is `order.id`, `{customerId}` is `customer_id`, and `{this.Total}` is `total`). A record or an enum value becomes an object with its fields named the same way. An attribute whose first part is one of the record's own keys (`level`, `message`, `trace_id`, ...) goes under `attributes`, so no value can set them. `error:` takes any value: `error.kind` is its record's type or its enum's case, `error.message` the value as it prints.
- **A call asks the host first whether its level is on**, and only then works out its values, each once. A user's own declaration named `Log` hides this one, as with `Console`.
- **`Log.With(order.Id, customerId)` adds attributes to every record until its function returns** ([decision 0087](../docs/decisions/0087-logs-and-tracing-as-built.md)), by any way out, in that function and all it calls. Each value is a name or a chain of members, named as a message's are (C0297). It is one of its function's own statements, never inside an `if`, a loop or another expression (C0300), so it runs at most once a call. A task started meanwhile is given a copy; a record's own attribute wins over one of the same name, and a later `Log.With` over an earlier.

  ```cairn
  record Order(string Id, int Cents);

  void Charge(Order order, string customerId) {
      Log.With(order.Id, customerId);
      Log.Info($"charging {order.Cents}");
  }
  ```
- **A served request has a trace** (decision 0087). `Http.Serve` takes the trace id and the caller's span from a valid incoming `traceparent` (version `00`, lowercase hex, ids not all zeros, sent once) or draws a new trace, and draws a span id for the request. Every record its tasks write, and the request's own line, carry `trace_id` and `span_id`, and the line carries the caller's span as `parent_span_id`. The request id, `http.request.id`, is always the server's own: a client chooses its trace, never its request id.
- **A request going out sends `traceparent` only to a host the host names** in `CAIRN_TRACE_TO` (`api.internal.example`, or `*.internal.example` for those under it, commas between). With none named, none is sent, so no third party sees a trace id. A request made outside a served one starts a trace for its root. Each hop of a redirect is held to the list again. A program that sets `traceparent` itself has chosen to, and the host adds none.
- **A record is an OpenTelemetry log record.** Written to a stream it is one JSON line with the keys Datadog, the OpenTelemetry Collector and Elastic read without setup (`timestamp`, `level`, `message`, `event`, `service`, `env`, `version`, `logger.name`, `trace_id`, `span_id`, the attributes, `error.kind`, `error.message`, `code.file.path`, `code.line.number`, `seq`); exported, it is OTLP. `logger.name` is the namespace of the file the call is in (`main` in a program of one file). `service` and `version` are the package's name and version from `cairn.toml`, unless the host's `CAIRN_SERVICE` or `DD_SERVICE` and `DD_VERSION` say otherwise; `env` is `CAIRN_ENV` or `DD_ENV`.
- **The compiler lists every event** in the module's `cairn.logs` section, one JSON line each (level, template, attributes and how each crosses, logger, file and line), so a record crosses as the event's number and its values.
- **The host decides where records go.** On a terminal they are drawn for a person, one coloured line each; otherwise JSON lines on stderr, or stdout where `CAIRN_LOG_STREAM=stdout`; in a browser or a worker, `console.debug`, `info`, `warn` or `error` with the record. `cairn test` keeps each test's records with what it printed, and a host that embeds the program takes them itself with `instantiate({ log })`. From Phase 5, `[log] export = "datadog"` or `"otlp"` in `cairn.toml` sends them, with the key read from the host's environment: the program holds no key and names no destination.
- **Levels are the host's.** `INFO` and above are written unless `CAIRN_LOG` says otherwise: `CAIRN_LOG=debug`, `warn` or `off`, and per namespace, `CAIRN_LOG=info,Acme.Billing=debug` (a namespace's setting covers those inside it). A host that embeds the program passes `logLevel` instead.
- **Nothing in a logged value is read for directives**, every control character is escaped (in JSON, U+0000–U+001F as JSON does, and U+007F–U+009F, U+2028 and U+2029 too; on a terminal, as `\u{1b}`), and attribute names come from the compiler. A `Secret<T>` can't be logged, and a `[Personal]` value is dropped, masked or hashed as the host's policy says (Phase 5).
- **A log call never waits and never fails the program.** A disabled level evaluates nothing. A string longer than 8,192 characters, a list or map past 100 items and a value nested past 8 levels are cut, and the record says `"cairn":{"truncated":true}`. Each event is written at most 100 times in a second, then one time in a hundred; `WARN` and `ERROR` never are sampled.
- **A panic is one `FATAL` record** (decision 0087), logger `cairn`, event `panic`, with `error.kind` `Panic`, `error.message`, `error.stack` (the Cairn frames), the trail as `cairn.crumbs`, and the trace when there is one. A served request's panic writes it beside its `500` line. A panic in a task an earlier request left running is that request's record, with its trace and its trail, and the request that only lost its instance is answered `500` with `error.kind` `InstanceLost`. On a terminal the panic's own report is what a person reads, so the record isn't drawn there; the trail is printed under the report instead. A program that never logs reports a panic as before.
- **`[log] release = "info"`** in `cairn.toml` (or `"debug"`, `"warn"`, `"error"`) leaves the calls below that level out of `cairn build --release`: no event, no crumb, nothing evaluated. Without it a release build keeps every call, and `CAIRN_LOG=debug` can still turn `Debug` on.
- **`cairn check --emit logs`** prints the program's events, one JSON line each: level, template, attributes with their types, logger, file and line, and each `Log.With`. `cairn check --emit wire` prints what crosses the program's edge, each with the chains of calls that reach it: requests out (what they are sent to, what their bodies are written from and their responses read as, in the function that makes them), what a server takes and answers (read from its handler), and every `extern`. Both are in `--emit reach` too, so the pull-request Action says when either changes.
- **A failure carries what led to it** ([decision 0075](../docs/decisions/0075-crash-trails-receipts-and-checked-proofs.md), built by decision 0087). The host keeps a short trail for each request, test or run: every `Log` call, written or not (its level and template, and its record's `seq` when written), every request out (its method, its host, its status or how it failed, its duration), and every call of a model, a tool, the database or a file, with what [its trace](#what-a-run-did) says of it, as names and numbers only, never a value, a path, a query or a header. The panic's record and a 5xx's line carry it as `cairn.crumbs`; a failed test's report and an agent's failed run will. The program can't read it; `[log] crumbs = 50` sets its length, `0` turns it off, 1,000 at most. A panic's report at a terminal shows the last twelve.
- Built in milestone 6: `Log` and the four levels, the table of events, where records go, levels, escapes and limits. Built in milestone 7: `Log.With`, trace context in and out, the panic's record, the crash trail, `[log] release`, `--emit logs` and `--emit wire`. Export, secrets and personal data in Phase 5.

## What a run did

`cairn run --trace calls.jsonl` adds a line of JSON to that file for each call the program makes, as the call ends, so a run that crashes has left all of them ([decision 0133](../docs/decisions/0133-traces-and-costs.md)). A built program takes the same option.

```json
{"trace":1,"program":"main","at":"2026-12-28T17:10:26.662Z"}
{"n":1,"at":"2026-12-28T17:10:26.841Z","llm":"default","model":"claude-haiku-5-5","ms":257,"tries":2,"cacheRead":2000,"in":102,"out":12,"cost":0.000362,"ended":"tools"}
{"n":3,"by":2,"at":"2026-12-28T17:10:27.099Z","db":"update","table":"claims","rows":1,"ms":1,"ended":"ok"}
{"n":2,"by":1,"at":"2026-12-28T17:10:27.097Z","tool":"PayClaim","changes":true,"ms":5,"ended":"ok"}
{"total":3,"ms":441,"in":102,"out":12,"cacheRead":2000,"cost":0.000362,"exit":0}
```

- **Every line has** `n`, its number in the order the calls began; `at`, when it began; `ms`, how long it took; and `ended`. `by` is the number of the call it was made for: a tool's is the question whose answer asked for it, and what a tool or a transaction did has the tool's or the transaction's. In a served request it has the `trace_id` that the request's log records have.
- **What it was** is one of these:

  | Field | Says | With |
  |---|---|---|
  | `llm` | the model's name in the project | `model`, `tries` (how many times it was tried), `in`, `out`, and `cacheRead` and `cacheWrite` where there were any, in tokens, and `cost` in dollars where it has a [`price`](05-ai.md#models-and-providers) |
  | `tool` | its name, or `null` for one the model made up | `changes`: whether it can change something |
  | `db` | `select`, `insert`, `update`, `delete`, or `transaction` | `table`, one or several with commas between, and `rows`, given or changed |
  | `http` | the method | `host`, `status` once there is one, and `to`, the host it was sent on to, where there was a redirect |
  | `fs` | `read`, `list`, `info`, `write`, `append`, `folder` or `remove` | `folder`, as the grant writes it, and `bytes`, once some were read or written |

- **`ended` is `ok`,** or why not: an error's name (`TimedOut`, `Refused`), or `stopped` for one that was cut off, or whose end nobody can know. A model's is `answer` or `tools`; a tool's `failed` when it gave an `Err`, or `unknown`, `unfit` or `not allowed` when it never ran; a transaction's `undone` when nothing of it was saved. What was done in that transaction still says `ok`: follow its `by`.
- **What was asked, answered or saved is in no line,** and neither is the path of a file or an address, a query, a header or the words of an error. `host` is the one name in a line that the project may not have written: a program can be handed an address by a page or a model.
- **`cost` is `null` when it can't be known:** a kind of token that was used has no price, a try failed in a way that may have been charged for, or was cut off, or the provider didn't say what it used. The last line's `costUnknown` counts those, and those with no price at all, and its `cost` is the rest.
- **The first line of a run** says which program and when. **The last** says how many calls, how long, the tokens and the cost, and the exit code. A run that was killed has no last line. A file that is a trace already is added to, and any other file is refused. It is for one run at a time.
- **The program can't read its trace, change it or remove it.** A run whose trace would be in a folder it was granted is refused, unless its name, or a folder's on the way to it, starts with a dot: no program reaches those.
- **A host is handed the same lines:** `instantiate({ trace: (line) => ... })`, for every request and instance of a server. What it does with one changes nothing for the program.
- A program's own JavaScript isn't in it, and nor are the recorded answers of `cairn test`. The fields may change in a `0.2.x`.

## Cryptography

Encryption, hashing and signing are done by the host's Web Cryptography API, which each host in the table offers (not yet confirmed for every algorithm on every one), and reached through `Std.Crypto` ([decision 0036](../docs/decisions/0036-cryptography-from-the-platform.md)). No keyed cryptography is written in Cairn or compiled into a program (the hash of a map's keys, above, protects a table's speed and no secret): WebAssembly can't promise that code takes the same time whatever the key; the platform's native code is written to, and keeps the key behind a handle the program can't read.

- A key is an opaque value (`HmacKey`, `AeadKey`, `SigningKey`), made from a `Secret<string>`: it has no bytes to read, and prints as `AeadKey(***)`.
- **The host says what a key it holds is for** ([decision 0150](../docs/decisions/0150-keys-the-program-cannot-read.md)): `crypto:hmac`, `crypto:seal` or `crypto:sign`, in place of a host or beside one. A secret that is only named with where it may go is no key: `Import` answers `Refused`. Otherwise a program could have a password's tag made, and anybody could try passwords against that.

  ```toml
  [run.secrets]
  WEBHOOK_KEY = "crypto:hmac"
  NOTES_KEY = "crypto:seal"
  ```

- `key.Seal(data, context)` draws its own nonce, from the host's generator and never the seeded one, and returns one `Bytes`; `key.Open(sealed, context)` returns a `Result`, and never part of the plaintext. `context` says what the value is and whose; `Open` has to be given the same.
- A tag is checked with `key.Verify(message, tag)`, in a time that says nothing about where a wrong one differs.

  ```cairn
  using Std.Crypto;
  using Std.Encoding;

  // Whether a request's body was signed with the key its sender and this program share.
  async bool Signed(HmacKey key, Bytes body, string header) {
      let Some(tag) = Hex.Decode(header) else { return false; };
      return await key.Verify(body, tag);
  }
  ```

- What draws randomness declares `uses Random`. Hashing and verifying are host calls with no capability.
- **A signature is checked by the algorithm of the key's type**, never by a field in the message: `Ed25519PublicKey` is Ed25519, `P256PublicKey` is ECDSA on P-256, the one passkeys and digital credentials use ([decision 0075](../docs/decisions/0075-crash-trails-receipts-and-checked-proofs.md)).
- **A proof is checked, never made.** A verifier of any proof takes the statement with the proof, has its key pinned when compiling, names its system as a type, answers with a `Result`, and states its security level. Nothing in Cairn's toolchain proves, compiles circuits or runs a trusted setup.

Built: hashes, `Crypto.Equal`, Ed25519 and P-256 signatures checked (decision 0085), and the three keys (decision 0150); a host without an algorithm panics, naming it, rather than answer `false`. Making a key in the program, HKDF, sealing to a public key and hashing passwords aren't built.

## Feature detection

The loader checks once at start-up:

| Feature | Used for | Without it |
|---|---|---|
| JS String Builtins | Zero-copy strings | The same operations through the loader's own functions; only speed differs |
| JSPI | `await` ([chapter 4](04-async.md#how-it-runs)) | A program that waits is refused at start. One that doesn't is unaffected |

There is no second way of compiling `await` ([decision 0047](../docs/decisions/0047-async.md)).

- **What a program declares it uses is read from its `cairn.uses` section, beside `cairn.needs`, and held to what the host grants**, `instantiate({ grant: ["Net"] })`, before any of it runs ([decision 0063](../docs/decisions/0063-what-a-run-is-granted.md)). With no `grant` the host grants nothing. A program that declares more is refused with a `CairnHostError` whose `missing` lists the capabilities, and `run()` prints it with the flag that would grant them and gives exit code 2; `run()` reads its grants from the command line (`node app.mjs --grant Net,Db`). The loader exports `declares(module)`, what a compiled module declares, and `ungranted(module, grant)`, what a grant leaves out.
- **`instantiate` takes the settings and secrets too** ([decision 0100](../docs/decisions/0100-a-key-is-used-not-read.md)): `secrets: { STRIPE_KEY: "api.stripe.com" }`, or `{ to: ["api.stripe.com"], header: "x-api-key", value }`, and `env`, an object to read both from in place of the process's environment, as a worker is handed one.
- **An option that `instantiate` doesn't know is refused** with a `CairnHostError` that names it, and so is one inside `serve`, `database`, `files`, a model of `llm` or a secret, and a size or a time of `serve`'s that isn't a whole number from 1: `{ step: 5 }` was a run with no limit ([decision 0141](../docs/decisions/0141-what-0-2-breaks.md)). One that this program has no use for is passed over, since a host says the same of every program it runs.
- **Where a connection's address is checked:** on Node through the agent `fetch` connects with, and on Deno and Bun by making the request with `node:http`. On an edge worker and in a page the loader checks the address in the URL, and what a name leads to is the platform's to refuse; `workerd` refuses a private one by itself. A host that sets a proxy for `fetch`, or connects in another way of its own, has its names resolved there; an agent with only certificates or limits of its own keeps them, and its names are checked.
- What a program needs is read from its `cairn.needs` section before any of it runs ([decision 0046](../docs/decisions/0046-hosts.md)). The loader's `instantiate()` throws a `CairnHostError` that names what is missing, and `run()` prints it and gives exit code 2. A need the loader doesn't know of is refused the same way: the module was built by a newer compiler than the loader beside it.
- **A program is entered through the loader's `call`**, which `instantiate()` returns beside the exports: `await call("main")`. For a program that waits it runs the export on a stack that can pause and resolves when it has finished; for one that doesn't, it is the plain call. Calling an export of a program that waits directly fails at its first pause.
- The loader exports `canWait`, whether this host can pause WebAssembly for a promise, and `needs(module)`, what a compiled module asks for.

## JavaScript interop

Built in milestone 6 ([decision 0048](../docs/decisions/0048-uses-checked-and-the-first-bindings.md)).

- **Typed bindings** ship with the standard library, each declaring its capability:

  | Namespace | What | Capability |
  |---|---|---|
  | `Std.Http` | Requests over the host's `fetch`; a body as text, a typed value, `Bytes` or a `Stream<Bytes>`; cancelling a task aborts its request | `Net` |
  | `Std.Http` | `Http.Serve` | `Serve` |
  | `Std.Env` | Settings, and secrets the program sends without reading ([Settings and secrets](#settings-and-secrets)) | `Env` |
  | `Std.Time` | The time now, a clock that never goes backwards, `Sleep`, `WithTimeout` (built); a stream of ticks, with `Std.Dom` | `Clock` |
  | `Std.Random` | Numbers and bytes from the host's cryptographic generator; there is no weaker one (built) | `Random` |
  | `Std.Dom` | A page kit, in a browser (the canvas later). Events arrive as streams (`await foreach (click in button.Clicks())`), so the standard library hands the host no function to keep; what must be settled while the browser delivers the event is said when subscribing (`form.Submits()` keeps the form on the page; `field.Keys(["Enter"], preventDefault: true)` keeps those keys from the browser) | `Dom` |
  | `Std.Crypto` | Hashing, verifying a signature, and keys that sign and seal ([Cryptography](#cryptography)) | none; `Random` to seal |
  | `Std.Tools` | What the files `cairn tools` generates are written over: a tool's arguments as JSON, its answer read as its type ([chapter 5](05-ai.md#code-mode)); each tool's binding declares its own capability | none |

  | `Std.Fs` | Files in the folders a grant names ([Files](#files)) | `Fs`, or one of its two |
- **A namespace is Cairn code over a few of the host's own functions** ([decision 0077](../docs/decisions/0077-time-and-randomness.md)): `Std.Time` and `Std.Random` are files of Cairn carried in the compiler, joined to a program that opens them with `using`. Only their own code reaches the host, through calls no program can write. A file that doesn't open a namespace doesn't see its types (C0202 says which `using` to add), and a program that declares a type of one of its names has its own. In `cairn test` the clock is virtual, starting at 2026-01-01T00:00:00Z and moving only when every task waits, and the generator is seeded, so a test of time or chance gives one answer, at once.

  ```cairn
  using Std.Time;

  async string Summary(string text) uses Clock {
      await Time.Sleep(Duration.Milliseconds(250L));
      return text;
  }

  async string Quick(string text) uses Clock {
      let r = await Summary(text).WithTimeout(Duration.Seconds(30L));
      return if (r is Ok(s)) s else "too slow";
  }
  ```
- **`extern` declarations** bind other JS functions with a Cairn signature and a `uses` clause:

  ```cairn
  [Js("confetti", module: "canvas-confetti")]
  extern void Confetti(ConfettiOptions options) uses Dom;
  ```

- **`[Js(...)]` says what an `extern` binds** ([decision 0069](../docs/decisions/0069-bindings-checked.md)): the JavaScript name, which is the Cairn name when left out and may have dots for a global (`"Math.hypot"`); `module:`, the module it is exported from; and `true` for `signal:`, or, on a member of an `extern class` only, for `get:`, `set:` or `new:`, or `method:`, which a member is without any (decision 0085). Without one, an `extern` is C0270; one written wrong is C0271. `module` is a reserved word, and a label may be one, since a label declares nothing.
- **An `extern` always has a `uses` clause** (C0272): code the compiler can't see can't claim to be pure. Only the standard library binds a function with no capability, where its arguments fix what it does.
- **Outside the standard library, an `extern` names a module, or declares `Ffi`** (C0273). A name with no module is a global of the host, which can be anything, so only `Ffi` reaches one.
- **What can't cross is refused when the program is checked** (C0274): a `Task`, or a `Stream` anywhere but as an `async extern`'s own result, whose items then cross one at a time (an `async extern` gives what its promise settles to, or what its async iterable yields), a function that never returns, and a field named `__proto__`, or `kind` on an enum case, which JavaScript would read as something else (decision 0068).
- **A program reaches only the modules it is handed.** In a project, an `extern` names only a module `cairn.toml` lists (C0276). Each module is an import namespace of its own (`js:shapes`), filled only when the host hands that module over, and `cairn run` hands over what the manifest lists, or `--module name=./file.mjs` for a file on its own ([decision 0069](../docs/decisions/0069-bindings-checked.md)). An npm package is pinned there and held to what npm installed ([chapter 6](06-modules-and-packages.md#a-package)). A package's `extern` names one that its own `cairn.toml` lists and the program's line for the package allows (C0329); a file of its folder is `package:charts/shapes` to whoever hands the modules over, so that two packages can each have a `shapes` ([decision 0146](../docs/decisions/0146-what-a-package-may-do.md)).
- **Milestone 6 builds this in cuts.** The first (decision 0069) crosses numbers, `bool`, `string` and `void`, checked and never converted, and stops the program, naming the binding, on a wrong value or a JavaScript exception. The second ([decision 0070](../docs/decisions/0070-extern-compound-values.md)) crosses records, lists, tuples, options, enums with no data and `Result`s, as the table under [From TypeScript](#from-typescript) says: each value read once, from an object's own properties only, to a depth of 64 and a million items in a list, and copied fresh going out. A binding whose result is `Result<T, JsError>` gets an exception as `Err(JsError(name, message))` and a value that doesn't fit as `Err(JsError("TypeError", ...))` saying where; `JsError(string Name, string Message)` is a record the language declares. The third ([decision 0071](../docs/decisions/0071-extern-collections-and-bytes.md)) crosses maps, sets, enums with data, generic records and `Bytes`, as the table says: a key given twice coming in is refused, `Bytes` is copied each way and may be 256 MB, and a `Map`, a `Set` or a `Uint8Array` is known by asking the engine and read with the built-ins the loader took when it started, so neither a subclass nor a replaced prototype method changes what Cairn gets. Functions, `async extern`, `extern class` and `JsValue` follow.
- **The modules the host hands over:** A module an `extern` names is an import the host fills in, `instantiate({ modules: { "canvas-confetti": confetti } })`. The module lists them, with what the bindings to each claim to use, and one the host doesn't supply is refused when the program loads. A host that hands a module over vouches for what its bindings claim.
- **`async extern`** binds a function that returns a promise (built: [decision 0078](../docs/decisions/0078-http-requests-and-serving.md)). The task that calls it waits, and what the promise settles to is checked as any binding's result is; a value that isn't a promise is taken as it is. A promise that is rejected is the `Err` of a `Result<T, JsError>`, and a panic where the binding has no `Result` to hold it. **An `extern` that isn't `async` is given no promise** ([decision 0141](../docs/decisions/0141-what-0-2-breaks.md)): one is a value of the wrong shape, whatever the result's type, `void` and `JsValue` included, and the message says to write `async extern`. Nor does a promise stand for a record inside a list, a stream or an argument from JavaScript, where a record that may do without its fields took one. A program that wants the promise itself, to hand it on, names its class: `[Js("Promise")] extern class Pending { }`. A cancelled task stops waiting at once, whatever JavaScript goes on to do; with `signal: true` in its attribute the function is handed, as its last argument, the host's signal that the task was cancelled (an `AbortSignal`), so its work can stop too. A program with an `async extern` needs a host that can wait (chapter 4).
- **What crosses is checked where it lands**: a value from JavaScript is copied into the Cairn type the binding declares (the table under [From TypeScript](#from-typescript)), and a value of the wrong shape never reaches Cairn code. If the binding's result is a `Result` whose error can be made from a `JsError`, an exception or a wrong shape is its `Err`; if not, either is a panic.
- **A function handed to JavaScript is borrowed** (chapter 3), and the loader holds JavaScript to it: called after the binding's call has finished, or after an `async extern`'s promise has settled or its task was cancelled, it throws. What JavaScript passes it is checked as any value coming in, and one handed to an `extern` that isn't `async` can't wait. While it runs it is the one way into the program the loader offers: its `call` refuses every other entry during a binding's call. The module's own exports are the host's, and a host that calls one directly while a binding runs answers for it. A program that has panicked takes no call, a lent function's included. A binding whose JavaScript keeps a function writes `uses` on the parameter's type, and handing one over then needs those capabilities of the caller; that, a function inside a record or a list, and a function that comes from JavaScript, are left out of the fourth cut ([decision 0085](../docs/decisions/0085-bindings-fourth-cut.md)).
- **A function that comes from JavaScript has a `uses` clause on its type** that covers at least the binding's own. One with none, in what an `extern` returns or passes to a callback, is an error (C0275).
- **A host object is an `extern class`**, with no fields: a handle Cairn code can hold, pass, keep in a record or a list, and compare (`==` says whether two are the same object). It is no key of a map, no JSON, and has no text but its type's name. Its members are `extern` methods written in its body and called as methods, `picture.Rotate(90.0)` (decision 0085): a member binds the JavaScript method of its own name in camelCase unless `[Js("name")]` says another, `get: true` or `set: true` binds a property, and `new: true` on a `static` member constructs one. A value coming in is an object, never `null` or `undefined`, and an instance of the constructor the class's own `[Js(...)]` names, where it names one. Outside the standard library a member declares `Ffi`: from one JavaScript object every other can be reached, so nothing narrower can be believed of it.
- **`JsValue`** is the untyped escape hatch, and a narrow one (decision 0085): Cairn code holds one, hands it back through a binding, and turns it into a Cairn type with `value.As<T>()`, which checks it as a binding's result is checked and gives a `Result<T, JsError>`. Holding one needs nothing; `As<T>()` needs `Ffi`. It isn't read by property, called, compared or printed: a property or a method is reached through a typed `extern`.
- **A stream from the host is an `async extern` that gives a `Stream<T>`** (decision 0085): the JavaScript gives an async iterable, asked for its next item when the loop asks and told it is done when the loop is left. With `Stream<Result<T, JsError>>` a wrong item or an exception is the stream's last item; with a plain `Stream<T>` either is a panic.
- **The fourth cut is built** (decision 0085): `extern class` and its members, a function handed over as an `extern`'s parameter, lent for the call, `JsValue`, a stream from the host (`async extern Stream<T>`), the keyless part of `Std.Crypto`, and `Std.Dom`, refused anywhere but a browser page. Refused by name (C0301), and planned for after v0.1 ([decision 0104](../docs/decisions/0104-what-v0-1-promises.md)): a function that waits, lent to an `async extern`; one lent to a stream from the host; one JavaScript keeps; one inside another type, or that comes from JavaScript; and a `Buffer` of anything but bytes. An `extern class` that holds anything but `extern` members, or a member whose kind doesn't fit, is C0277; a function that waits, lent to a plain `extern`, is C0274; a `JsValue` used as anything but a value held, passed back or converted is C0278.
- A `.d.ts` importer that generates `extern` declarations for a subset of TypeScript comes after v0.1 (decision 0033). Until then `extern` declarations are written by hand, and a tool checks them against the `.d.ts`.

## From TypeScript

Being built in milestone 7 ([decision 0049](../docs/decisions/0049-npm-and-typescript.md), in [decision 0086](../docs/decisions/0086-milestone-7-scope-and-order.md)'s order). Built: the checked functions, `instantiate().functions`, each value going out copied by the table below and each coming in checked as it is copied; handles; and the types, `name.d.mts` beside the loader from `cairn build` and `name.crn.d.ts` beside the source from `cairn types` (`--check` for CI), read from what the loader checks. And `cairn-lang`, the package: the compiler as WebAssembly with `check`, `build`, `run`, `fmt`, `types` and `test`, which say and build what the native command does (`scripts/test-npm.mjs`); `lsp`, `mcp` and `--release` are the native command's for now. And the plugin, `cairn-lang/vite`, for Vite and Rollup: `import { Price } from "./pricing.crn"` builds the file's program with the package's compiler and gives its `public` functions, ready when the import finishes; the configuration's `grant` and `modules` are the only ones counted (a project's `[run]` table is for `cairn run`), and a program that needs more fails the build naming every chain of calls behind it, as `cairn why` prints them; a project's module is imported from where `cairn.toml` says it is (`scripts/test-plugin.mjs` runs it in Rollup, Vite, Vite's dev server and Chromium). And the starter, `cairn new edge my-worker` (native or from npm, the same files: a handler given to `Http.Serve`, its test, `worker.mjs` and `wrangler.toml`), and `examples/15-shared-rules/`, an order's rules asked by a form through the plugin and again by a server through the built module. And the measurements, on the benchmarks page and run by every build of the site (`scripts/bench-crossing.mjs`): the compiler from npm beside the native one, and what a call costs when its values cross either way.

```ts
import { Price, type Order } from "./pricing.crn";

const total = Price({ Items: items, Coupon: undefined });
```

- **`cairn-lang`, for npm,** carries the compiler as WebAssembly: no dependencies, no install script, and no file access of the compiler's own (the small JavaScript wrapper reads the project's folder and hands it text). It is on npm, each version approved by a person, and is the same file as `cairn-lang-<version>.tgz` in that number's GitHub release and its checksums (decision 0096). Installed, `npx --no-install cairn check`.
- **`cairn build` writes a `.d.ts`** beside the module and the loader, for the `public` functions the host sees (chapter 6) and the types they mention. `cairn types` writes one beside a source file, and `cairn types --check` fails when it is out of date. A plugin for Vite and Rollup (`cairn-lang/vite`) builds a `.crn` file's project when it is imported, and refuses an option it doesn't know.
- **Capabilities and modules are granted in the build's configuration**, `cairn({ grant: ["Net"], modules: ["canvas-confetti"] })`. A file that uses a capability that isn't granted, or an `extern` that names a module that isn't listed, fails the build.
- The module is ready when the import finishes, which rests on `await` at the top of an ES module; a project that can't use that calls the loader's `instantiate()` itself. The program's own statements have run by then, so its functions read the top-level values they set; what they print goes to the console, and a panic in them fails the import. A program that serves is started, not imported: its statements don't run ([decision 0119](../docs/decisions/0119-a-value-is-never-read-before-it-is-set.md)).
- **A function is never answered from a value that isn't set.** `instantiate()` gives the functions before the program's statements have run, and one that reads a top-level value, itself or through anything it calls, refuses with a `CairnHostError` naming both until they have: `await call("main")`, once. A function that needs no such value can be called at once.
- Names are as written in Cairn. A function or a type below the root namespace is under its namespace's name, `Orders.Find`, `Orders.Order`.

| Cairn | TypeScript |
|---|---|
| `int`, `byte`, `float`, `double` | `number` |
| `long` | `bigint` |
| `bool`, `string` | `boolean`, `string` |
| `T?` | Going out, `T \| undefined`; on a record, a property that may be left out. Coming in, `undefined`, `null` and a missing property are all `None` |
| `List<T>`, a tuple | `T[]`, `[A, B]` |
| `Map<K, V>`, `Set<T>`, where the key is a string, a whole number, a bool or an enum with no data | `Map<K, V>`, `Set<T>`, in the order of the Cairn value |
| `Map<K, V>`, `Set<T>` with any other key | `[K, V][]`, `T[]`. Coming in, a key given twice is refused |
| `record` | An object with the record's fields |
| `enum`, none of whose cases has data | A union of its cases' names as strings |
| `enum`, any of whose cases has data | A union of objects, each with `kind: "Case"` and the case's fields; a case with no data is `{ kind: "Case" }` |
| `Result<T, E>` | `{ ok: true, value: T } \| { ok: false, error: E }` |
| `Patch<T>` | Going out, `Keep` is a property left out, `Clear` is `null` and `Set(x)` is `x`; coming in, the same: a missing property is `Keep` and `null` is `Clear` ([decision 0072](../docs/decisions/0072-serving-state-and-caches.md)). A `Patch` of an option can't cross (C0274) |
| `Bytes`, `Buffer<T>` | Copied each way, as for a binding (decision 0068; chosen again for TypeScript by the maintainer, decision 0086, where 0049 had them shared). A program that wants them shared calls its raw exports, with `view` and `live` |
| An `opaque` type, a `class`, a value of an interface's type | A handle: TypeScript can hold it and hand it back, and can't read or make one |
| `Task<T>`, `Stream<T>` | `Promise<T>`, `AsyncIterable<T>`, in a result only |
| `Deque<T>` | Doesn't cross: a binding with one is refused (C0274, [decision 0104](../docs/decisions/0104-what-v0-1-promises.md)), and a `public` function with one isn't given to JavaScript. Hand over a `List` |
| `void` | `void` |
| `JsValue`, an `extern class` | The JavaScript value itself, typed `unknown` |
| A function type | Not in an exported signature (below). In an `extern`, a JavaScript function, under the rules above |

- **Going out, a value is copied** into plain objects. **Coming in, it is checked against its type as it is copied**, before any Cairn code runs; a wrong value throws a `TypeError` naming the path.
- A `public` function whose types can't cross (a function type anywhere in them, a `Task` or a `Stream` in a parameter, a stream as its result for now) isn't offered among the checked functions, nor is a generic one; Cairn code still calls it, and the module's raw exports still have one that isn't generic. For a program with nothing to run, which is made to be imported, `cairn build` and the type file name each one left out, with why. A case's field named `kind` on an enum that crosses is an error (C0274). A `public` function that takes a host object is offered checked and isn't a raw export, which nothing checks.
- A `None` going out is a property left out, not one set to `undefined`.
- A panic in an exported function is thrown as an `Error` with the Cairn stack. The instance is then finished, whether the program waits or not: a later call into it throws. An ES import can't be loaded twice, so code that has to outlive a panic calls the loader's `instantiate()` and makes a new instance.

## Size

The size budget in [decision 0007](../docs/decisions/0007-size-budget.md) applies to every build: 20 KB compressed for hello world.
