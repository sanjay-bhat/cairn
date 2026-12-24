# 0116: What the checker can't follow may keep state, and a server bounds what it holds

- Status: accepted (v0); it completes [0072](0072-the-tool-is-the-boundary.md)'s rule that a tool and a handler keep no state
- Date: 2026-12-24

## Context

An independent review before v0.1.0 found that one caller's text could reach the next. The rule against it (C0295) followed calls by name, so it lost sight of a list held by a lambda in a top-level `let`, and of a class behind an interface. It also found that `cairn mcp` read a `cairn.toml` that was a link out of its folder and quoted it to the agent; that one response header could end a Node server; that any header not on a list switched off the check on `POST`s from other sites; and that requests sent halfway were held without a limit.

## Decision

1. **A handler or a tool may not reach, from outside itself, a value the checker can't follow to what it is**: a function another function made, an interface's value whose own type can change, a type parameter's. It is C0295, and the message says "may keep state". A `let` given a function's name, or a lambda that holds nothing that can change, is followed and allowed.
2. **A `POST` from another site is refused by what the browser says of it**, `Sec-Fetch-Site`, or an `Origin` that isn't the request's host, when it has no `Content-Type` or a form's. Which other headers it has no longer matters there.
3. **A server holds at most 64 MiB of bodies still arriving**, and gives a request two minutes to arrive. The host can change both (`serve.bodies`, `serve.arrive`).
4. **A file read for an agent is the file inside the folder.** The manifest, the locks and the tests are held to what `src` was.
5. **The compiler's work on one name doesn't grow with how many there are**, and a declaration too wide for WebAssembly is an ordinary error with the number in it.

## Why

- **Silence was the worst answer.** A rule that promises isolation and misses a case is trusted in that case too. Where the checker can't see, it now says so, and the way out is to pass the value in or make it inside the handler.
- **A list of known headers is always behind.** The browser says where a request came from, and that needs no list.

## Consequences

- `Http.Serve(Make())`, and a handler that arrives as a parameter, are refused although some of them keep nothing. None of the project's examples or starters does this. The rule can be loosened later without breaking a program; tightening it after v0.1.0 couldn't be done.
- Slow callers can still use up the 64 MiB between them. A server open to strangers needs a proxy in front that reads whole bodies.
- Deno and Bun don't let a host limit how long headers take.
