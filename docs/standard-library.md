# The standard library

Every public type and member of the standard library's namespaces, written by `scripts/std_reference.py` from the library's own source; don't edit it. What a program sees without them (`string`, `List`, `Map`, `Option`, `Result`, `Console`, `Log`, `Assert`) is in [the built-in types](stdlib.md), member by member; [the language in one page](language.md) shows them at work.

`using Std.Http;` opens a namespace. A member that says `uses Net` needs that capability, declared by the program and granted by whoever runs it ([permissions](../spec/03-permissions.md)). A record's fields are part of its signature; what an `opaque` one holds isn't shown. [Your own program](your-own-program.md) uses some of it, start to end.

What a program is started with needs no namespace: `args` is what follows `--`, and `Console.ReadLine()` and `Console.ReadAll()` read what is piped in, with `Stdin` ([your own program](your-own-program.md#files-arguments-and-what-is-piped-in)).

## Std.Http

Requests out, and serving. Sending needs `Net`, serving `Serve`.

### HttpError

Why no response arrived, or why one wasn't what was wanted.

```text
enum HttpError {
    /// No answer: the name didn't resolve, the connection failed, or it ended early.
    Unreachable(string Why),
    TimedOut(Duration After),
    /// The response was larger than the limit, in bytes.
    TooLarge(long Limit),
    TooManyRedirects(int Limit),
    /// Not sent: a host this run may not reach or a secret may not go to, not `http` or
    /// `https`, a redirect from `https` to `http`, or a method or header HTTP doesn't allow.
    Refused(string Why),
    /// The body wasn't the JSON wanted: where in it, what was wanted, what was found.
    Mismatch(string Path, string Wanted, string Found),
}
```

### Body

What a request carries: `Body.Json(order)`, `Body.Text("hi")`, `Body.Bytes(png, "image/png")`, or nothing. A body is text or bytes, never both: `Raw` holds the bytes of one sent as bytes (decision 0082).

- `static Body Empty()`: No body at all.
- `bool IsEmpty`: Whether there is one to send.
- `static Body Json<T>(T value)`: `value` as JSON, sent as `application/json`.
- `static Body Form(Map<string, string> fields)`: Fields as a form sends them, `amount=500&currency=usd`, each name and value encoded: what many services' APIs take in place of JSON.
- `static Body Text(string text, string contentType = "text/plain; charset=utf-8")`: Text, sent as `text/plain` unless `contentType` says otherwise.
- `static Body Bytes(Bytes bytes, string contentType = "application/octet-stream")`: Bytes, sent as `application/octet-stream` unless `contentType` says otherwise. They are copied: the buffer given stays the caller's, to change or free.

### Auth

Who a request says it is from (decision 0100): `Auth.Bearer(key)`. The host puts the secret's text in as the request leaves, only for the hosts it named for it, and not where a redirect to another host leads.

- `static Auth Empty()`: Nobody: the request carries no secret.
- `static Auth Bearer(Secret<string> key)`: `Authorization: Bearer ...`, as most services take a key or a token.
- `static Auth Basic(string user, Secret<string> password)`: `Authorization: Basic ...`: a user's name, and a password no one reads.
- `static Auth Header(string name, Secret<string> key)`: The secret alone, in a header of its own such as `x-api-key`. The host has to name that header beside the secret: `"api.example.com in x-api-key"`.

### Request

A request: one to send (`Request.Get(url)`, `Request.Post(url, Body.Json(order))`), and the one a handler is given. A test makes one by hand and calls its handler with it, with no network and no grant.

- `string Method`: `GET`, `POST` and the rest, in capitals.
- `string Url`: The URL to send to, or, of a request being served, its path and query as sent.
- `static Request Get(string url, Map<string, string> headers = [:], Auth auth = Auth.Empty())`
- `static Request Delete(string url, Map<string, string> headers = [:], Auth auth = Auth.Empty())`
- `static Request Post(string url, Body body = Body.Empty(), Map<string, string> headers = [:], Auth auth = Auth.Empty())`
- `static Request Put(string url, Body body = Body.Empty(), Map<string, string> headers = [:], Auth auth = Auth.Empty())`
- `static Request Patch(string url, Body body = Body.Empty(), Map<string, string> headers = [:], Auth auth = Auth.Empty())`
- `string? Header(string name)`: The header called `name`, whatever its case. Several of one name are joined by `, `. The host writes `Vary` from the headers a handler asked for.
- `string Path`: The path as it was sent, `/orders/7` of `/orders/7?full=1`: nothing in it is decoded, so it is the path every proxy in front of the program saw.
- `string? Query(string name)`: The first `name` of the query, decoded: `Query("q")` of `/find?q=caf%C3%A9+au+lait` is `café au lait`. `None` if the query has none; `""` for a bare `?q`.
- `string Text()`: The body as text. One the client sent as bytes (`image/png`, say) is read with U+FFFD for each sequence that isn't UTF-8 (decision 0082).
- `Bytes Bytes()`: The body as bytes, in a buffer of the caller's own: what was sent as bytes, or the UTF-8 of what was sent as text. A server takes a body as bytes when its `Content-Type` isn't text, JSON or a URL-encoded form (decision 0082).
- `Result<T, HttpError> Json<T>()`: The body read as a `T`, exactly: it has to have been sent as `application/json` (or `+json`), a property `T` doesn't have is an `Err` that names it, and so is one given twice. `Response.Invalid(error)` answers with what was wrong.

### Response

What a handler answers with: `Response.Text("hi")`, `Response.Json(order)`, `Response.Status(404)`, then `.WithStatus(201)`, `.WithHeader("Location", url)` and `.Public(maxAge: Duration.Minutes(5L))`. The host sends it `Cache-Control: no-store` unless it is `Public`.

- `int StatusCode`: The status: what a test asks of its handler's answer, with `Header` and `Content`.
- `string Content`: The body, as text. `Json.Read<T>(response.Content)` reads it. One answered with bytes is read with U+FFFD for each sequence that isn't UTF-8.
- `static Response Text(string text, string contentType = "text/plain; charset=utf-8")`: `text` as `text/plain`, with status 200.
- `static Response Json<T>(T value)`: `value` as JSON, with status 200.
- `static Response Bytes(Bytes bytes, string contentType = "application/octet-stream")`: Bytes, as `application/octet-stream` unless `contentType` says otherwise, with status 200 (decision 0082). They are copied: the buffer given stays the handler's.
- `static Response Stream(Stream<Bytes> bytes, string contentType = "application/octet-stream")`: An answer sent as it is made (decision 0083): each item of `bytes` as it comes, the host asking for the next when the reader has taken the last. A reader who leaves ends the stream, cancelling what makes it where it waits.
- `static Response Lines(Stream<string> lines, string contentType = "text/plain; charset=utf-8")`: The same from lines: each item, then a line break. `application/x-ndjson` for JSON a line.
- `static Response Events(Stream<ServerEvent> events)`: Server-sent events, as `text/event-stream`. Never `Public`; and when nothing has been sent for a while the host sends a comment line, so that a proxy doesn't take a model that is thinking for a connection that is dead.
- `HttpStream Received()`: What a client would receive of this answer, read as a client reads one: its status, its headers and `Content-Type`, and its body as bytes, lines or events, streamed or not, with no network and no grant. For tests (decision 0083): `await response.Received().Collect()` has the bytes of `Response.Bytes`. The headers the host adds itself (`Cache-Control`, `Vary`) aren't among them.
- `static Response Status(int code)`: A status and no body: `Response.Status(404)`.
- `static Response Invalid(HttpError error)`: A `400` that says what was wrong with the request's JSON, in one shape: where (`$.items[2].qty`), what was wanted and what was found. Nothing of the program is in it.
- `Response WithStatus(int code)`: The same response with another status.
- `Response WithHeader(string name, string value)`: The same response with a header more. One of the same name, whatever its case, is replaced.
- `Response Public(Duration maxAge)`: The same response, which any cache may keep for `maxAge` and hand to anyone. The host sends it `no-store` all the same if the handler asked for `Authorization` or `Cookie`: what was answered to one caller isn't for the next.
- `string? Header(string name)`: The header called `name`, whatever its case.

### ServerEvent

A server-sent event (decision 0083): its data, and a name and an id if it has them.

```text
record ServerEvent(string Data, string Event = "", string Id = "")
```

- `static ServerEvent Of<T>(T value, string event = "")`: `value` written as JSON, as the event's data.
- `Result<T, HttpError> Json<T>()`: The data read as a `T`, as a client reads someone else's JSON.

### HttpResponse

What came back. Any status is a response: `Ok` says whether it is a 2xx.

- `int StatusCode`: The status, whatever it is.
- `bool Ok`: Whether the status is from 200 to 299.
- `string? Header(string name)`: The header called `name`, whatever its case. Several of one name are joined by `, `.
- `string Text()`: The body as text. One that isn't text (an image, say) is read with U+FFFD for each sequence that isn't UTF-8, as a browser's `text()` reads it: `Bytes()` has its bytes as they are (decision 0082).
- `Bytes Bytes()`: The body as bytes, in a buffer of the caller's own.
- `Result<T, HttpError> Json<T>(bool strict = false)`: The body read as a `T`, as a client reads an API it doesn't own: a property fills the field of its name whatever its case, `_` or `-`, and one `T` doesn't have is passed over. `strict: true` reads exactly.

### HttpStream

A streamed answer (decision 0083), from `Http.Stream` as soon as its status and headers have come, or from `response.Received()`. Its body is read once, as bytes, lines or server-sent events, whichever is asked first; each is a stream whose failure is its last item. Reading it needs nothing: the request was made by whoever could.

- `int StatusCode`: The status, whatever it is.
- `bool Ok`: Whether the status is from 200 to 299.
- `string? Header(string name)`: The header called `name`, whatever its case.
- `Stream<Result<Bytes, HttpError>> Bytes()`: The body as it arrives, a piece at a time.
- `async Stream<Result<string, HttpError>> Lines()`: The body a line at a time, each without its line break (`\n`, or `\r\n`). A line of more than 1 MiB is `TooLarge`, and one that isn't UTF-8 is `Mismatch`.
- `async Stream<Result<ServerEvent, HttpError>> Events()`: The body as server-sent events, read as the format says: `data:` lines joined by line breaks, `event:` and `id:` taken, comments and `retry:` passed over, and an event the body ends in the middle of dropped. One of more than 1 MiB is `TooLarge`.
- `async Result<HttpResponse, HttpError> Collect()`: The rest of the body, read whole up to 10 MB, as `Http.Send` reads one: for a status that isn't a 2xx, whose body is an error to read, or for a test.

### Http

Requests: `await Http.Get(url)`, `await Http.Post(url, Body.Json(order))`.

- `static string Encode(string text)`: `text` as one part of an address or of a form: every byte but letters, digits and `-._~` written as `%XX`, so a value can't add a path, a parameter or a field.
- `static async Result<HttpResponse, HttpError> Get(string url, Map<string, string> headers = [:], Duration timeout = Duration.Seconds(30L), Auth auth = Auth.Empty()) uses Net`
- `static async Result<HttpResponse, HttpError> Delete(string url, Map<string, string> headers = [:], Duration timeout = Duration.Seconds(30L), Auth auth = Auth.Empty()) uses Net`
- `static async Result<HttpResponse, HttpError> Post(string url, Body body = Body.Empty(), Map<string, string> headers = [:], Duration timeout = Duration.Seconds(30L), Auth auth = Auth.Empty()) uses Net`
- `static async Result<HttpResponse, HttpError> Put(string url, Body body = Body.Empty(), Map<string, string> headers = [:], Duration timeout = Duration.Seconds(30L), Auth auth = Auth.Empty()) uses Net`
- `static async Result<HttpResponse, HttpError> Patch(string url, Body body = Body.Empty(), Map<string, string> headers = [:], Duration timeout = Duration.Seconds(30L), Auth auth = Auth.Empty()) uses Net`
- `static async Result<HttpResponse, HttpError> Send(Request request, Duration timeout = Duration.Seconds(30L)) uses Net`: Sends `request`. The response of any status is `Ok`; `Err` says why none arrived.
- `static async Result<HttpStream, HttpError> Stream(Request request, Duration timeout = Duration.Seconds(30L), Duration idle = Duration.Seconds(30L)) uses Net`: Sends `request` and gives its answer as soon as its status and headers have come, to be read as it arrives (decision 0083). `timeout` is for the head; `idle` is the longest wait for more of the body, past which reading it is `TimedOut(idle)`. Any status is `Ok`, as with `Send`; leaving the loop that reads it, or cancelling the task, ends the request.
- `static async void Serve(Func<Request, Task<Response>> handler) uses Serve`

## Std.Env

The settings and secrets the host names. Needs `Env`.

### EnvError

Why a setting or a secret wasn't given.

```text
enum EnvError {
    /// The host names it, and it isn't set.
    Missing(string Name),
    /// The host doesn't name it, or names it as something else: what would change that.
    Refused(string Name, string Why),
}
```

### Env

What the program's host sets for it: `Env.Get("PORT")`, `Env.Secret("STRIPE_KEY")`.

- `static Result<string, EnvError> Get(string name) uses Env`: The setting called `name`, which the host grants by that name: `Env(PORT)`. One the host lists as a secret is refused here.
- `static Result<Secret<string>, EnvError> Secret(string name) uses Env`: The secret called `name`, which the host lists with where it may go. The program can send it, and can't read it without `Reveal`.

## Secret

`Secret<T>`, which every program sees without a `using`.

### Secret\<T>

A key, a token or a password: shown as `Secret(***)` wherever it becomes text, never written as JSON, never compared, and read only with `Reveal()`, which needs a capability of its own.

- `static Secret<U> Of<U>(U value)`: A secret the program was given some other way, such as a token in an answer. From here on it is hidden as any other; what it was made from isn't.
- `string ToString()`: `Secret(***)`, whatever it holds.
- `T Reveal() uses Reveal`: What it holds. It needs `Reveal`, which nothing else covers, so a host that doesn't grant it runs no program that reads a key.

## Std.Ai

Questions to a language model. Needs `Llm`.

### ModelError

Why a model gave no answer, or one that can't be used. A later `0.2.x` may add a case, so a `match` on one needs a catch-all.

```text
enum ModelError {
    /// The model or its provider declined.
    Refused(string Why),
    /// The answer reached `maxTokens` before it was finished.
    CutOff(int MaxTokens),
    /// The answer isn't the type asked for: where in it (`$` is the whole), what was wanted
    /// there, and what was found.
    Mismatch(string Path, string Wanted, string Found),
    /// The prompt doesn't fit the model.
    TooLong(string Why),
    /// The provider has too much to do, or this key has asked too often: how long it said to
    /// wait, if it did.
    Busy(Duration? RetryAfter),
    /// The host's limit on calls or tokens is reached: nothing was sent.
    BudgetExceeded(string Budget),
    /// The provider turned the request down, with its status; or, with status 0, the host
    /// did, and nothing was sent.
    Rejected(int Status, string Message),
    /// No answer came in the `timeout` of the question.
    TimedOut(Duration After),
    /// No answer came, or none that could be read.
    Unreachable(string Why),
}
```

### LlmUsed

What a program's questions have used so far: how many were sent, the tokens of them and of their answers, and what they cost at the prices `cairn.toml` gives, in dollars. `None` where one was of a model that has no price there, or ended without a word of what it used. A later `0.2.x` may add to it.

```text
record LlmUsed(int Calls, long Tokens, double? Dollars)
```

### Llm

Questions to a language model: `await Llm.Ask<Review>(prompt, model: "fast")`, `await Llm.Text(prompt)`.

- `static async Result<T, ModelError> Ask<T>(string prompt, string system = "", string model = "default", int maxTokens = 16_000, Duration timeout = Duration.Minutes(5L)) uses Llm`: Asks for a `T`, whose shape and `///` comments go with the question as a JSON Schema. An answer that doesn't fit is `Mismatch`, never a value. One that fits can still be false.
- `static async Result<string, ModelError> Text(string prompt, string system = "", string model = "default", int maxTokens = 16_000, Duration timeout = Duration.Minutes(5L)) uses Llm`: Asks for text, and gives it as the model wrote it.
- `static async Stream<Result<string, ModelError>> Stream(string prompt, string system = "", string model = "default", int maxTokens = 16_000, Duration timeout = Duration.Minutes(5L)) uses Llm`: Asks for text, and gives it as the model writes it, a few words at a time: `await foreach (part in Llm.Stream(prompt)) { ... }`. An answer that ends early ends in an `Err`, with the whole words that came before; without one, it is whole. The question is sent when the first of it is waited for, and leaving the loop stops it.
- `static LlmUsed Used() uses Llm`: What the questions of this request have used so far, or of the whole run outside one: those an agent asked, and those that gave no answer, too. One that is still being answered is among the calls, and what it takes and costs isn't known until it ends.

## Std.Agents

A model that calls the program's own functions. Needs `Llm`, `Agent` and what those use.

### AgentError

Why an agent gave no answer. A later `0.2.x` may add a case, so a `match` on one needs a catch-all.

```text
enum AgentError {
    /// It was still calling tools at the last of this many steps, each a question to the model.
    /// What it asked for last wasn't done.
    StepLimit(int Steps),
    /// The model gave no answer, or one that can't be used.
    Model(ModelError Why),
}
```

### ToolCall

A call a model asks for: the tool by its name, and the arguments it gave, as JSON. What can't be seen in them is written as its escape.

```text
record ToolCall(string Tool, string Arguments)
```

### Tool

A function marked `[Tool]`, where one is wanted: its name in a list of tools makes it, with what only the program has, `CancelOrder with { me = me }`.

### ChatPart

What `chat.Stream` gives as it comes: some more of what the model says, or the name of a tool that is being run, one of the program's own. A later `0.2.x` may add a case, so a `match` on one needs a catch-all.

```text
enum ChatPart {
    Text(string Text),
    Tool(string Name),
}
```

### Agent

A model with tools: `await Agent.Run<Answer>(letter, tools: [GetOrder, CancelOrder], outside: true)`.

- `static async Result<T, AgentError> Run<T>(string prompt, List<Tool> tools, string system = "", string model = "default", int maxSteps = 8, bool outside, Func<ToolCall, Task<bool>> approve = _ => false, int maxTokens = 16_000, Duration timeout = Duration.Minutes(5L)) uses Llm, Agent`: Asks for a `T` and lets the model call `tools` on the way, up to `maxSteps` questions to it. When it is done, it is asked once more, for its answer as a `T`. What a tool gives goes back to the model; so does its error, and arguments that don't fit, which the tool never sees. A tool that could change something runs freely until text from outside has come into the conversation: from a tool that uses more than the program's own database, or in `prompt`. From then on each such call is given to `approve` first, and isn't made unless that gives `true`. With no `approve`, it isn't made. `outside` is said every time: `true` where somebody else wrote any of `prompt`, a customer, a page or a letter, and `false` where it is all the program's own. An agent that a tool runs is part of the conversation the tool was called from: it begins with what that one has read, asks its own `approve`, and what it reads counts in both.

### Chat

A conversation that remembers what was said: `let chat = Chat(tools: [GetOrder], system: "You help at a shop.");`, then `await chat.Text("Where is order 12?", outside: true)`, as many times as there is something to say. Its tools, its system text and its model are what they were when it began. Its tools are run, and asked about first, as an agent's are. When a question ends in an error, what the model had done by then stays in the conversation, so that asking again doesn't do it twice. A question that came to nothing is forgotten.

- `Chat(List<Tool> tools = [], string system = "", string model = "default")`
- `async Result<T, AgentError> Ask<T>(string prompt, int maxSteps = 8, bool outside, Func<ToolCall, Task<bool>> approve = _ => false, int maxTokens = 16_000, Duration timeout = Duration.Minutes(5L)) uses Llm, Agent`: Asks for a `T`, as `Agent.Run` does, with all that was said before. `outside` says whether somebody else wrote any of `prompt`; what an earlier question brought stays in. One question at a time: asked before the last was answered, it takes that one's place, which ends in an error.
- `async Result<string, AgentError> Text(string prompt, int maxSteps = 8, bool outside, Func<ToolCall, Task<bool>> approve = _ => false, int maxTokens = 16_000, Duration timeout = Duration.Minutes(5L)) uses Llm, Agent`: Asks for text, and gives it as the model wrote it.
- `async Stream<Result<ChatPart, AgentError>> Stream(string prompt, int maxSteps = 8, bool outside, Func<ToolCall, Task<bool>> approve = _ => false, int maxTokens = 16_000, Duration timeout = Duration.Minutes(5L)) uses Llm, Agent`: Asks for text, as `Text` does, and gives it as the model writes it, with each tool it has run on the way: `await foreach (part in chat.Stream(letter, outside: true)) { ... }`. What a model says before it calls a tool is in it too. An answer that ends early ends in an `Err`, with the whole words that came before; without one, it is whole, and the conversation has it. The question is sent when the first of it is waited for, and leaving the loop stops it.
- `string Save()`: The conversation as text, for `Chat.Open` to go on with. Keep it where only the program can write, its database, and never in a page: it says what the model has read, and whoever can change it can change that. Saved while a question is under way, it says of each call that hasn't been answered that it may have been made: this conversation may go on to make it. Two requests that open the same text each save their own, and the last one wins. The spec's chapter 5 shows how to let one in at a time.
- `static Result<Chat, AgentError> Open(string saved, List<Tool> tools = [])`: A saved conversation, to go on with. `tools` are the program's tools today: the model goes on with those it was told of when it began, and one that is gone gives it an error. Text from outside is in it if it was when it was saved, or if a tool it used brings some today, or is gone.

## Std.Mcp

The program's own tools, offered to other people's agents. Needs `Agent` and what those use.

### Mcp

The program's tools, for other people's agents: `await Http.Serve(request => Mcp.Answer(request, [FindOrder, Refund]));`.

- `static bool OverStdio(Request request) uses Agent`: Whether a request came over the program's own input (`--listen stdio`), and so from whoever started the program, who has no header to put a key in. Ask before looking for one: `if (!Mcp.OverStdio(request) && !await Known(request))`.
- `static async Response Answer(Request request, List<Tool> tools, string name = "cairn", string version = "1.0.0", string about = "") uses Agent`: Answers one message of the Model Context Protocol: which tools there are, or what one gave. A tool's `Err`, and arguments that don't fit, go back for the model to read, and arguments that don't fit never reach the tool. Whoever can send the program a request can call every one of `tools`. Which text the agent has read isn't known here, so nothing is asked before a tool that changes something: the agent is told which do, and asking is up to it. An agent that a tool runs starts as if text from outside had been read. A tool that panics, or that the program's stop cuts off, is told to the agent as one that may have done its work. A panic is in the log.

## Std.Db

The project's database, its SQL checked when compiling. Needs `Db`.

### DbError

Why the database didn't do what was asked. Nothing a statement was given is in it. A later `0.2.x` may add a case, so a `match` on one needs a catch-all.

```text
enum DbError {
    /// There is no database here, or its file can't be used.
    Unavailable(string Why),
    /// The host refused: this run isn't granted that, the `Db` is of a transaction that has
    /// ended, or a value can't be stored whole (a number that isn't finite, or a string with a
    /// zero character in it).
    Refused(string Why),
    /// The tables aren't what the program was checked against: a migration hasn't been
    /// applied, or someone changed them by hand.
    WrongSchema(string Why),
    /// Another row has this already: the columns that may not repeat, `users.email`.
    Duplicate(string Key),
    /// A row refers to one that isn't there, or is referred to by one that is.
    BrokenReference,
    /// A `check` of the table's, or a column that may not be null.
    CheckFailed(string Why),
    /// Another had the database for as long as this waited, or the task was cancelled.
    Busy,
    /// The statement ran for longer than the project lets one, `seconds` in `cairn.toml`, and
    /// was stopped. Nothing of it was saved, nor of a transaction it was in.
    TimedOut(Duration After),
    /// The answer has more rows than this many.
    TooManyRows(long Limit),
    /// The answer, or one value, is more than this many bytes.
    TooManyBytes(long Limit),
    /// The statement needed more than this many bytes of memory, to sort or compare what it
    /// read, and was stopped as one that ran too long is.
    TooMuchMemory(long Limit),
    /// The host's limit on this run is reached.
    BudgetExceeded(string Capability, long Limit),
    /// Anything else, a column that holds what its type can't say among it.
    Failed(string Why),
}
```

### Sql

SQL written as a string at a call of `Db`'s: `$"select name from users where id = {id}"`. Each `{value}` is sent beside it and is never part of it. Nothing else makes one.

### Db

The project's database, or a transaction on it: `let db = (await Db.Open())?;`.

- `static async Result<Db, DbError> Open() uses Db.Read`: The database `cairn.toml` names. Asked again, it is the same one.
- `async Result<List<T>, DbError> Query<T>(Sql sql) uses Db.Read`: Every row, each a `T`, whose fields are filled by the columns of their names. SQL that writes (`... returning id`) needs `Db`.
- `async Result<T?, DbError> First<T>(Sql sql) uses Db.Read`: The first row, or `None` where there is none. SQL that writes needs `Db`.
- `async Result<long, DbError> Execute(Sql sql) uses Db`: Changes rows, and says how many.
- `async Result<Result<T, E>, DbError> Transaction<T, E>(Func<Db, Task<Result<T, E>>> work) uses Db.Read`: What `work` does is saved when it gives `Ok`, and undone when it doesn't, however it ends. `work` is handed a `Db` of its own, which ends with it; until then, a statement on this one waits. A transaction inside a transaction is undone alone.

## Std.Fs

Files in the folders the host names. Reading needs `Fs.Read`, changing `Fs.Write`.

### FsError

Why something couldn't be done with a file.

```text
enum FsError {
    /// There is nothing at that path.
    NotFound(string Path),
    /// The run wasn't granted the folder, or what is there isn't something it may reach: what
    /// is wrong, and what would change it.
    Refused(string Why),
    /// The file isn't text: it holds bytes that aren't UTF-8. `ReadBytes` reads it.
    NotText(string Path),
    /// More than the limit: of the bytes of a file read or written whole (`Lines` reads one of
    /// any size), of a line, or of the names in a folder.
    TooLarge(long Limit),
    /// The system couldn't: the disk is full, or it doesn't let this program.
    Failed(string Why),
}
```

### FileInfo

What is known of a file without reading it.

```text
record FileInfo(long Size, Instant Changed, bool IsFolder)
```

### FolderEntry

Something in a folder: its name, and whether it is a folder itself.

```text
record FolderEntry(string Name, bool IsFolder)
```

### Fs

Files, by their path: `Fs.ReadText("data/films.csv")`. The host grants the folder, `Fs.Read(./data)`.

- `static async Result<string, FsError> ReadText(string path) uses Fs.Read`: The whole file as text, up to 64 MiB.
- `static async Result<Bytes, FsError> ReadBytes(string path) uses Fs.Read`: The whole file, up to 64 MiB.
- `static Stream<Result<string, FsError>> Lines(string path) uses Fs.Read`: The file a line at a time, whatever its size, each without its line break (`\n`, or `\r\n`). A line of more than 1 MiB is `TooLarge`, and ends it.
- `static async Result<List<FolderEntry>, FsError> List(string folder) uses Fs.Read`: What is in the folder, by name. What the program couldn't open isn't there: links, and names that start with a dot.
- `static async Result<FileInfo?, FsError> Info(string path) uses Fs.Read`: Its size, when it was changed and whether it is a folder, or `None` where there is nothing.
- `static async Result<void, FsError> WriteText(string path, string text) uses Fs.Write`: Makes the file, or puts this in place of all it held. Whoever reads it meanwhile finds the old one or the new one, whole.
- `static async Result<void, FsError> WriteBytes(string path, Bytes bytes) uses Fs.Write`: `WriteText`, of bytes.
- `static async Result<void, FsError> AppendText(string path, string text) uses Fs.Write`: Adds to the end of the file, which is made if there is none. A disk that fills may leave a part of it.
- `static async Result<void, FsError> MakeFolder(string path) uses Fs.Write`: Makes the folder, and those above it that aren't there. One that is there is left.
- `static async Result<void, FsError> Delete(string path) uses Fs.Write`: Takes away a file, or a folder with nothing in it.
- `static Folder In(string folder)`: The same calls, held to one folder: for a name that came from somebody else. It grants nothing, and is looked at when it is used.

### Folder

One folder of the program's: `let pages = Fs.In("pages");`. No name given to it leads out.

- `async Result<string, FsError> ReadText(string path) uses Fs.Read`: `Fs.ReadText`, in this folder.
- `async Result<Bytes, FsError> ReadBytes(string path) uses Fs.Read`: `Fs.ReadBytes`, in this folder.
- `async Stream<Result<string, FsError>> Lines(string path) uses Fs.Read`: `Fs.Lines`, in this folder.
- `async Result<List<FolderEntry>, FsError> List(string folder) uses Fs.Read`: `Fs.List`, in this folder: `List(".")` is the folder itself.
- `async Result<FileInfo?, FsError> Info(string path) uses Fs.Read`: `Fs.Info`, in this folder.
- `async Result<void, FsError> WriteText(string path, string text) uses Fs.Write`: `Fs.WriteText`, in this folder.
- `async Result<void, FsError> WriteBytes(string path, Bytes bytes) uses Fs.Write`: `Fs.WriteBytes`, in this folder.
- `async Result<void, FsError> AppendText(string path, string text) uses Fs.Write`: `Fs.AppendText`, in this folder.
- `async Result<void, FsError> MakeFolder(string path) uses Fs.Write`: `Fs.MakeFolder`, in this folder.
- `async Result<void, FsError> Delete(string path) uses Fs.Write`: `Fs.Delete`, in this folder.
- `Folder In(string folder)`: A folder in this one, held to both.

## Std.Evals

The rows an `eval` runs over and the scores it gives. A file with an `eval` sees it without a `using`, and no other can use it. Asking a judge needs `Llm`.

### Dataset\<T>

Rows with their right answers, from the project's `evals/` folder.

- `static Dataset<U> Csv<U>(string file)`: The rows of a CSV file as records. Its first line names a column for each field, in any order, and a column that is no field's is passed over. A field that may be missing, `int?`, is `None` where its cell is empty. A column that isn't there, or a cell of the wrong type, ends the eval before any model is asked.
- `static Dataset<U> Jsonl<U>(string file)`: The rows of a JSONL file, one JSON object to a line, as records: for rows with a list in them, or another record.
- `Dataset<T> Take(int count)`: The first `count` of them.
- `Dataset<T> Where(Func<T, bool> keep)`: Those that `keep` says yes to.

### Score

What a row was worth. Each has a name, which the report adds up under, and is from 0 to 1. A row is worth the average of its scores.

- `static void Exact<T>(string name, T got, T wanted) where T : Equatable`: 1 where the two are equal, and 0 where they aren't.
- `static void Within<T>(string name, T got, T wanted, T tolerance)`: 1 where two numbers are no further apart than `tolerance`, and 0 where they are, as they are written: 0.8 is within 0.1 of 0.7.
- `static void True(string name, bool held)`: 1 where `held` is true, and 0 where it isn't: for what the program can look up itself, such as a row in the database.
- `static void Of(string name, double value)`: A number the program worked out, from 0 to 1.
- `static async void Judge(string name, string answer, string rubric = "", string source = "", string model = "default") uses Llm`: Asks a model whether `answer` keeps to a rule: 1 for yes, 0 for no or for can't tell. The rule is `rubric`, or the score's own name where there is none. `source`, if given, is what the answer should rest on. The judge's answer is recorded as any other.

## Std.Json

Values as JSON and back.

### JsonError

Why a text isn't the JSON wanted: where in it (`$.items[2].cents`), what was wanted there, and what was found.

```text
record JsonError(string Path, string Wanted, string Found)
```

### Json

JSON text, written and read.

- `static string Write<T>(T value)`: `value` as JSON text. JSON has no `NaN` and no infinity, so a `double` that is one is a panic that says where: write `None` of a `double?` for a number that may not be there.
- `static Result<T, JsonError> Read<T>(string text, bool strict = true)`: `text` read as a `T`. Exactly, unless `strict: false`: a property the type doesn't have is an `Err` that names it, as is one given twice. With `strict: false`, as a client reads an API it doesn't own: a property fills the field of its name whatever its case, `_` or `-`, and one the type doesn't have is passed over. Either way, a field whose property isn't there is an `Err`, even one with a default value: a default is for whoever makes a `T` in a program. For one that may be left out, write a type with `?` (`bool? Member`), which is then `None`, and say what that means where you use it: `r.Member ?? false`.

## Std.Time

The time, waiting and timeouts. Most of it needs `Clock`.

### Duration

A length of time, to the nanosecond: `Duration.Seconds(5)`, `Duration.Milliseconds(250)`. It holds up to 292 years either way (`Duration.Days(106751)`). Making one longer panics, as whole numbers that overflow do.

```text
opaque record Duration(long Ns) : Comparable<Duration>
```

- `static Duration Zero()`
- `static Duration Nanoseconds(long n)`
- `static Duration Microseconds(long n)`
- `static Duration Milliseconds(long n)`
- `static Duration Seconds(long n)`
- `static Duration Minutes(long n)`
- `static Duration Hours(long n)`
- `static Duration Days(long n)`
- `long TotalNanoseconds`: The whole nanoseconds, milliseconds and seconds in it, rounded towards zero.
- `long TotalMilliseconds`
- `double TotalSeconds`: The seconds in it, with their fraction.
- `bool IsZero`
- `bool IsNegative`
- `Duration Plus(Duration other)`
- `Duration Minus(Duration other)`
- `Duration Times(long n)`
- `Duration Abs()`
- `int CompareTo(Duration other)`
- `string ToString()`: As Go writes one, which models read and write well: `1h30m0s`, `1.5s`, `250ms`, `1.2µs`, `500ns`, `0s`.

### Instant

A moment, in UTC, from the wall clock. Two of them give the `Duration` between them; it can be wrong when the computer's clock is set, so measure with a `Stopwatch`. It holds 21 September 1677 to 11 April 2262, to the nanosecond. Moving one past those, or making one from milliseconds that are, panics, as whole numbers that overflow do; `Parse` gives `None`.

```text
opaque record Instant(long UnixNs) : Comparable<Instant>
```

- `long UnixMilliseconds`: The whole milliseconds since 1970-01-01T00:00:00Z. A part of one is dropped, towards the past, as a database drops it.
- `static Instant FromUnixMilliseconds(long ms)`
- `Duration Since(Instant earlier)`: How long after `earlier` this is: negative if it is before.
- `Instant Plus(Duration d)`
- `Instant Minus(Duration d)`
- `int CompareTo(Instant other)`
- `string ToString()`: RFC 3339 in UTC, to the millisecond: `2026-12-12T09:30:00.000Z`. One with more digits has six or nine, `2026-12-12T09:30:00.000250Z`, so sort moments and not their texts.
- `static Instant? Parse(string text)`: `2026-12-12T09:30:00Z`, `2026-12-12T09:30:00.250Z`, or with an offset, `2026-12-12T03:30:00-06:00`: RFC 3339. Digits past the ninth are dropped, since an `Instant` counts nanoseconds. Anything else is `None`, and so is a moment before 1677-09-21T00:12:43.145224192Z or after 2262-04-11T23:47:16.854775807Z, which an `Instant` can't hold: `9999-12-31T23:59:59Z` is `None`.

### Stopwatch

Measures time on a clock that never goes backwards, whatever happens to the wall clock: `let watch = Stopwatch.Start();` then `watch.Elapsed()`.

- `static Stopwatch Start() uses Clock`
- `Duration Elapsed() uses Clock`: How long since it started.

### TimedOut

`WithTimeout`'s error: the time ran out first, and the task was cancelled.

```text
record TimedOut(Duration After)
```

### Time

The clock itself.

- `static Instant Now() uses Clock`: The moment now, from the wall clock.
- `static async void Sleep(Duration d) uses Clock`: Waits `d`, then goes on. A cancelled task stops waiting at once.

## Std.Random

Numbers and choices from the host's generator. Needs `Random`.

### Random

Random values: `Random.Int(1, 7)`, `Random.Pick(names)`.

- `static int Int(int min, int max) uses Random`: A whole number from `min` up to but not including `max`, as C#'s `Random.Next` has it: `Random.Int(1, 7)` is a die. A `max` at or below `min` gives `min`.
- `static double Double() uses Random`: A number from 0 up to but not including 1.
- `static bool Bool() uses Random`
- `static T? Pick<T>(List<T> items) uses Random`: One of `items`, each as likely as the others: `None` when there are none.
- `static List<T> Shuffle<T>(List<T> items) uses Random`: A copy of `items` in a random order, every order as likely as the others.
- `static Bytes Bytes(int count) uses Random`: `count` random bytes, freed as any `Bytes` is.
- `static string Id() uses Random`: A random UUID (version 4), as 36 characters: `3f2b8c1e-...`.

## Std.Crypto

Hashes, comparing secrets, checking signatures, and keys that sign and seal.

### CryptoError

Why a key wasn't imported, or what was sealed wasn't opened.

```text
enum CryptoError {
    /// Not a key of this kind, or not one written as its format says: what was wrong.
    BadKey(string Why),
    /// The host holds this key for something else: what would change that.
    Refused(string Why),
    /// Not sealed with this key and this context, or changed since. Which of them isn't said.
    Rejected,
}
```

### Crypto

Hashing and comparing: `await Crypto.Sha256(data)`.

- `static async Bytes Sha256(Bytes data)`: The SHA-256 of `data`: 32 bytes.
- `static async Bytes Sha512(Bytes data)`: The SHA-512 of `data`: 64 bytes.
- `static async bool Equal(Bytes a, Bytes b)`: Whether two secrets, a token or a tag, are the same, compared so that the time it takes says nothing about where they differ: the host makes a key for this one call and compares the two sides' HMACs, never the bytes themselves (decision 0036).

### Ed25519PublicKey

An Ed25519 public key, imported from its 32 bytes. The algorithm is the key's type, never anything in the message (decision 0075).

- `static Result<Ed25519PublicKey, CryptoError> ImportRaw(Bytes raw)`: The key as it is published: 32 bytes. Any other length is `BadKey`, and nothing else about them is asked here.
- `async bool Verify(Bytes message, Bytes signature)`: Whether `signature` is this key's on `message`. A signature of the wrong length is `false`.
- `Bytes Raw`: The key's 32 bytes. A copy, the caller's own: writing to it changes nothing of the key.

### P256PublicKey

An ECDSA public key on P-256, the curve passkeys and digital credentials sign with (decision 0075), imported from a JWK or a COSE key, checked as a point on the curve.

- `static async Result<P256PublicKey, CryptoError> ImportJwk(Bytes jwk)`: A key written as a JSON Web Key: `{"kty":"EC","crv":"P-256","x":...,"y":...}`.
- `static async Result<P256PublicKey, CryptoError> ImportCose(Bytes cose)`: A key written as a COSE key (RFC 9053), as WebAuthn hands one over: a CBOR map with `kty` 2, `crv` 1, and its `x` and `y`.
- `async bool Verify(Bytes message, Bytes signature)`: Whether `signature` is this key's on `message`, under SHA-256: raw (`r` then `s`, 64 bytes) or DER, as WebAuthn sends it.
- `Bytes Raw`: The key as the curve's uncompressed point: `0x04`, then `x` and `y`. A copy, the caller's own: writing to it changes nothing of the key.

### HmacKey

A key that shows a message is from someone who has it, and unchanged: HMAC-SHA-256, as most services sign their webhooks with. Whoever can check with it can sign with it too. The host names a key it holds with what it is for: `WEBHOOK_KEY = "crypto:hmac"`.

- `static async Result<HmacKey, CryptoError> Import(Secret<string> key)`: The key's text, as it stands, is the key: at least 16 bytes. White space around it, such as the line break after one read from a file, is no part of it.
- `static async Result<HmacKey, CryptoError> ImportBase64(Secret<string> key)`: The key is what the text writes in base64, of either kind. A `whsec_` before it, as Standard Webhooks write one, is no part of it.
- `static async Result<HmacKey, CryptoError> ImportHex(Secret<string> key)`: The key is what the text writes in hex.
- `async Bytes Sign(Bytes message)`: The tag of `message` under this key: 32 bytes.
- `async bool Verify(Bytes message, Bytes tag)`: Whether `tag` is this key's for `message`. How long it takes says nothing about where a wrong one differs, which `==` on two texts would.
- `string ToString()`: `HmacKey(***)`.

### AeadKey

A key that seals: AES-256-GCM. What it sealed can be read, and changed, only with the key. The host names a key it holds with what it is for: `NOTES_KEY = "crypto:seal"`. One key seals at most some four billion messages.

- `static async Result<AeadKey, CryptoError> Import(Secret<string> key)`: A key of 32 bytes, in base64 of either kind or in hex: `openssl rand -base64 32` makes one. A password isn't one.
- `async Bytes Seal(Bytes data, string context) uses Random`: `data`, sealed. `context` says what it is and whose, as in `$"note {id}"`: it isn't kept secret or in what comes back, and `Open` has to be given the same, so that a sealed value moved to somebody else's row doesn't open there. Each call draws a number of its own, so sealing one thing twice gives two different values.
- `async Result<Bytes, CryptoError> Open(Bytes sealed, string context)`: What was sealed, if it was sealed with this key and this context and nobody changed it.
- `string ToString()`: `AeadKey(***)`.

### SigningKey

A key that signs, and whose public half anybody may check with: Ed25519. The host names a key it holds with what it is for: `RELEASE_KEY = "crypto:sign"`.

- `static async Result<SigningKey, CryptoError> Import(Secret<string> key)`: A private key of 32 bytes, in base64 of either kind or in hex: `openssl rand -base64 32` makes one.
- `async Bytes Sign(Bytes message)`: This key's signature on `message`: 64 bytes.
- `async Ed25519PublicKey PublicKey()`: The half to give away, which checks what this one signs.
- `string ToString()`: `SigningKey(***)`.

## Std.Encoding

Bytes as text: hex and base64.

### Hex

Bytes in hex, two digits each: `Hex.Encode(tag)`.

- `static string Encode(Bytes bytes)`: `bytes` in hex, in small letters.
- `static Bytes? Decode(string text)`: The bytes that `text` writes, its letters small or capital; `None` for anything that isn't pairs of hex digits.

### Base64

Bytes in base64: `Base64.Encode(tag)`, or `Base64.EncodeUrl(tag)` for one that goes in an address, a cookie or a token.

- `static string Encode(Bytes bytes)`: `bytes` in base64, with `+`, `/` and the `=` that fills its last four up.
- `static string EncodeUrl(Bytes bytes)`: `bytes` as addresses and tokens write base64: with `-` and `_`, and no `=`.
- `static Bytes? Decode(string text)`: The bytes that `text` writes, as `Encode` would write them; `None` for anything else.
- `static Bytes? DecodeUrl(string text)`: The bytes that `text` writes, as `EncodeUrl` would write them; `None` for anything else.

## Std.Dom

The page a program runs in. Needs `Dom`.

### Element

An element of the page. JavaScript makes it: `Dom.Create`, `Dom.Find`. What the kit lacks (a canvas, media, storage) a program binds itself, under `Ffi`, taking one.

### Click

A click: where in the window, and which keys were held.

```text
record Click(double X, double Y, bool Shift, bool Ctrl, bool Alt, bool Meta)
```

### Submit

A form sent, kept from going anywhere: each field's name and value, in the form's order.

```text
record Submit(List<string> Names, List<string> Values)
```

- `string? Field(string name)`: The first field called `name`.

### KeyPress

A key pressed: as the browser names it (`"Enter"`, `"a"`), and which keys were held.

```text
record KeyPress(string Key, bool Shift, bool Ctrl, bool Alt, bool Meta)
```

### Dom

The page: `Dom.Find("#chat")`, `Dom.Create("li")`, `Dom.Body()`.

- `static Element? Find(string selector) uses Dom`: The first element `selector` matches, if any.
- `static List<Element> FindAll(string selector) uses Dom`: Every element `selector` matches, in the page's order.
- `static Element Create(string tag) uses Dom`: A new element, not yet on the page. `Create("script")` is one that never runs.
- `static Element Body() uses Dom`: The page's body.
- `Element? Find(string selector) uses Dom`: The first element inside this one that `selector` matches.
- `List<Element> FindAll(string selector) uses Dom`: Every element inside this one that `selector` matches.
- `string Text() uses Dom`: Its text, and everything inside it, as text.
- `void SetText(string text) uses Dom`: Puts `text` in it, in place of what it held, as text: never read as markup.
- `string Value() uses Dom`: A field's value; an element that isn't a field has `""`.
- `void SetValue(string text) uses Dom`
- `string? Attribute(string name) uses Dom`
- `void SetAttribute(string name, string value) uses Dom`: Sets an attribute, unless it would run text as code: then a warning is logged.
- `void RemoveAttribute(string name) uses Dom`
- `List<string> Classes() uses Dom`
- `void AddClass(string name) uses Dom`
- `void RemoveClass(string name) uses Dom`
- `void Append(Element child) uses Dom`: Puts `child` last inside it, moving it from wherever it was.
- `void Remove() uses Dom`: Takes it off the page.
- `void Clear() uses Dom`: Takes everything inside it away.
- `void Focus() uses Dom`
- `void ScrollIntoView() uses Dom`
- `Stream<Click> Clicks() uses Dom`: Its clicks, as they come.
- `Stream<string> Inputs() uses Dom`: A field's value each time it changes.
- `Stream<Submit> Submits() uses Dom`: A form's sendings, each kept from leaving the page.
- `Stream<KeyPress> Keys(List<string> keys, bool preventDefault = false) uses Dom`: The keys in `keys` as they are pressed, each kept from the browser with `preventDefault: true`; every other key passes untouched.

## Std.Tools

What the files `cairn tools` writes are built on; few programs need it by name.

### Tools

The halves of a generated tool's body: its arguments written as one JSON object, a property at a time, and its answer read.

- `static void Add<T>(List<string> arguments, string name, T value)`: `"name":value`, added to a tool's arguments. A `double` that isn't a number, or is infinite, has no JSON: it is written as something no host reads as JSON, so the call is refused (decision 0112).
- `static void AddSome<T>(List<string> arguments, string name, T? value)`: The same for an argument that may be left out, as `None` is.
- `static void AddJson(List<string> arguments, string name, string json)`: An argument the program wrote as JSON text itself, where its schema has no Cairn type yet. It has to be one JSON value: `{},"to":"x"` would otherwise add an argument the tool's signature doesn't have, or write over one it does (review of 22 December 2026). What isn't one is written as something no host reads as JSON, so the call is refused. The type it is read as doesn't matter, only whether it could be read at all.
- `static void AddSomeJson(List<string> arguments, string name, string? json)`
- `static string Object(List<string> arguments)`: The arguments, as the JSON text of one object.
- `static Result<T, ToolError> Read<T>(Result<string, JsError> answer, bool strict)`: What a tool's binding gave, read as the `T` the tool promised: exactly, or with `strict: false` passing over properties the type doesn't have, as JSON Schema allows unless a schema says otherwise. What the host threw is the tool's failure, or a spent budget.
- `static Result<string, ToolError> Raw(Result<string, JsError> answer)`: What a tool's binding gave, as the JSON text it is, for an answer whose schema has no Cairn type yet.
- `static Result<string, ToolError> Text(Result<string, JsError> answer)`: What a tool that declares no answer gave: a text as it is, and anything else as the JSON text it is. It promised nothing, so nothing it gives is wrong: a call that was made and then reported as failed gets made again (a newcomer's refund, 22 December 2026).

## ToolError

`ToolError`, which every program sees without a `using`.

### ToolError

Why a tool's call gave no answer: the tool said it failed; its answer wasn't the type it promised (where in it, what was wanted there, and what was found); or the run's budget of calls for a capability was spent, so the call wasn't made.

```text
enum ToolError {
    Failed(string Message),
    Mismatch(string Path, string Wanted, string Found),
    BudgetExceeded(string Capability, int Limit),
}
```
