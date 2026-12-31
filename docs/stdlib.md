# The built-in types, member by member

`string`, `List`, `Map`, `Option`, `Result` and the rest of what every program has without a `using`, each member with its signature, and then what each namespace of the standard library is for. For the namespaces' own members, written out from their source, see [the standard library](standard-library.md); to see these at work, [the language in one page](language.md).

This page is also the list that decides what the library has. The v0.1 standard library's list ([decision 0041](decisions/0041-questions-and-promises.md)), set by what the [film recommender](https://github.com/sanjay-bhat/film_recommendation_engine_cairn) reaches for, by what the model benchmark's failed answers reached for, and by the members accepted onto the roadmap. A member that isn't here isn't added in passing: the list changes by changing this page, in a decision record.

## The rule

A **question** returns an `Option` or a `Result` and never panics. A **promise** panics when it is broken, and is one of four kinds a programmer writes, each visible where it is written:

| Kind | Written as |
|---|---|
| position | `x[i]`, `x[a..b]`, a name ending in `At`, `Slice` |
| arithmetic | `+` `-` `*` `/` `%` on whole numbers, a conversion such as `int(x)`, `Sum`, `Math.Abs`, and `Json.Write` of a `double` that came to `NaN` or an infinity |
| Unwrap | `Unwrap()` |
| saying so | `Assert`, `panic`, `todo` |

A fifth belongs to no line: **running out** of stack or memory, or a string or buffer too large to make. A top-level name read by a function that was called before its `let` ran panics too, and says which ([decision 0141](decisions/0141-what-0-2-breaks.md)). Nothing else panics. A bad argument with a harmless answer gets it (`"ab".Repeat(-1)` is `""`); one with none makes the member a question.

Three tests hold the compiler to this page (`crates/cairn-compiler/tests/stdlib.rs`): every panic the generated code and the loader can raise is in the compiler's table of panics (`check/stdlib.rs`, `PANICS`); every member is called at its edges and panics only as that table allows; and the tables below name exactly the members the checker knows, each with the kind the table of panics gives it.

In the tables, **Kind** is `question`, a kind of promise, or `—` for a member with nothing to fail; **Status** is `built`, the phase that brings it, or `after v0.1`: v0.1 ships what is built, not all of this list ([decision 0096](decisions/0096-v0-1-ends-at-phase-5.md)).

## List<T>

| Member | Signature | Kind | Status |
|---|---|---|---|
| `Count` | `int` | — | built |
| `IsEmpty` | `bool` | — | built |
| `Add` | `void Add(T item)` | — | built |
| `InsertAt` | `void InsertAt(int index, T item)` | position | built |
| `Get` | `T? Get(int index)` | question | built |
| `RemoveAt` | `T RemoveAt(int index)` | position | built |
| `RemoveLast` | `T? RemoveLast()` | question | built |
| `Clear` | `void Clear()` | — | built |
| `First` | `T? First()` | question | built |
| `Last` | `T? Last()` | question | built |
| `Contains` | `bool Contains(T item)` | — | built |
| `IndexOf` | `int? IndexOf(T item)` | question | built |
| `Slice` | `List<T> Slice(Range range)` | position | built |
| `Reverse` | `void Reverse()` | — | built |
| `Indexed` | `List<(int, T)> Indexed()` | — | built |
| `ToSet` | `Set<T> ToSet()` | — | built |
| `Where` | `List<T> Where(Func<T, bool> test)` | — | built |
| `Select` | `List<U> Select<U>(Func<T, U> f)` | — | built |
| `SelectMany` | `List<U> SelectMany<U>(Func<T, List<U>> f)` | — | built |
| `Any` | `bool Any(Func<T, bool> test)` | — | built |
| `All` | `bool All(Func<T, bool> test)` | — | built |
| `Find` | `T? Find(Func<T, bool> test)` | question | built |
| `FindIndex` | `int? FindIndex(Func<T, bool> test)` | question | built |
| `CountWhere` | `int CountWhere(Func<T, bool> test)` | — | built |
| `ForEach` | `void ForEach(Func<T, void> f)` | — | built |
| `Fold` | `U Fold<U>(U start, Func<U, T, U> f)` | — | built |
| `GroupBy` | `Map<K, List<T>> GroupBy<K>(Func<T, K> key)` | — | built |
| `CountBy` | `Map<K, int> CountBy<K>(Func<T, K> key)` | — | built |
| `Zip` | `List<(T, U)> Zip<U>(List<U> other)`: as many pairs as the shorter has | — | built |
| `Distinct` | `List<T> Distinct()`: the first of each, in order | — | built |
| `Chunk` | `List<List<T>> Chunk(int size)`: a size below 1 counts as 1 | — | built |
| `Partition` | `(List<T>, List<T>) Partition(Func<T, bool> test)` | — | built |
| `MinBy` | `T? MinBy<K>(Func<T, K> key)` | question | built |
| `MaxBy` | `T? MaxBy<K>(Func<T, K> key)` | question | built |
| `SortBy` | `void SortBy<K>(Func<T, K> key)`: stable, and sorts what the list held when it began | — | built |
| `Min` | `T? Min()` | question | built |
| `Max` | `T? Max()` | question | built |
| `Sort` | `void Sort()`: stable ([decision 0050](decisions/0050-values-that-sort.md) says what sorts) | — | built |
| `Sum` | `T Sum()`, on numbers | arithmetic | built |
| `Join` | `string Join(string separator)`, on strings | — | built |
| `ToBuffer` | `Buffer<T> ToBuffer()`, on numbers | — | built |
| `[i]`, `[a..b]` | the element, a copy of a range | position | built |

## string

| Member | Signature | Kind | Status |
|---|---|---|---|
| `Length` | `int`, in UTF-16 units ([decision 0042](decisions/0042-a-character-is-a-string.md)) | — | built |
| `IsEmpty` | `bool` | — | built |
| `Contains` | `bool Contains(string part)` | — | built |
| `StartsWith` | `bool StartsWith(string part)` | — | built |
| `EndsWith` | `bool EndsWith(string part)` | — | built |
| `IndexOf` | `int? IndexOf(string part)` | question | built |
| `Slice` | `string Slice(Range range)` | position | built |
| `ToUpper` | `string ToUpper()` | — | built |
| `ToLower` | `string ToLower()` | — | built |
| `Trim` | `string Trim()` | — | built |
| `TrimStart` | `string TrimStart()` | — | built |
| `TrimEnd` | `string TrimEnd()` | — | built |
| `Replace` | `string Replace(string from, string to)` | — | built |
| `Repeat` | `string Repeat(int count)`: a negative count is none | — | built |
| `PadLeft` | `string PadLeft(int width)` | — | built |
| `PadRight` | `string PadRight(int width)` | — | built |
| `Split` | `List<string> Split(string separator)`; `""` splits between units, and `"".Split("")` is `[]` | — | built |
| `Get` | `string? Get(int index)` | question | built |
| `CodeAt` | `int CodeAt(int index)`: the unit, 0 to 65,535 | position | built |
| `Runes` | `List<string> Runes()`: whole characters, each one or two units | — | built |
| `ToBytes` | `Bytes ToBytes()`: UTF-8 | — | built |
| `string.FromCode` | `string? FromCode(int code)` | question | built |
| `[i]`, `[a..b]` | one unit, as a string; a slice | position | built |

## Map<K, V>

| Member | Signature | Kind | Status |
|---|---|---|---|
| `Count` | `int` | — | built |
| `IsEmpty` | `bool` | — | built |
| `Keys` | `List<K>`, in the order they were added | — | built |
| `Values` | `List<V>` | — | built |
| `Get` | `V? Get(K key)` | question | built |
| `ContainsKey` | `bool ContainsKey(K key)` | — | built |
| `Remove` | `bool Remove(K key)`: whether it was there | — | built |
| `Clear` | `void Clear()` | — | built |
| `[k]` | the value; `map[k] = v` adds or replaces | position | built |

## Set<T>

| Member | Signature | Kind | Status |
|---|---|---|---|
| `Count` | `int` | — | built |
| `IsEmpty` | `bool` | — | built |
| `Add` | `bool Add(T item)`: whether it was new | — | built |
| `Remove` | `bool Remove(T item)` | — | built |
| `Contains` | `bool Contains(T item)` | — | built |
| `Clear` | `void Clear()` | — | built |
| `ToList` | `List<T> ToList()` | — | built |

## Deque<T>

| Member | Signature | Kind | Status |
|---|---|---|---|
| `Count` | `int` | — | built |
| `IsEmpty` | `bool` | — | built |
| `PushBack` | `void PushBack(T item)` | — | built |
| `PushFront` | `void PushFront(T item)` | — | built |
| `PopFront` | `T? PopFront()` | question | built |
| `PopBack` | `T? PopBack()` | question | built |
| `PeekFront` | `T? PeekFront()` | question | built |
| `PeekBack` | `T? PeekBack()` | question | built |
| `Clear` | `void Clear()` | — | built |
| `ToList` | `List<T> ToList()` | — | built |

## Buffer<T> and Bytes

`Bytes` is `Buffer<byte>` ([decision 0022](decisions/0022-buffers.md)).

| Member | Signature | Kind | Status |
|---|---|---|---|
| `Bytes(n)`, `Buffer<T>(n)` | `n` zeros; a negative `n` is none; past 4 GB it runs out | — | built |
| `Count` | `int` | — | built |
| `IsEmpty` | `bool` | — | built |
| `Fill` | `void Fill(T value)` | — | built |
| `Slice` | `Buffer<T> Slice(Range range)`: a copy | position | built |
| `CopyFrom` | `int CopyFrom(Buffer<T> other)`: copies what fits, and says how many | — | built |
| `ToList` | `List<T> ToList()` | — | built |
| `Free` | `void Free()`: released now; a freed buffer is empty | — | built |
| `Get` | `T? Get(int index)` | question | built |
| `ToText` | `string? ToText()`, on `Bytes`: `None` if it isn't UTF-8 | question | built |
| `[i]`, `[a..b]` | the element; a copy of a range | position | built |

## Option<T> and Result<T, E>

| Member | Signature | Kind | Status |
|---|---|---|---|
| `Unwrap` | `T Unwrap()` | Unwrap | built |
| `Map` | `U? Map<U>(Func<T, U> f)`; on a `Result`, `Result<U, E>` | — | built |
| `AndThen` | `U? AndThen<U>(Func<T, U?> f)`; on a `Result`, `Result<U, E> AndThen<U>(Func<T, Result<U, E>> f)` | — | built |
| `OrElse` | `T? OrElse(Func<T?> f)`; on a `Result`, `Result<T, F> OrElse<F>(Func<E, Result<T, F>> f)` | — | built |
| `MapErr` | On a `Result` only: `Result<T, F> MapErr<F>(Func<E, F> f)`, the error changed and a value left as it is (decision 0066) | — | built |
| `Patch<T>` | `Keep`, `Clear` or `Set(T Value)`: a missing property, `null` or a value where values cross ([decision 0072](decisions/0072-serving-state-and-caches.md)) | — | built: crosses to JavaScript; `Http`'s request bodies in milestone 6 |
| `Page<T>`, `Cursor` | a page of results, and a cursor the host seals ([decision 0072](decisions/0072-serving-state-and-caches.md)) | — | Phase 6 or the framework |

The language's own questions on them are `??`, `?`, `?.`, `match` and `is`.

## Numbers

| Member | Signature | Kind | Status |
|---|---|---|---|
| `int.Parse`, `long.Parse`, `double.Parse` | `int? Parse(string text)` | question | built |
| `int(x)`, `long(x)`, `byte(x)`, `float(x)`, `double(x)` | a conversion | arithmetic | built |
| `CompareTo` | `int CompareTo(T other)`, on any type that sorts | — | built |
| `Math.PI`, `Math.E` | `double` | — | built |
| `Math.Sqrt`, `Math.Floor`, `Math.Ceil`, `Math.Round` | `double F(double x)`; `Round` takes a half to the even one | — | built |
| `Math.Pow` | `double Pow(double x, double y)` | — | built |
| `Math.Log`, `Math.Exp` | `double F(double x)`: the natural logarithm and its inverse | — | built |
| `Math.Abs` | `T Abs(T x)`, on any number | arithmetic | built |
| `Math.Min`, `Math.Max` | `T F(T a, T b)`, on any number | — | built |

## Console and Assert

| Member | Signature | Kind | Status |
|---|---|---|---|
| `Console.Print` | `void Print(T value)`: its text and a line break | — | built |
| `Console.Write` | `void Write(T value)`: its text alone | — | built |
| `Console.ReadLine` | `async string? ReadLine()`: the next line of what is typed or piped in, without its line break, or `None` once there is no more ([chapter 7](../spec/07-runtime.md#what-a-program-is-handed)) | `Stdin` | built |
| `Console.ReadAll` | `async string ReadAll()`: all that is left of it | `Stdin` | built |
| `Log.Debug`, `Info`, `Warn`, `Error` | `void Info(message, error:)`: a record whose message is a template written at the call ([decision 0073](decisions/0073-logging.md)) | — | built |
| `Log.With` | `void With(values)`: attributes on every record until the function returns | — | built |
| `Assert.Equal`, `Near` | `void Equal(T value, T expected)`, `void Near(double value, double expected, double tolerance)`: what the code gave comes first, and a failed test shows the two as `got` and `expected` ([decision 0024](decisions/0024-tests.md)) | saying so | built |
| `Assert.NotEqual`, `True`, `False`, `Fail` | `void NotEqual(T value, T other)`, `void True(bool condition)`, `void Fail(string message)` | saying so | built |
| `panic`, `todo` | | saying so | built |

## Task

| Member | Signature | Kind | Status |
|---|---|---|---|
| `Task.All` | `async List<T> All(List<Task<T>> tasks)`, in the list's order; over tasks of `Result<T, E>`, `Result<List<T>, E>`, the first `Err` cancelling the rest ([decision 0059](decisions/0059-task-all-race-and-cancelling.md)). In generic code, over tasks of a `T`, every one is run, whatever `T` is | — | built |
| `Task.All` | `async List<T> All(List<A> inputs, Func<A, Task<T>> f, int max:)`: at most `max` at a time (below 1 is 1), the same answer as above | — | built |
| `Task.Race` | `async T Race(List<Task<T>> tasks)`: the first to finish, `Ok` or `Err`; the others are cancelled | position (an empty list) | built |

Both wait for what they cancel to stop before they answer.

## Stream<T>

A stream is looped over with `await foreach` ([decision 0060](decisions/0060-streams.md)). Each member makes a new stream, run only when pulled, that pulls from this one.

| Member | Signature | Kind | Status |
|---|---|---|---|
| `Where` | `Stream<T> Where(Func<T, bool> f)` | — | built |
| `Select` | `Stream<U> Select<U>(Func<T, U> f)`; with an `f` that gives a `Task<U>`, each is awaited as its item is pulled | — | built |
| `Take` | `Stream<T> Take(int n)`: the first `n` (below 0 is 0), then it stops the stream it pulls from | — | built |

## Namespaces under Std

What is above needs no `using`. The rest of the standard library is in namespaces, each brought in by the phase named, and each one's capability in brackets:

| Namespace | What | Status |
|---|---|---|
| `Std.Http` | Requests over the host's `fetch` (`Net`); `Http.Serve` (`Serve`) ([decision 0048](decisions/0048-uses-checked-and-the-first-bindings.md)) | built ([below](#stdhttps-names)) |
| `Std.Time` | The time now, a clock that never goes backwards, `Sleep`, `WithTimeout` (`Clock`); ticks with `Std.Dom` | built ([below](#stdtimes-names)) |
| `Std.Random` | Numbers and bytes from the host's cryptographic generator (`Random`) | built ([below](#stdrandoms-names)) |
| `Std.Dom` | A page kit, in a browser (`Dom`): finding and making elements, text, values, attributes, classes, and events as streams; text and never markup ([decision 0085](decisions/0085-bindings-fourth-cut.md), [below](#stddoms-names)). The canvas later | built |
| `Std.Crypto` | Hashes, signatures checked, and keys that sign and seal ([below](#stdcryptos-names)) | built |
| `Std.Encoding` | `Hex` and `Base64`, both kinds: `Encode` and `Decode`, which answers `None` to anything not written as it would write it ([decision 0150](decisions/0150-keys-the-program-cannot-read.md), [its names](standard-library.md#stdencoding)) | built |
| `Std.Json` | Typed values to and from JSON text: `Json.Write(value)`, `Json.Read<T>(text, strict:)`, `JsonError(Path, Wanted, Found)` ([decision 0078](decisions/0078-http-requests-and-serving.md)) | built |
| `Std.Tools` | What the files `cairn tools` generates are written over: a tool's arguments written as one JSON object, and its answer read as the type it promised ([decision 0093](decisions/0093-code-modes-runner.md)). A program has no need to open it; `ToolError`, which it may name, needs no `using` | built |
| `Std.Ai` | A question to a language model, answered as text or as a type (`Llm`) ([decision 0114](decisions/0114-asking-a-model.md), [below](#stdais-names)). | built |
| `Std.Evals` | What an `eval` is written with: `Dataset` and `Score` ([decision 0134](decisions/0134-evals.md), [chapter 5](../spec/05-ai.md#evals), [its names](standard-library.md#stdevals)). A file with an `eval` opens it without a `using`, and no other can use it | built |
| `Std.Agents` | A model that calls your functions: `Agent.Run<T>` for one job, `Chat` for a conversation, `Tool` for what each may call (`Agent`) ([chapter 5](../spec/05-ai.md#tools), [its names](standard-library.md#stdagents)). `agent.Steps`, what a run did as names and numbers ([decision 0075](decisions/0075-crash-trails-receipts-and-checked-proofs.md)), later | built |
| `Std.Mcp` | The same tools offered to other people's agents: `Mcp.Answer` ([decision 0127](decisions/0127-a-programs-tools-for-other-agents.md), [its names](standard-library.md#stdmcp)) | built |
| `Std.Db` | The project's database: SQLite, with SQL checked when compiling (`Db`) ([decision 0113](decisions/0113-sqlite-first-and-smaller.md), [chapter 8](../spec/08-databases.md), [below](#stddbs-names)). Postgres later | built, on Node |
| `Std.Fs` | Files in the folders a grant names: reading them (`Fs.Read`) and changing them (`Fs.Write`) ([decision 0132](decisions/0132-files-arguments-and-input.md), [chapter 7](../spec/07-runtime.md#files), [its names](standard-library.md#stdfs)) | built, on Node, Deno and Bun |
| `Std.Kv` | A store the host holds, with typed keys, lifetimes and `GetOrAdd` ([decision 0072](decisions/0072-serving-state-and-caches.md)) (`Kv`) | after v0.1 |

There is no `Std.Collections`: lists, maps, sets and deques need no `using`. A `using` of a name under `Std` that isn't on this list is an error (C0240), and so is one of a namespace that is planned and not there yet, which says so (C0301).

`Std.Time`, `Std.Random`, `Std.Json`, `Std.Http`, `Std.Crypto`, `Std.Encoding`, `Std.Dom`, `Std.Ai`, `Std.Agents`, `Std.Mcp`, `Std.Db`, `Std.Fs` and `Std.Evals` are written in Cairn and carried in the compiler ([decision 0077](decisions/0077-time-and-randomness.md)): a file that opens one sees its types, and one that doesn't is told which `using` to add (C0202). In `cairn test` the clock is virtual (it starts at 2026-01-01T00:00:00Z and moves only when every task waits) and the generator is seeded.

### Std.Http's names

From [decision 0078](decisions/0078-http-requests-and-serving.md). JSON is written in camelCase, read exactly by a server and tolerantly by a client, and `[Name("...")]` on a field gives it another name.

| Name | What | Needs | Status |
|---|---|---|---|
| `Http.Get(url)`, `Post(url, body)`, `Put`, `Patch`, `Delete`, `Send(request)`, with `headers:` and `timeout:` | `Result<HttpResponse, HttpError>`: any status is `Ok`; 30 seconds, 10 MB and 5 redirects unless said otherwise | `Net` | built |
| `response.StatusCode`, `Ok`, `Header(name)`, `Text()`, `Bytes()`, `Json<T>(strict:)` | What came back; `Header` is a question, `Json<T>()` a `Result<T, HttpError>`, read as a client reads unless `strict: true`; `Text()` of bytes reads what isn't UTF-8 as U+FFFD | question | built |
| `Body.Json(value)`, `Body.Text(text, contentType:)`, `Body.Bytes(bytes, contentType:)`, `Body.Empty()` | What a request carries; bytes are copied | — | built |
| `HttpError` | `Unreachable`, `TimedOut`, `TooLarge`, `TooManyRedirects`, `Refused`, `Mismatch(Path, Wanted, Found)` | — | built |
| `Http.Serve(handler)` | Serves until the host stops; the handler takes a `Request` and gives a `Response`, waiting or not, and keeps no state (C0295). Each request in flight has an instance of the program to itself, from a pool of 256 with a queue as long behind it unless the host says otherwise | `Serve` | built, on Node, Deno, Bun and `workerd` |
| `request.Method`, `Url`, `Path`, `Query(name)`, `Header(name)`, `Text()`, `Bytes()`, `Json<T>()` | The request; its body is text or bytes by its `Content-Type` (decision 0082); `Json<T>()` is strict, and wants `application/json` | — | built |
| `Response.Text`, `Json`, `Bytes(bytes, contentType:)`, `Status`, `Invalid`; `WithStatus`, `WithHeader`, `Public(maxAge)`; `response.StatusCode`, `Header(name)`, `Content` | A response, and what a test reads of one; `no-store` unless `Public`; reading a bytes response's bytes back in a test isn't built | — | built |
| `Request.Get(url)`, `Request.Post(url, body)`, and the rest, with `headers:` | A request made by hand: `Http.Send` sends one, and a test calls a handler with one | — | built |
| `Response.Stream(bytes, contentType:)`, `Response.Lines(lines, contentType:)`, `Response.Events(events)` | A streamed answer, from a `Stream<Bytes>`, a `Stream<string>` or a `Stream<ServerEvent>`: the host pulls it, waits for a slow reader, and cancels the producer when the reader leaves (decision 0083) | — | built, on Node, Deno, Bun and `workerd` |
| `ServerEvent(data, event, id)`, `ServerEvent.Of(value, event:)`, `event.Json<T>()` | A server-sent event | — | built |
| `Http.Stream(request, timeout:, idle:)`; `stream.StatusCode`, `Ok`, `Header(name)`, `Bytes()`, `Lines()`, `Events()`, `Collect()` | A streamed answer read as it arrives: each reading is a stream of `Result`s whose failure is its last item; reading needs nothing | `Net` for `Http.Stream` | built |
| `response.Received()` | What a client would receive of a handler's `Response`, as an `HttpStream`, with no network: for tests | — | built |

### Std.Ai's names

From [decision 0114](decisions/0114-asking-a-model.md).

| Name | What | Needs | Status |
|---|---|---|---|
| `Llm.Ask<T>(prompt)`, with `system:`, `model:`, `maxTokens:` and `timeout:` | `Result<T, ModelError>`: the prompt is sent with `T`'s JSON Schema, and what comes back is read as a `T`. `model:` is a name the host gives one (`"default"` unless said), `maxTokens:` 16,000 and `timeout:` five minutes | `Llm` | built |
| `Llm.Text(prompt)`, with the same | `Result<string, ModelError>` | `Llm` | built |
| `Llm.Stream(prompt)`, with the same | `Stream<Result<string, ModelError>>`: the text as it is written; an `Err` is the last item, and without one the answer is whole ([decision 0135](decisions/0135-answers-as-they-are-written.md)) | `Llm` | built |
| `Llm.Used()` | `LlmUsed(Calls, Tokens, Dollars)`: what this request has used, or this run; `Dollars` is `None` where it isn't known | `Llm` | built |
| `[Replay("recordings/x.jsonl")]` on a `test`, and `cairn test --record` | The test's questions to a model and its web requests are answered from that file, and the command asks what it lacks ([decisions 0115](decisions/0115-recorded-answers.md) and [0152](decisions/0152-recorded-web-calls.md)) | — | built |
| `ModelError` | `Refused`, `CutOff`, `Mismatch(Path, Wanted, Found)`, `TooLong`, `Busy(RetryAfter)`, `BudgetExceeded(Budget)`, `TimedOut(After)`, `Rejected(Status, Message)`, `Unreachable` | — | built |

### Std.Db's names

From [decision 0113](decisions/0113-sqlite-first-and-smaller.md); [chapter 8](../spec/08-databases.md) says what each does.

| Name | What | Needs | Status |
|---|---|---|---|
| `Db.Open()` | `Result<Db, DbError>`: the database `cairn.toml` names, the same one each time in a run | `Db.Read` | built |
| `db.Query<T>(sql)` | `Result<List<T>, DbError>`: every row, each a record `T` | `Db.Read`, or `Db` if the SQL writes | built |
| `db.First<T>(sql)` | `Result<T?, DbError>`: the first row, or `None` | the same | built |
| `db.Execute(sql)` | `Result<long, DbError>`: how many rows it changed | `Db` | built |
| `db.Transaction(tx => ...)` | `Result<Result<T, E>, DbError>`: saved if the function gives `Ok`, and undone however else it ends | `Db.Read`, and what the function uses | built |
| `Sql` | What a string written at one of these calls becomes; nothing else makes one (C0309) | — | built |
| `DbError` | `Unavailable`, `Refused`, `WrongSchema`, `Duplicate(Key)`, `BrokenReference`, `CheckFailed`, `Busy`, `TimedOut(After)`, `TooManyRows(Limit)`, `TooManyBytes(Limit)`, `TooMuchMemory(Limit)`, `BudgetExceeded(Capability, Limit)`, `Failed` | — | built |

### Std.Time's names

| Name | What | Needs | Status |
|---|---|---|---|
| `Duration.Seconds(long)`, `Milliseconds`, `Microseconds`, `Nanoseconds`, `Minutes`, `Hours`, `Days`, `Duration.Zero()` | A length of time, whole nanoseconds; never a bare number (decision 0066). Up to 292 years either way; a longer one is arithmetic that overflows | — | built |
| `d.TotalNanoseconds`, `TotalMilliseconds`, `TotalSeconds`, `IsZero`, `IsNegative` | What it holds; `TotalSeconds` is a `double` | — | built |
| `d.Plus(Duration)`, `Minus`, `Times(long)`, `Abs()`, `CompareTo` | Arithmetic and order; it sorts | — | built |
| `d.ToString()` | As Go writes one: `1h30m0s`, `1.5s`, `250ms`, `500ns` | — | built |
| `Time.Now()` | `Instant`: a moment in UTC, from the wall clock | `Clock` | built |
| `t.Since(Instant)`, `t.Plus(Duration)`, `t.Minus(Duration)`, `t.UnixMilliseconds`, `Instant.FromUnixMilliseconds(long)`, `CompareTo` | The `Duration` between two moments, and moments moved | — | built |
| `t.ToString()`, `Instant.Parse(string)` | RFC 3339 to the millisecond, and to six or nine digits for a moment that has them; `Parse` reads `Z` or an offset and up to nine digits, and gives `None` for a moment before 21 September 1677 or after 11 April 2262, which an `Instant` can't hold | question | built |
| `Stopwatch.Start()`, `watch.Elapsed()` | A `Duration` from a clock that never goes backwards: not an `Instant` | `Clock` | built |
| `await Time.Sleep(Duration)` | A pause; a cancelled task stops waiting at once | `Clock` | built |
| `await task.WithTimeout(Duration)` | `Result<T, TimedOut>`: the value, or `TimedOut(After)` with the task cancelled | `Clock` | built |

### Std.Random's names

| Name | What | Needs | Status |
|---|---|---|---|
| `Random.Int(int min, int max)` | From `min` up to but not including `max`, as C#'s `Random.Next`; `max <= min` gives `min` | `Random` | built |
| `Random.Double()`, `Random.Bool()` | In [0, 1); true or false | `Random` | built |
| `Random.Pick<T>(List<T>)` | `T?`: `None` for an empty list | question, `Random` | built |
| `Random.Shuffle<T>(List<T>)` | A copy in a random order | `Random` | built |
| `Random.Bytes(int)`, `Random.Id()` | Bytes; a version 4 UUID | `Random` | built |

### Std.Dom's names

From [decision 0085](decisions/0085-bindings-fourth-cut.md), built. `Element` is an `extern class`, so a program's own binding can take one. What reads the page is a method, `element.Text()` and `Dom.Body()`, since a property can't say what it uses. A program that uses `Dom` is refused when it loads anywhere but a browser page (`tests/host/dom.crn` is driven in each browser).

| Name | What | Needs | Status |
|---|---|---|---|
| `Dom.Find(selector)`, `Dom.FindAll(selector)`, `Dom.Create(tag)`, `Dom.Body()` | An `Element?`, a `List<Element>`, a new `Element` (a `script` that never runs), the page's body | `Dom` | built |
| `element.Find(selector)`, `element.FindAll(selector)` | The same, inside it | `Dom` | built |
| `element.Text()`, `SetText(text)`, `Value()`, `SetValue(text)` | Its text, and a field's value | `Dom` | built |
| `element.Attribute(name)`, `SetAttribute(name, value)`, `RemoveAttribute(name)` | An attribute, as a question; none that would run text as code is set, and a warning is logged. Without `Net`, an attribute that loads or sends to an address (`src`, `href`, `srcset`, `action` and the rest) names only the page's own site, a picture as `data:`, `mailto:` or `tel:`, and a `style` (or a `style` element's text) can name no address at all, since it would send another site what the address carries | `Dom` | built |
| `element.Classes()`, `AddClass(name)`, `RemoveClass(name)` | Its classes | `Dom` | built |
| `element.Append(child)`, `Remove()`, `Clear()`, `Focus()`, `ScrollIntoView()` | The tree, and where the page looks | `Dom` | built |
| `element.Clicks()`, `Inputs()`, `Submits()`, `Keys(keys:, preventDefault:)` | Events as streams: a `Click`, the field's value, a `Submit`, a `KeyPress`. Up to 256 wait for a busy loop. `Click(X, Y, Shift, Ctrl, Alt, Meta)`, `Submit(Names, Values)` with `Field(name)`, `KeyPress(Key, Shift, Ctrl, Alt, Meta)` | `Dom` | built |

### Std.Crypto's names

From [decision 0036](decisions/0036-cryptography-from-the-platform.md), every call a host call, every one `async`:

| Name | What | Needs | Status |
|---|---|---|---|
| `Crypto.Sha256(Bytes)`, `Crypto.Sha512(Bytes)` | A hash | nothing | built |
| `Crypto.Equal(Bytes, Bytes)` | Two secrets compared without the time saying where they differ: each side's HMAC under a key made for the call | nothing | built |
| `Ed25519PublicKey.ImportRaw(Bytes)`, `key.Verify(Bytes message, Bytes signature)`, `key.Raw` | An Ed25519 key from its 32 bytes, a `Result<Ed25519PublicKey, CryptoError>`, and a signature checked: a `bool`, `false` for a signature of the wrong length | nothing | built |
| `P256PublicKey.ImportJwk(Bytes)`, `ImportCose(Bytes)`, `key.Verify(Bytes message, Bytes signature)` | An ECDSA P-256 signature checked, raw or DER: the algorithm is the key's type, never the message's ([decision 0075](decisions/0075-crash-trails-receipts-and-checked-proofs.md)). An import is a `Result<P256PublicKey, CryptoError>`, `BadKey(Why)` for anything but a public key on P-256, and `key.Raw` is its uncompressed point | nothing | built |
| `HmacKey.Import(Secret<string>)`, `ImportBase64`, `ImportHex`, `key.Sign(Bytes)`, `key.Verify(Bytes message, Bytes tag)` | HMAC-SHA-256, as webhooks are signed with. An import is a `Result<HmacKey, CryptoError>` ([decision 0150](decisions/0150-keys-the-program-cannot-read.md)) | nothing | built |
| `AeadKey.Import(Secret<string>)`, `key.Seal(Bytes, context)`, `key.Open(Bytes, context)` | AES-256-GCM, with a nonce the host draws; `Open` is a question, and any way of being wrong is `Rejected` | `Random` to seal | built |
| `SigningKey.Import(Secret<string>)`, `key.Sign(Bytes)`, `key.PublicKey()` | Ed25519 | nothing | built |
| `Generate()` for each, `key.Export()` | A key the program makes, and gives out as a `Secret` | `Random` | when a program needs it |
| `Hkdf.Derive` | A key from a key | | when a program needs it |
| `KeyPair.Generate()`, `publicKey.SealTo(Bytes)`, `pair.Open(Bytes)` | HPKE, to someone's public key | `Random` to make or seal | when a program needs it |
| `Password.Hash(string)`, `Password.Verify(string, string)` | PBKDF2 until Argon2id | `Random` to hash | when a program needs it |

A host whose Web Cryptography lacks an algorithm panics, saying which, rather than answer `false`, and so does one whose Ed25519 fails RFC 8032's own tests, which the loader asks it first (decision 0085); every host the project promises has them all (`tests/corpus/run/std-crypto.crn`).

The question decision 0036 left, whether hashing may be called from a function that isn't `async`, is answered by decision 0047: it can't, since hashing is a host call and every host call that may wait is `async`.
