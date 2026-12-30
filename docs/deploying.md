# Deploying a Cairn service

What `cairn run` does for you on your laptop, a deployment has to do for itself. This page
is the list: what you ship, how you start it, and the one flag that is easy to leave out
and costs memory when you do ([decision 0079](decisions/0079-the-servers-bars-by-host.md)).

Everything here is about a program that serves with `Http.Serve`
([decision 0078](decisions/0078-http-requests-and-serving.md), [spec chapter 7](../spec/07-runtime.md)).
A program that only computes needs the same build and the same flag, and none of the rest.

## 1. What you ship

```
cairn build --release service.crn
```

`cairn` here is the native command, from [a release](https://github.com/sanjay-bhat/cairn/releases):
`--release` makes the smallest file, and npm's package doesn't have it. With the package,
`npx --no-install cairn build service.crn` writes the same two files, larger and just as good
to deploy.

That writes two files beside each other, and both go in the image:

| File | What it is |
|---|---|
| `service.wasm` | the program |
| `service.mjs` | the loader: the JavaScript that gives the program its capabilities, listens, and writes its log records |

Nothing else. There is no runtime package to install and no `node_modules`; the loader is
written fresh by each build and imports only what the host itself has. The benchmark's
service is 133 KB of the two together, next to whichever JavaScript engine you run it on.

## 2. What the machine needs

| Host | Version |
|---|---|
| Node | 24.20 or later for a program that waits (`async`, `await`, `Http.Serve`), or that has a database: it is the first 24 with JavaScript Promise Integration on. Node 22 runs a program that doesn't wait and refuses one that does at start, with exit code 2 |
| Deno | CI runs 2.9.6; reported to have what a program that waits needs from 2.4 |
| Bun | CI runs 1.4.5 |
| Cloudflare Workers and other edge workers | the worker imports the `.wasm` itself and hands it to `instantiate` as `module`; it calls `serve.handle(request)` and the loader listens for nothing |

The hosts CI actually runs each release on are in [spec chapter 7](../spec/07-runtime.md#hosts);
a host is promised only when CI runs a program on it.

## 3. How you start it

```
node --max-semi-space-size=8 service.mjs --grant Serve,Net,Clock --listen 127.0.0.1:8080
```

- **`--grant`** is the whole permission system at run time. The program declares what it
  uses and the loader refuses to start unless the command grants it
  ([decision 0063](decisions/0063-what-a-run-is-granted.md)). Grant what it asks for and
  nothing more; `cairn why <Capability>` says what code can reach a capability, before you
  grant it. More than one `--grant` is fine, as is `--grant Net,Clock`.
- **`--listen`** is where it listens. `CAIRN_LISTEN` says the same thing, and `PORT` alone
  sets the port; with none of them it is `127.0.0.1:8080`. `--listen stdio` is for an agent
  that starts the program itself for its tools
  ([chapter 5](../spec/05-ai.md#your-tools-for-other-agents)): no port is opened.
- **`CAIRN_HOSTS`** lists the names a proxy in front sends as `Host`
  (`CAIRN_HOSTS=app.example.com,api.example.com`). The server answers only to this
  machine's own names at its own port (`127.0.0.1:8080`, `localhost:8080`, `[::1]:8080`,
  anything under `.localhost`) and to the names listed here; any other `Host` gets `421`.
  That stops a web page whose name was pointed at your machine from talking to the server
  as if it were its own (DNS rebinding). If your proxy rewrites `Host` to the address it
  forwards to, you need nothing here.
- **`--database`** is the file of a program that uses [a database](database.md), such as
  `--database data/shop.db`, inside the folder it is started in (or `--project`'s). The
  loader refuses to start on one that is behind the program's migrations: stop the old
  version, run `cairn db migrate --apply`, and start the new one. One statement may run for
  10 seconds; `--database-seconds 30` says otherwise, as `seconds` in `cairn.toml` does for
  `cairn run`. The database is asked from up to four small processes the loader starts, 50 to
  60 MB each, so a service's limits on processes and memory have to leave room for them. Under
  Node's `--permission` they need `--allow-child-process --allow-worker`. In a container, mount
  the database's folder and not only its file: what was saved last is in a file beside it,
  `shop.db-wal`, until the service stops, and whoever uses the database, if only to read, has
  to be able to write in that folder.
- **`--max-semi-space-size=8`** is the one below.

## 4. The flag that is easy to leave out

`cairn run` starts Node with `--max-semi-space-size=8`, and `node service.mjs` does not.
Pass it yourself.

V8 sizes its young generation by how much memory the machine has, not by what the program
needs, and a server that allocates steadily fills whatever it is given before anything is
collected. The benchmark's service held 197 MB uncapped and 101 MB with the cap, at no cost
in time ([bench/serve](../bench/serve/README.md)). At the benchmark's load the cap no longer
decides the peak (81 MB either way, measured 14 December 2026) because the service now
allocates far less, but under a heavier one it does, and it has never cost anything.

The number is the launcher's own, `YOUNG_HALF_MB` in `crates/cairn/src/main.rs`, so a build
of Cairn and this page can't drift apart by more than a release. If you set a size yourself
in `NODE_OPTIONS`, `cairn run` leaves it alone and so should you.

## 5. Logs

Every request gets one record, as a line of JSON on stderr, with its method, path, status,
duration and request id ([decision 0073](decisions/0073-logging.md)). Collect
stderr and you have the access log; there is nothing to configure.

- `CAIRN_LOG=debug`, `warn` or `off` changes the level, and `CAIRN_LOG=info,Acme.Billing=debug`
  changes it per namespace.
- `CAIRN_LOG_STREAM=stdout` sends the records to stdout instead.
- A panic's message, its stack and any Cairn name stay in the log, under the request's id,
  as one `FATAL` record with the trail of what led to it (`cairn.crumbs`: the request's log
  calls, and its calls of models, tools, the database, files and addresses, names and
  numbers only). The `500` carries the id and nothing
  else, in `X-Request-Id` and in its body.
- Every record of a request carries `trace_id` and `span_id`
  ([decision 0087](decisions/0087-logs-and-tracing-as-built.md)). A proxy or a service that
  sends `traceparent` joins its trace; otherwise each request starts its own.
- Requests your service makes send `traceparent` only to the hosts you list:
  `CAIRN_TRACE_TO=billing.internal.example,*.svc.cluster.local`. List only your own
  services. With nothing listed, no trace id leaves the machine.
- `[log] crumbs = 50` in `cairn.toml` sets the trail's length (`0` turns it off), and
  `[log] release = "info"` leaves `Log.Debug` out of `cairn build --release`.

**What a run did, and what it cost,** is another file, which you ask for:

```bash
node app.mjs --grant "Db,Llm,Agent" --trace calls.jsonl
```

It gets a line for each call of a model, a tool, the database, an address or a file, as it
ends, with the `trace_id` of the request it was for ([chapter 7](../spec/07-runtime.md#what-a-run-did),
[decision 0133](decisions/0133-traces-and-costs.md)). Put each model's `price` in `cairn.toml`,
or in `--model`, and a line says what a question cost. Nothing anybody asked, was answered
or saved is in it. Still, it says what your service did and when, and which hosts it asked,
so keep it where you keep the logs, one file for each program that runs. It can't be in a
folder the program is granted, and don't move it into one either. The file grows until you
move it away, and a moved file is only let go of at a restart. A server that runs for months
is better off handing the lines to what you have already:
`instantiate({ trace: (line) => ... })`.

What did each model cost, by its name in your project, and how many of its calls have a cost
nobody knows?

```bash
jq -s 'map(select(.llm)) | group_by(.llm) | map({(.[0].llm): {cost: (map(.cost // 0) | add), unknown: (map(select(.cost == null)) | length)}}) | add' calls.jsonl
```

That is all the file has. For one day, write `select(.llm and (.at | startswith("2026-12-28")))`
in place of `select(.llm)`: the times are in UTC.

**What it may spend on a model** is `calls` and `tokens` under `[llm.<name>]`: 50 and 200,000
unless you say, for as long as the server runs. After that, every request that asks the model
fails until you start the server again. So give a server a budget by the day
([decision 0140](decisions/0140-a-budget-by-the-day.md)):

```toml
calls = 1000
tokens = 2000000
every = "day"
```

A day ends at midnight, UTC, and then all of it is there again. Your program is told when it
is spent, as `ModelError.BudgetExceeded`, so it can say something kinder than `500`. The count is the
server's own: one that is started again begins a new budget, two copies have one each, and
one visitor can use up everybody's. So set a limit in your provider's dashboard too: it is
the one that nothing here can get round.

## 6. Stopping

Send `SIGINT` or `SIGTERM`. The server stops taking connections and answers anything not
yet begun (a request waiting for an instance, one whose body was still arriving, one on a
connection kept open) with `503` and `Retry-After: 1`. Each request in flight is let
finish, and a streamed answer runs on, for up to 10 seconds ([decision
0084](decisions/0084-a-stop-lets-requests-finish.md)); whatever is still running then is
cut off, an answer not yet given becoming a `503`. Then the program's `Http.Serve`
returns and the rest of your program runs, every request logged. `serve.drain` in the
host's configuration changes the 10 seconds, in milliseconds.

Under `cairn run`, the signal can go to `cairn` alone, which is what `docker stop` and
Kubernetes do to the process they started: it hands the signal on to the program and
exits as the program did. Started as `node service.mjs`, the program gets the signal
itself. Set your orchestrator's grace period above the drain: Docker's 10 seconds is the
same as it, so give `docker stop` a `--time` of 15 or more; Kubernetes' 30 is plenty.

**A handler stuck in a loop never hears a stop**, because it holds the program's one thread.
`cairn run` ends such a program ten seconds after the stop, or a second after a second one,
and says so ([decision 0107](decisions/0107-a-stop-and-a-pin-are-kept.md)). Started as
`node service.mjs`, it is ended by your orchestrator when the grace period is over. Until
then no other request is answered either, so give the service a health check that restarts
it: nothing in this release limits how long one request may compute.

## 7. Behind something that terminates TLS

The loader refuses to listen on anything but this machine's own address
([decision 0072](decisions/0072-serving-state-and-caches.md)): there is no way yet to tell
it that TLS or a layer that authenticates stands in front, so `--listen 0.0.0.0:8080` is an
error at start, by design. Deploy it behind a proxy, an ingress or a sidecar on the same
machine and point that at `127.0.0.1`.

In a container that means the proxy and the service share a network namespace — the same
pod, or the same `docker run` network. A service alone in a container with nothing in front
of it is not something this release can do.

## 8. What a request is held to

Before your handler runs, and before the caller is known: a body over 1 MiB is a `413`, more
than 100 headers a `431`, a body sent as text that isn't UTF-8 a `400`, JSON nested past 32 levels an
`Err`, and a `POST` a page on another site sent, or could have sent unasked, a `403`. A panic ends
only its own request and the instance it happened in, which the pool replaces.

The pool and the queue behind it are 256 and 256 by default, measured
([bench/serve](../bench/serve/README.md)): a request that finds every instance busy waits in
the queue, and one that finds the queue full too is answered `503` with `Retry-After: 1` at
once rather than waiting.

The bodies still arriving hold at most 64 MiB between them, and one that finds no room is a
`503` as well. A request has two minutes to arrive in. `serve.bodies` (bytes) and
`serve.arrive` (milliseconds) in the host's configuration change these. They bound what slow
callers can hold; they don't keep such callers from taking all the room there is. If
strangers can reach the service, put a proxy in front that reads a whole body before it
passes the request on (nginx does unless told not to) and limits how many each caller may
send.

## 9. Streamed answers

A handler that returns `Response.Events(...)`, `Response.Lines(...)` or `Response.Stream(...)`
([decision 0083](decisions/0083-streamed-answers.md)) holds its instance until the stream is
over, so the pool's size (256 by default) is also how many streams can be in flight at
once. A reader that takes nothing for 30 seconds is given up on (`serve.stall` in the
host's configuration, in milliseconds). For server-sent events the host already sends
`X-Accel-Buffering: no`, which nginx needs before it passes a stream on as it comes, and a
comment line after 15 quiet seconds (`serve.quiet`), so a proxy with an idle timeout of a
minute or so keeps the connection. A proxy that compresses has to flush each piece; one
that buffers whole responses has to be told not to for `text/event-stream`. The request's
log record is written when the stream ends, and says how it ended.

## 10. Not built in this release

- Serving on an address off this machine (section 7).
- Forms, and anti-forgery tokens for them: a request's body is read as JSON, as text or as bytes, and never as a form.
- Streamed request bodies. (Bodies of bytes are built, a request's body text or bytes by its `Content-Type`, [decision 0082](decisions/0082-bodies-of-bytes.md); and so are streamed answers, section 9.)
- Reusing a connection after a call of yours was cancelled.

## 11. What to expect of it

Measured on one laptop, under a known load, against the same service written in TypeScript
and in Rust: [bench/serve/README.md](../bench/serve/README.md). The short version as of
14 December 2026 is that the slowest 1% of requests is 1.22× the TypeScript service's, and
peak memory 1.25× its, against bars of 1.25× and no more
([decision 0080](decisions/0080-the-typescript-the-bar-is-against.md)). Where each number
comes from, and what has not been measured at all, is on that page.
