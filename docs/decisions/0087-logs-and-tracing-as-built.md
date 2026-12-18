# 0087: Logs and tracing, milestone 7's second part

- Status: accepted (v0); it settles what decisions [0073](0073-logging.md) and [0075](0075-crash-trails-receipts-and-checked-proofs.md) left open for milestone 7, amends 0073's `traceparent` going out, and builds [0072](0072-serving-state-and-caches.md)'s `--emit wire`
- Date: 2026-12-18

## Context

Decision [0086](0086-milestone-7-scope-and-order.md) put logs and tracing second in milestone 7: `Log.With`, request ids and trace context with `traceparent` going out, the panic's record, `[log] release`, `--emit logs`, the crash trail and `--emit wire`. Decision 0073 settled most of what they are. Four things it didn't settle, or settled before anything was built against a host:

- how `Log.With` names its attributes;
- whether a server takes a `traceparent` that arrives with a request;
- where a request going out sends one;
- what a release build does with `Log.Debug` when `cairn.toml` says nothing.

Research O ([the wedge](../research/2026-12-17-wedge.md)) arrived while this was being designed. It suggested this part could wait behind code mode. The maintainer chose to finish it first (18 December 2026): a server that can't be traced is hard to run, and replay rests on the same context.

## Options

Each question had a recommended answer and an alternative, put to the maintainer on 17 December 2026:

- **`Log.With`'s names.** As a message's holes are named (`Log.With(order.Id, customerId)` gives `order.id` and `customer_id`). Or named arguments, each key the writer's choice.
- **A `traceparent` arriving.** Taken when it is valid, as W3C Trace Context and OpenTelemetry do by default and 0073 said. Or ignored unless the host says a proxy it trusts stands in front.
- **A `traceparent` going out.** Only to hosts the host lists, none by default. Or to every request but a model provider's, as 0073 said and OpenTelemetry does.
- **`Log.Debug` in a release build.** Kept unless `[log] release` says otherwise. Or left out unless it says `"debug"`.

## Decision

The maintainer chose the recommended answer to each.

1. **`Log.With(order.Id, customerId)` names its attributes as holes are named.** Each argument is a name or a chain of members (C0297), and its attribute is named by 0073's rule. It is a statement of a function's own body, never inside a block or a loop (C0300), so it runs at most once a call and its attributes are plainly the function's. They are on every record written until the function returns, by any way out (`return`, `?`, the end of the body, a cancelled task unwinding), in that function and in all it calls. A task started meanwhile is given a copy when it starts. A record's own attribute wins over a `Log.With` one of the same name, and a later `Log.With` over an earlier. The attributes go in the module's `cairn.logs` section like an event's, so they cross as an index and values.
2. **Every served request has a trace.** `Http.Serve` takes the trace id and the caller's span from a valid incoming `traceparent` (version `00`, lowercase hex, ids not all zeros; anything else is ignored whole) or draws 128 random bits, and draws a span id of 64 bits for the request. Every record its tasks write, and the request's own line, carry `trace_id` and `span_id`; the line also carries the caller's span as `parent_span_id` when there was one. `http.request.id` stays the server's own, in every case: a client can choose its trace id (it can tie its requests into another trace, which confuses logs and exposes nothing), never its request id. The incoming sampled flag is kept for Phase 5's export and decides nothing now.
3. **A request going out sends `traceparent` only to a host the host names**, in `CAIRN_TRACE_TO` (`api.internal.example` for one host, `*.internal.example` for those under it, commas between). With none named, nothing is sent: a third party sees no trace id, and a model provider is left out without a rule of its own. This amends decision 0073 item 3. A request made outside any trace starts one, for the root it is in, the first time it sends one. Only `traceparent` is sent (no `tracestate`, no baggage). Each hop of a redirect is held to the list again, so a listed host that redirects elsewhere doesn't pass the trace on. A program that sets `traceparent` itself has chosen to, and the host adds none.
4. **A panic is one `FATAL` record**, through the program's log, with `error.kind` `Panic`, `error.message`, `error.stack` (the Cairn frames, `file:line:column` each), the trail as `cairn.crumbs`, and the trace when there is one. A served request's panic writes it in place of milestone 6's `http.request.panic` record. On a terminal the panic's own report is what a person reads, so there it is not drawn a second time; the trail is drawn under the report.
5. **The crash trail** (0075 item 4). The host keeps a ring for each root: a request, a test, the entry file's statements, a call the host makes into the program. A task's crumbs go to its root's ring. Every `Log` call leaves a crumb, written or not (its level and template, and the record's `seq` when written), and so does every request out (its method, its host, its status or how it failed, and its duration). A crumb holds nothing else: no value, path, query or header. It is carried by the `FATAL` record and by the line of a request answered with a 5xx; a failed test's report gets it with `cairn test`'s next change. `[log] crumbs = 50` is the length, `0` turns it off, and 1,000 is the most.
6. **`[log] release`** in `cairn.toml` is `"debug"`, `"info"`, `"warn"` or `"error"`. Without it a release build keeps every call, and `CAIRN_LOG=debug` can still turn `Debug` on in production. With it, `cairn build --release` leaves out the calls below that level: no event, no crumb, nothing evaluated.
7. **`cairn check --emit logs`** prints the program's events as JSON lines: level, template, attributes and their types, logger, file and line, and each `Log.With` with its attributes. The Action posts its diff beside the capability diff, so a pull request that changes what a program logs says so.
8. **`cairn check --emit wire`** prints what crosses the program's edge, each with the chains of calls that reach it from the entry: requests out (`Http`'s functions, with the type a response is read as), what a server takes and answers (`Http.Serve`, with each type read from a request and written into a response), and every `extern` (its module, name, parameters and result). The Action posts its diff too. A `Secret<T>` that would leave is refused from Phase 5, tools and model replies join in Phase 6.

## Why

- **One naming rule.** `Log.With` named as holes are means a model learns one rule, and no key is ever made up while running, so no input can set `trace_id`.
- **The request id stays the server's.** Taking a trace from the caller is what makes traces join up across services, and it is the standard's default. Keeping the request id separate means nothing a client sends changes the id a 500's body points support at.
- **Nothing goes out unasked.** A run is granted nothing unless the host says so (decision 0063). Sending trace ids to every third party by default would be the one thing the host didn't choose.
- **Kept by default** because a level that is off already costs one call, and a build that silently drops a level can't be debugged in production without rebuilding.
- **The trail holds names and numbers only**, as 0075 decided, so it needs no scrubbing and every crumb a program can leave is known when it is built.

## Consequences

- Chapter 7's logs section says what is built. `docs/errors.md` gains C0300.
- The loader keeps a context for each task: its root (trace, span, trail) and its `Log.With` attributes. It reads the running task from the module's own `cairn.task` global, so no call into the host changes shape.
- `docs/deploying.md` names `CAIRN_TRACE_TO`.
- The Action's comment gains two sections.

## Open

- A failed test's report carrying the trail.
- Spans of their own for requests out, and their export, with Phase 5's exporters.

## After the review

Milestone 7's independent review (18 December 2026) reproduced thirteen faults in this part. What changed, each held by a test (`tests/host/log-context.*`, `tests/host/serve-context.*`):

- **A function lent to JavaScript runs under its lender's task.** Called after its binding's first run, it had run under whichever task ran last: in a server, another request's trace id and `Log.With` values. The loader now puts the lender's task globals back for the length of each such call.
- **A panic is reported once, as the task that panicked.** One in a task's first run wrote no record, since whoever started the task had already marked the program over. One in a task an earlier request left running was written with the trace and request id of whichever request was in flight; it now carries its own, and the request that only lost its instance is answered `500` with `error.kind` `InstanceLost`. A served panic outside any request is one `FATAL` record, not two bare errors.
- **The task that calls `Http.Serve` keeps its own context.** A request's trace sits over it while that request is answered and comes off after; what the task wrote with `Log.With` before serving is on every request's records, and still its own afterwards.
- **A call the host makes is a root of its own,** a checked call that isn't `async` included; `[log] crumbs` holds in a program with no `Log` call; `Log.With` is one of a constructor's statements and ends with it; a value cut inside `Log.With` marks its records.
- **Nothing the loader writes for a record reaches a prototype's setter:** `Log.With` values, crumbs, `trace_id`, `span_id` and `seq` are defined, or put into arrays that own their items.
- **`seq` is counted once a process,** so a crumb's names one record in a server of several instances.
- **The trail is under a panic's report wherever no record of it was written,** and a served panic drawn on a terminal shows its frames and its trail under its line.

Left: a failed test's report carrying the trail, as above.

## After the second review

A second reviewer found the first fixes held for a panic that unwinds into a synchronous call and not for one that arrives through a promise. Now:

- **A panic is reported as the task it came from** whoever learns of it: a rejected binding, a task's or a stream producer's failure, and a call's own end each hand over the task they know, and only a panic that has just unwound into a synchronous call is read from the module's own task. A trap is turned into one panic, kept, so its trail is under its report.
- **A request that loses its instance is answered first,** so a log that throws can't leave it waiting, and the panic's record is written even while the server is stopping.
- **Every key a record is built with is defined,** `error`, `logger`, `code` and `cairn` too, and the lists a record is written from are built by index: a setter on a prototype had seen an error's value, and one had turned a panic into a `TypeError` with no record. Lists the loader keeps are copied by index, never by a method a script could replace.
- **A host call made from inside the program** (a log sink or an output hook calling back in) puts the running task's globals back after it: the task had gone on as nobody.

Each is in `tests/host/log-context.*` or `tests/host/serve-context.*`, written from the reviewer's own reproductions. Left: a lent function's call now costs a four-item array, read once, even for a binding that never calls it late; not measured.
