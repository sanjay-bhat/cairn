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

## Added the same day, before v0.1.0

A second reviewer attacked the candidate and got one caller's data to the next twice more: through a static method an `extend` adds, and through a type of another file that the entry file extends. The rule knew the ways one piece of code can run another as a list, and the list was short.

1. **Every call and every mention of a declaration goes through one place that records it**, by where it is declared and not by its name, and a project's files are joined before the rule is asked. A declaration that is mentioned and that nothing followed counts as state, so a way nobody thought of is refused, where it used to pass.
2. **What the compiler built is held against what the checker said it does**, for every program of the corpus and every one the fuzzer makes. The check that lost sight of a call can't be the one that vouches for it.
3. **What never changes may be read**, although its type could change: a list, map, set or deque written out in a top-level `let` that the file only indexes, loops over or asks; an answer made once; an object whose fields only its own constructor sets. This is there for honest programs, and refuses whenever it isn't sure. Its first version went by a method's name, and was tricked by an `extend` that called a method `PeekFront` and added to the list in it.
4. **A type of the library's that a program extends with a member that keeps state** makes every handler of the program refused, the ones that don't use it included: the library's values reach a handler without their type being written.
