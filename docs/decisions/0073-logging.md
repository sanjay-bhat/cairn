# 0073: Logging, and logs that meet the standard

- Status: accepted (v0)
- Date: 2026-12-08

## Context

The maintainer asked for logging, Datadog included, that is very easy to set up and use, with logs of the best industry standard. An independent research agent studied it, and its report is kept as handed back, as research report [I](../research/2026-12-08-logging.md).

Cairn has printing and nothing else: no levels, no stderr, no context, and the Phase 3 readiness score gave its observability level 1, "printing only". Phase 5 plans OpenTelemetry spans for every capability call (decision 0045, item 7), but logs are designed nowhere. Two of the report's findings were checked against the compiler the day it came back, and held: a value containing a newline, printed with `Console.Print($"login failed for {user}")`, wrote a second, forged line; and U+2028 inside a printed record was written raw.

The report found no single standard for a log line, but a standard data model (OpenTelemetry's, marked stable), a standard export (OTLP), standard attribute names (OpenTelemetry's semantic conventions, which the Elastic Common Schema is merging into), and the names Datadog, the OpenTelemetry Collector and Elastic read from a JSON line with no setup.

## Decision

Chosen by the project's owner: everything, as recommended.

### The record

A Cairn log record is an OpenTelemetry log record. Exported, it is sent as OTLP; written to a stream, it is one JSON line:

```json
{"timestamp":"2026-12-08T10:15:30.123Z","level":"INFO","message":"charging A-1042 for 1250","event":"charging {order.id} for {cents}","service":"acme-billing","env":"prod","version":"0.3.0","logger":{"name":"Acme.Billing"},"trace_id":"4bf92f3577b34da6a3ce929d0e0e4736","span_id":"00f067aa0ba902b7","order":{"id":"A-1042"},"cents":1250,"code":{"file":{"path":"src/billing/charge.crn"},"line":{"number":12}},"seq":41}
```

`timestamp` is RFC 3339 in UTC to the millisecond; `level` is `DEBUG`, `INFO`, `WARN`, `ERROR`, or `FATAL` for the host's panic record; `event` is the template; `service`, `env` and `version` are Datadog's unified service tags, from the package's name and version and the host's environment; `trace_id` and `span_id` are W3C Trace Context's lowercase hex; attribute names follow OpenTelemetry's conventions where one exists, an error as `error.kind`, `error.message` and `error.stack`; `seq` orders records that share a millisecond.

### Milestones 6 and 7

1. **`Log`, one structured logger, whose message is a template the compiler checks** (I-1). `Log.Debug`, `Info`, `Warn` and `Error`, in the prelude as `Console` is, using nothing as `Console` uses nothing. The message is a literal or a `$"..."` written at the call; the compiler splits it into a fixed template and named, typed attributes, each hole a name or a chain of members (`{order.Id}` becomes `order.id`). A string made while running, or a hole that is not a name, is an error with a fix. `error:` takes any value. `Log.With(...)` adds attributes to every record until the function returns. The compiler writes a table of the program's log events into a `cairn.logs` section, so a record crosses as an index and its values.
2. **Right by default on every host, with nothing to configure** (I-2): drawn for a person on a terminal, JSON lines on stderr otherwise (`CAIRN_LOG_STREAM=stdout` where a platform wants it), `console.debug`, `info`, `warn` or `error` with an object in browsers and workerd, kept with each test in `cairn test`, and `instantiate({ log })` for a host that embeds the program. That Datadog's Agent takes a JSON line's `level` over the status it gives stderr is tested against a real Agent before the documentation promises Datadog.
3. **Context follows the task tree** (I-3): `Http.Serve` gives each request a trace id, from a valid incoming `traceparent` or 128 random bits, and every record of the request's tasks carries it; `Http` requests going out send `traceparent`, except to a model provider; `Log.With`'s attributes are copied to a task when it starts and removed when the function returns, so nothing bound in one request reaches another's records.
4. **Logs that can't be forged or turned into an attack** (I-4): nothing in a logged value is ever read for directives; JSON lines escape U+0000–U+001F, U+007F–U+009F, U+2028 and U+2029, and the terminal shows them escaped; attribute keys come from the compiler, never from a value, so input can't set `level` or `trace_id`. Printing's escapes (decision 0015) gain the C1 controls, U+2028 and U+2029 in milestone 6; `Console.Print` itself stays raw, as a command's output.
5. **Logging never blocks, never fails the program, and isn't lost silently** (I-7): a log call is never awaited; exporters read from a bounded queue that drops `DEBUG`, then `INFO`, counts what it drops and says so once a minute; the queue is flushed at the end of a run, on a panic, and on SIGTERM; a panic is one `FATAL` record with the Cairn frames in `error.stack`.
6. **Cheap when off, bounded when on** (I-8): a disabled level evaluates nothing; `[log] release = "info"` leaves `Debug` out of release builds; each event is rate-limited by default, with `WARN` and above never sampled; values are cut at set limits and marked; `CAIRN_LOG=info,Acme.Billing=debug` sets levels per namespace.
7. **One canonical line per request and per run, written by the host** (I-9): method, path, status and duration with `Http.Serve`; calls by capability, tokens, cost and budget left from Phases 5 and 6; written even when the handler panics or is cancelled.
8. **`cairn check --emit logs`** (I-10): the table of log events, with `[Personal]` and `Secret` flags from Phase 5, and its diff in the pull-request summary.
9. **Logs where coding agents and tests look** (I-13): `cairn mcp`'s `run` and `test` return records beside output; `Assert.Logged`, matched by template, in Phase 7 with expect tests; a lint in Phase 8's strict profile for `Console.Print` reachable from a handler.

### Phase 5

10. **Secrets can't be logged; personal data is marked once, on its type** (I-5): a `Secret<T>` hole is a compile error, and a `Secret` inside a logged record is `***`; `[Personal]` on a type or a field makes every log record, span and trace write it as the host's policy says, `drop` (the default), `mask` or `hash` (a keyed hash the host holds), set in `[log] personal`; decision 0068's scrub covers logs; the host writes no prompt, reply or tool-result text into its own records unless its configuration asks.
11. **One switch to Datadog or OTLP, owned by the host** (I-6): `[log] export = "datadog"`, `"otlp"` or `"stderr"` (the default), overridden by `CAIRN_LOG_EXPORT`. The loader reads `DD_API_KEY`, `DD_SITE` and `DD_ENV`, or `OTEL_EXPORTER_OTLP_ENDPOINT` and `OTEL_EXPORTER_OTLP_HEADERS`, from its own environment; the program declares nothing, holds no key and can't choose the destination. A missing key refuses the start. Each exporter is a file beside the loader, imported only when configured. A browser takes a client token, never an API key. Through Datadog's Agent reading the JSON lines, it works from milestone 6.
12. **Replay-aware logs** (I-11): records from code a resume replays aren't written again; `cairn replay` exports nothing unless asked. Durable runs in Phase 7.
13. **An audit stream only the host writes, hash-chained** (I-12): grants refused, budgets exceeded, approvals asked and answered, modules loaded, a capability first used.

Decision 0045's spans use OpenTelemetry's GenAI conventions from v1.37 (`gen_ai.provider.name`, `gen_ai.request.model`, `gen_ai.usage.input_tokens`), with the version Cairn writes pinned.

What the report advised against is not adopted: `uses Log`, appenders or formatters written in Cairn, lookups and format directives, more than four levels, a Datadog-specific API or tracer, log files and rotation in the program, pattern-scanning every record, taint on every string, sampling whole requests by default, a metrics API in v0.1, changing levels through an endpoint, a mutable global context map, OTLP's JSON on stdout, and a decimal `dd.trace_id`.

## Why

- **Logging is the first thing a service needs in production**, and a server that can't log can't be run: it belongs with `Http.Serve`, and decision 0064's benchmark measures a server that logs.
- **The template rule makes what a model naturally writes, `$"..."`, the thing that produces correct structured logs**, and the two mistakes it can make each come with a fix.
- **The host owns the destination and the key**, as it owns the port and the provider keys (decision 0046), so logs can't be pointed at an attacker's server and a program without `Net` still ships its logs.
- **Log4Shell was code running on a log record.** Nothing in Cairn's log path runs code, so that class can't happen.

## Consequences

- `docs/stdlib.md` lists `Log` in the prelude, planned for milestone 6. Chapter 7 gains a section on logs.
- Decision 0015's escapes widen; decision 0045's item 7 pins its conventions; decision 0068's scrub covers logs. Research rows I-1 to I-13 are adopted.
- The roadmap gains these items in their phases.

## Open

- The exact limits (value sizes, rates, queue size), set when built.
- Whether stderr or stdout is the default stream, settled by the test against Datadog's Agent.
