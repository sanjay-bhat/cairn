# 0084: A stop lets the requests in flight finish

- Status: accepted (v0); it changes what chapter 7 said a server does with a request in flight when it is told to stop, which [0078](0078-http-requests-and-serving.md) had built
- Date: 2026-12-14

## Context

Chapter 7 said, of a server told to stop (an interrupt, `SIGTERM`, `serve.stop()`): "a request in flight gets a `503`, `Http.Serve` returns in each instance, and the statements after it run." The server answered each request in flight with a `503` at once and cancelled the tasks of the instance answering it.

The two halves of that sentence couldn't both hold. Cancelling an instance's tasks cancels the call of its `main`, which is waiting in `Http.Serve`, so in an instance that had a request in flight the statements after `Http.Serve` never ran. Found on 14 December 2026, while writing the guide to deploying a service, which had itself said the opposite of what the server did.

## Options

1. **Let the requests in flight finish, with a limit.** Take no new requests; let those already being answered finish, for up to a time the host sets; cancel what is left after that. Every instance's `Http.Serve` returns, and the statements after it run, in all of them but one whose handler had to be cancelled.
2. **Keep cancelling at once**, and correct the spec to say the statements after `Http.Serve` run only in an instance that had nothing in flight.

## Decision

Chosen by the project's owner: the first.

- **A stop takes no new request.** The listener closes; a request that still reaches the server (on a connection kept open) is answered `503` with `Retry-After: 1`, as before; one waiting in the queue for an instance, which no handler has begun, is answered the same.
- **A request in flight is let finish**: its handler runs to its answer, which goes out as any other, and a streamed answer goes on until its stream ends. Then that instance's `Http.Serve` returns, and the statements after it run.
- **For at most 10 seconds.** What is still in flight then is cut off as before: a `503` for an answer not yet given, a streamed answer cut, and the instance's tasks cancelled. The host's configuration changes the time (`serve.drain`, in milliseconds); the program can't.
- **The server is finished** (`serve.finished`, and the command's exit) when the last request in flight is over, or at the limit.

## Why

- **It is what a stop means everywhere else.** Go's `Server.Shutdown`, Node's `server.close()` and every orchestrator's grace period let what is being answered finish; Docker waits 10 seconds by default and Kubernetes 30, and a server that drops everything at once turns every deploy into a burst of errors for whoever was mid-request.
- **A model's answer is the slow request.** A handler waiting on one for several seconds is the ordinary case for an AI service, and cancelling it at a deploy throws away the tokens already paid for.
- **The limit keeps a stop a stop.** A handler that would never finish, or a stream that never ends, can't hold the process past the time the host allows.

## Consequences

- The loader's `stop` closes the listener and lets each instance with a request in flight finish it, then cuts off what is left at `serve.drain`. `finished` waits for the last.
- Chapter 7 says the new rule, and the deploying guide says it, with the time to set an orchestrator's grace period above.
- Tests: a request in flight at the stop gets its answer and the statements after `Http.Serve` run in its instance; one still in flight at the limit gets a `503`; a streamed answer in flight runs on, or is cut at the limit.

## Open

- **Telling a load balancer before closing** (a readiness check that fails first): with the framework's health checks.
