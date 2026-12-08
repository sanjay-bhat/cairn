# 0072: What GraphQL, Redis and Memcached teach Cairn: serving, state and caches

- Status: accepted (v0)
- Date: 2026-12-08

## Context

The maintainer asked what Cairn should take from GraphQL, and from Redis and Memcached, their design ideas and their security histories. Two independent research agents were sent, and their reports are kept as handed back, as research reports [G](../research/2026-12-08-graphql.md) and [H](../research/2026-12-08-redis-memcached.md), with a row for each proposal in `docs/research/README.md`.

Both found that most of what those systems learned, Cairn already does: no null, tagged enums, schemas from code, keyed hashing, decoding limits, deny-by-default grants, a host that holds credentials, no deserialisation that names code. What they found missing is around serving, which milestone 6 is about to build, and around state that outlives a request. Three findings were checked against the compiler the day the reports came back, and held:

- **A function with no `uses` can keep state.** `Answer(prompt, user)` keeping answers in a top-level `Map` gave Bob the answer written for Alice, and `cairn check` found nothing. Chapter 3 calls such a function pure, and replay, durable runs and decision 0067's "a handler shares nothing" rely on that.
- **The decoder that `Http` would share with `extern` is lenient.** Read into `record Transfer(string To, int Cents, bool? DryRun)`, a misspelt `"dryRun": true` became `DryRun: None`, so a dry run would be a real transfer; and of two `"To"` keys, the last won.
- **One panic ends every request in flight on an instance** (chapter 4), so any promise a handler makes about its input (an index, an `Unwrap`, arithmetic that overflows) is a lever one request can pull on everyone else's.

## Decision

Chosen by the project's owner: everything, as recommended.

### Milestone 6, with `Http.Serve`, before any program serves

1. **The checker finds functions that keep state** (H-2). A function keeps state if it writes a top-level `var`, changes or reads a top-level value whose type can change (a class, `List`, `Map`, `Set`, `Deque` or `Buffer`), or calls one that does. It is worked out from the call graph as `uses` is, and carried on the interface. A handler given to `Http.Serve`, a `[Durable]` function, a `[Tool]` function and compile-time evaluation refuse it; the entry file's own statements may still change top-level values. Chapter 3's sentence on purity says so now.
2. **A request body is JSON sent on purpose, decoded strictly** (G-1). `Http.Serve` refuses, before the handler runs, a write a browser could send from another site without a preflight (`POST`, `PUT`, `PATCH` or `DELETE` with no custom header and no `Content-Type` or a simple one); a program that serves HTML forms opts in, and the framework then requires an anti-forgery token. `request.Json<T>()` takes `application/json` and `+json` only. A property `T` doesn't have is an `Err` naming it and the nearest field, and two equal keys are refused where the decoder can see them. Where Cairn is the client (`Http.Get(...).Json<T>()`, an `extern`'s result), unknown properties stay ignored; one argument switches either. Later, in the framework, a route bound to `GET` or `HEAD` can't reach a function whose effect writes.
3. **A panic ends its own request** (G-2). By default the host gives each request in flight its own instance, from a pool, and a request that panics gets a `500` while the others carry on. Decision 0064's server benchmark measures the memory; sharing an instance is a setting a program's configuration names, never the default. A response never carries a panic's message, a stack, a file name or a Cairn name, in any build; the host logs them under a request id, and the response carries the id. A decoding error sent back names the JSON path and the kind of JSON wanted. Chapter 4 says so now.
4. **Serving listens on this machine by default, with limits before identity** (H-8). `cairn run`, `cairn dev` and `cairn serve --mcp` listen on `127.0.0.1` unless `--listen` or the host's configuration names another address; another address without TLS or a layer that authenticates is refused at start. `Serve` is HTTP only. Body size, header count and decoding depth are checked before the handler, with tighter limits before the caller is identified, and a streamed response waits for its reader and gives up past a cap. `cairn serve --mcp` (Phase 6) checks `Origin` and `Host`.
5. **Responses are `no-store` unless declared public, and `Vary` comes from what was read** (H-9). `response.Public(maxAge:)` is refused when the handler read `Authorization`, `Cookie` or the framework's identity; the host writes `Vary` from the headers the handler read. The framework's router normalises a path once and matches it exactly.
6. **A cancelled call never leaves its connection to the next caller** (H-1), written into chapter 7 now: once a request is written, cancelling its task never returns the connection to a pool until the reply has been read and dropped, or the connection is closed. Replies are checked against their requests where the protocol allows, and a value from a shared store says whose it is. Built with `Std.Db` in Phase 5 and with any cache binding; the simulation fault that cancels at every point comes with `cairn test --sim` in Phase 7.
7. **`Patch<T>`** (G-9), with `Keep`, `Clear` and `Set(T Value)`: coming in, a missing property is `Keep`, `null` is `Clear` and a value is `Set`, and the same going out. Milestone 6 or 7, before `Http`'s decoding is settled. It answers decision 0049's open question without making `T??` cross.
8. **`[Deprecated]` on a record's positional field, a parameter and an enum case** (G-11), carried into JSON Schema's `deprecated`, `.d.ts`'s `@deprecated` and, in Phase 6, a tool's description. It answers decision 0055's open items.
9. **`cairn check --emit wire`** (G-5) prints what crosses the program's edge, in and out, each with the chain of calls that reaches it, and the pull-request Action posts its diff beside the capability diff; a type decoded from a request and used as a `Query<T>` row is marked. With `Http` in milestones 6 and 7; a `Secret<T>` that would leave is a compile error from Phase 5; tools and model replies join in Phase 6.

### Phase 5

10. **`Std.Kv`, a store the host holds as it holds the database** (H-3), with `Kv.Read` and `Kv.Write`, a backend the host chooses (memory with a cap, Redis or Valkey, Workers KV, Deno KV), every write taking `ttl: Duration`, reads recorded in traces, features a backend lacks refused at start, a fresh store for each test, a clock-driven lifetime, and simulated faults (every read misses, eviction, stale reads, the store unreachable).
11. **Keys and values that can't collide, be forged or run** (H-4): a key is a record, tuple or enum the host encodes with its type's name and shape and each field's length, never a string built by joining; the tenant's prefix is the host's; each value sits in an envelope with its schema's hash, tenant and trust tag; classes, functions and `Secret<T>` can't be values; no raw commands.
12. **`kv.GetOrAdd(key, ttl:, fill)`** (H-5): one fill per key within an instance, a lease across instances, early refresh by XFetch's rule from the host's `Random`, `stale:` served while refreshing and when the fill fails, errors never stored, `None` stored only with a lifetime of its own, invalidation by `Remove`.
13. **No lock API; leases only with fencing tokens** (H-12), and **`Kv` calls in a loop warn, with adapters batching** (H-13).
14. **Rates in budgets and idempotent endpoints** (H-10): a grant's budget can name a rate, kept per grant through the host's `Kv`; the framework's `[Idempotent(keep:)]` stores the first response under the caller and the key; decision 0045's item 9 binds a hash of each write's arguments to its key.
15. **Lists that reach a response or a model are bounded** (G-6): an unbounded `select` reached from `Http.Serve` or a `[Tool]` warns; a grant may cap the rows a statement returns; `Page<T>` with a `Cursor` sealed by the host comes with the framework or Phase 6's tools.
16. **N+1 found through `uses`, across files** (G-7): decision 0067's D-6 warning follows calls to functions whose `uses` has `Db.Read`, with an argument from the loop, and names the query at the end of the chain.
17. **The trace format reserves the fields of reuse** (H-6, built in Phase 6).

### Phase 6, with tools, agents and code mode

18. **Code mode prices a model's program before running it** (G-3): the host bounds how often each tool may be called, from `[Tool(maxItems:)]` on what tools return, and refuses before the first call a program that may call a tool that writes more often than its grant allows, or an unknown number of times; the check of a model's program runs under time and memory limits.
19. **The viewer comes from the host, never from the model** (G-4): an `Agent` or `Chat` takes `context:`, which fills a `[Tool]` parameter of that type and is left out of the model's schema; the viewer is `opaque`; ids are opaque types; a tool that takes an opaque id and no context warns; what an interface's method requires holds for every implementation. This adopts A-M1.
20. **A tool's result is projected when compiling** (G-8): `[Tool(fields: [...])]`, checked against the result type.
21. **Reused model answers keep their provenance, tag and tenant** (H-6): `reuse: Duration` on `Llm.Ask`, `Extract` and `Embed`, with a key the host computes from everything that decides the answer, a store that belongs to the `Llm` grant, entries that keep the model, time, original trace id, usage and trust tag, and replay that asks again.
22. **Only tools that read are memoised; embeddings are cached by model and tenant** (H-7).

### Later

23. **A stream that outlives its request checks who may listen** (G-12), with WebSockets and server-sent events, and the framework.
24. **Clients for GraphQL APIs are generated from operations checked against a committed schema** (G-10), with the generated clients after Phase 4, or as a package in Phase 8.
25. **A queue acknowledges a message when its durable job finishes** (H-11), in the framework, after v0.1.

What the reports advised against is not adopted: a GraphQL server, schema language or resolver model in the standard library, fields chosen at run time, an introspection endpoint, hiding a schema as a defence, federation, a semantic cache in the standard library, `MULTI`/`EXEC`, `EVAL`, Redlock, a UDP binding, eviction policies chosen in code, and following one cache vendor.

## Why

- **Items 1 to 6 are holes in what milestone 6 is about to build**, and each answers something that happened at scale: ChatGPT's leak through a cancelled Redis call, cross-site request forgery through GraphQL uploads, a parser crash that took a server down, Redis and Memcached left open to the internet, cache deception. Each is cheap while `Http.Serve` is written and expensive afterwards.
- **A cache is the first thing a model writes when asked to make a service cheaper**, and a global one serves one customer another's answer. `Std.Kv` gives that habit a place where the host keeps the credential, the scope, the memory and the record.
- **Tools and code mode inherit GraphQL's lesson**: when an outsider composes the work, price it before doing it, and never let the outsider say whose data it is.

## Consequences

- Chapter 3's purity rule, chapter 4's panic rule and chapter 7's serving section change now; `docs/stdlib.md` lists `Std.Kv`, `Patch<T>` and `Page<T>` as planned.
- Decision 0045's item 9 gains the argument hash; decision 0049's option inside an option and decision 0055's open items are answered; decision 0067's D-1 and D-6 are widened. Research rows G-1 to G-12, H-1 to H-13, A-M1 are adopted.
- The roadmap gains these items in their phases.

## Open

- The names (`Kv`, `GetOrAdd`, `Public`, `Patch`) and the exact limits, settled in the design rounds that build them.
- Whether the memory of an instance per request in flight is affordable, which decision 0064's benchmark measures.
