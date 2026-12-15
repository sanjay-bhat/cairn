# Research H: what Redis and Memcached teach Cairn

- Date: 2026-12-08
- By: an independent research agent, read-only, asked by the maintainer
- Asked: what should Cairn learn from Redis's and Memcached's design ideas and their security history?
- Status of each proposal: [README.md](README.md)

This is the agent's report as it was handed back, unedited. It is a model's output: its sources were found by the agent and are marked by it as read, seen in search results, or from memory. One of its findings was checked against the compiler the day it came back, and held: a function with no `uses` that keeps answers in a top-level `Map`, called as `Answer("hi", "alice")` and then `Answer("hi", "bob")`, gave Bob the answer written for Alice, and `cairn check` found nothing.

---

# Research H: what Redis and Memcached teach Cairn
- Date: 2026-12-08
- By: an independent research agent, read-only, asked by the maintainer
- Asked: what should Cairn learn from Redis's and Memcached's design ideas and their security history?

## What I read in the repository

I read these in full:
- `AGENTS.md` and the spec's README;
- spec chapters 2, 3, 5, 6, 7 and 8;
- the decisions index, and decisions 0007, 0016, 0032, 0043, 0044, 0045, 0046, 0048, 0054, 0063, 0064, 0065, 0067 and 0068;
- `docs/research/README.md`, report F (Python and AI agents) and `docs/stdlib.md`.

I also read the relevant parts of:
- decisions 0047 and 0059 (cancellation);
- report A (caching, tenants, embeddings) and report D (handlers that share nothing, jobs);
- `docs/phase-4.md` (milestone 6 status) and the Phase 4–8 text of `docs/roadmap.html`;
- `codegen/list_fns.rs` (the sort).

I wrote small Cairn programs only in my scratch folder and ran them with `target/debug/cairn`. I changed nothing in the repository. I put nothing about the project in any web search or URL.

## Source key

- [read]: I opened the page and read it.
- [search]: I saw it only in search-result summaries.
- [memory]: from my own memory, not checked.
- Claims about Cairn cite the file or decision. Claims marked "judgement" are mine.

## The short version

- **Two hazards are close to code being written now.**
  - A cancelled call on a pooled connection is how ChatGPT showed users each other's data in 2023. Cairn makes cancellation easy everywhere, and nothing says what an adapter does with a half-finished request (proposal 1).
  - A function with no `uses` can keep a cache in a top-level value. I tested it: a request handler that captures nothing still served Bob the answer written for Alice. This goes round decision 0067's "handler shares nothing" rule, and it breaks 0048's statement that such a function is pure (proposal 2).
- **The main design gap is that Cairn has no place for state that outlives a request, except `Db`.** A `Kv` capability, held by the host as `Db` is, with these properties:
  - typed keys the host encodes;
  - lifetimes as `Duration`s;
  - entries recorded in traces;
  - stampede control built in;
  - a test store and simulated faults.

  Together these cover most of what Redis and Memcached teach (proposals 3–5, 13).
- **For AI workloads:**
  - A reused model answer must keep its provenance and trust tag. Otherwise a cache launders fetched text and hides calls from shadow replay (proposal 6).
  - A tool that writes is never memoised (proposal 7).
- **The security history mostly confirms choices Cairn has already made**, in many cases more strictly than Redis or Memcached:
  - deny-by-default grants;
  - the host holding credentials;
  - keyed hashing;
  - no deserialisation that names code;
  - decoding limits.

  What is new is about `Http.Serve`:
  - listening on loopback by default;
  - limits that apply before the caller is known;
  - `no-store` by default for responses that read identity (proposals 8 and 9).

## Ranked proposals, strongest first

| # | Proposal | Where | Phase |
|---|---|---|---|
| 1 | A cancelled call never leaves its connection to the next caller | loader adapters, sim tests | rule now; Phase 5 with `Std.Db`; Phase 7 fault |
| 2 | The checker finds functions that keep state across calls | checker, `Http.Serve` | M6 |
| 3 | `Std.Kv`: a store the host holds, as it holds the database | standard library, host | 5 |
| 4 | Keys and values that can't collide, be forged or run | `Std.Kv`, host | 5 |
| 5 | `GetOrAdd`: one fill per key, stale on error, no cached errors | `Std.Kv` | 5 (6 at latest) |
| 6 | Reused model answers keep provenance, tag and tenant | `Std.Ai`, trace format | 6 (trace field in 5) |
| 7 | Only tools that read are memoised; embeddings cached by model and tenant | `Std.Ai`, checker | 6 |
| 8 | Serving listens on loopback by default, with limits before identity | `Http.Serve`, `cairn serve --mcp` | M6, 6 |
| 9 | Responses are `no-store` unless declared public; `Vary` from what was read | `Http.Serve`, framework | M6, framework |
| 10 | Rates in budgets; idempotent endpoints in the framework | grants, framework | 5, framework |
| 11 | Queues acknowledge when a durable job finishes | framework, host binding | after v0.1 |
| 12 | No lock API; leases only with fencing tokens | `Std.Kv`, framework | 5, framework |
| 13 | `Kv` calls in a loop warn; adapters batch | checker, adapters | 5 |

### 1. A cancelled call never leaves its connection to the next caller

**The weakness**
- On 20 March 2023 ChatGPT users saw other users' chat titles. Payment details may have been exposed for 1.2% of the Plus subscribers active in a nine-hour window ([OpenAI](https://openai.com/index/march-20-chatgpt-outage/), [read]).
- The cause was redis-py's asyncio client with Redis Cluster:
  - A request cancelled at the wrong moment left its pooled connection "corrupted".
  - The next, unrelated request read the leftover reply.
  - Sometimes that reply had the expected type, so it passed as valid.
  - A server change made cancellations spike, which made the bug common.
- One of OpenAI's fixes was to check that data returned from the cache matches the requesting user.
- The CVE describes it as redis-py before 4.5.3 that "leaves a connection open after canceling an async Redis command at an inopportune time" ([CVE-2023-28858, OSV](https://osv.dev/vulnerability/CVE-2023-28858), [read]).
- The general shape (judgement): any protocol that matches replies to requests by their order (RESP, Memcached's text protocol, Postgres's wire protocol), combined with cancellation that abandons a request already written.

**The gap in Cairn**
- Cancellation is everywhere by design:
  - `Task.Race` cancels the losers, and `Task.All` cancels the rest on the first `Err` (decision 0059).
  - `WithTimeout` comes with `Std.Time`.
  - Stopping `Http.Serve` cancels the requests in flight (decision 0046).
- Decision 0047 says every standard-library binding "passes cancellation to the host, so a request or a model call is aborted there".
  - For `fetch` that is safe: each request is its own stream.
  - For a pooled client the host hands over, "aborted there" is exactly what redis-py did. Decision 0048 says `Std.Db`'s Postgres client comes from the host application, and a cache client would too.
- Nothing in 0043, 0047 or 0048 says what an adapter does with a connection whose request was sent but whose reply hasn't arrived.

**In Cairn (the loader's adapters, chapter 7; `cairn test --sim`)**
- **The rule.** Once a request is written, cancelling the Cairn task never returns its connection to a pool until the reply has been read and thrown away.
  - If the reply doesn't arrive within the adapter's limit, the connection is closed.
  - The Cairn side still unwinds at once, as 0047 says. Only the host side waits.
- **Replies are checked.** Where the protocol carries request ids, the adapter checks each reply against its request. A mismatch closes the connection and is an error, never a value.
- **A value from a shared store says whose it is** (OpenAI's own fix). The adapter checks this on read; proposal 4 does the same for keys.
- **A simulation fault tests it.** It cancels each binding call at every point (before writing, after writing, halfway through the reply), then makes an unrelated call on the same pool, which must get its own answer.
  - Run it against each client the adapters wrap. The bug was in the client, not the server.

```cairn
// Two replicas race; the loser's query is already on the wire.
// Its reply must be read and dropped by the host, never handed to the next query.
let rows = await Task.Race([Recent(primary, id), Recent(replica, id)]);
```

**Cost, phase, the line**
- Cost: small in the adapters, plus one simulation fault and a test for each adapter.
- Phase: write the rule now, as an amendment to 0047/0048's sentence; build it with `Std.Db` in Phase 5 and with any cache binding; the simulation fault comes with `--sim` in Phase 7.
- The line: "your product can safely run". This bug comes from the feature Cairn makes easiest, and it shows one customer another customer's data.

### 2. The checker finds functions that keep state across calls

**The weakness**
- A cache is state that outlives a request. Laravel Octane and FrankenPHP document the leaks this causes (report D, item 1).
- An in-process "answer cache" keyed by the prompt alone gives one user another user's answer. Redis's own security model makes the same point: whatever mediates shared state must decide whose it is ([Redis security](https://redis.io/docs/latest/operate/oss_and_stack/management/security/), [read]).

**What I ran**
- **`serve.crn`.** A stand-in for `Http.Serve` calls a borrowed handler once per request.
  - The handler, `r => Answer(r.Body, r.User)`, captures nothing.
  - `Answer` has no `uses`. It keeps a top-level `Map` of answers, keyed by the prompt.
  - `cairn check` reported no errors.
  - `cairn run`: Bob received `(model answer written for alice)`.
- **`memo.crn`.** `Remember("bob", "hi")`, a function with no `uses`, returned `bob sees: alice's secret`. The same function with the same arguments gives a different result depending on earlier calls.

**The gap in Cairn**
- **The handler rule only looks at captures.** As adopted in 0067, item 3: a handler "may not assign to a captured `var` or capture a value it changes". A call to a function that changes top-level state goes round it.
- **The purity statement is wrong for these functions.** Chapter 3 and 0048 say that a function given no function that uses something "is pure: the same arguments give the same result, which is what replay and durable runs lean on". An entry-file function that reads or writes a top-level `var`, or a top-level value of a type that can change, is not. Three planned features rely on that statement:
  - **Resuming a `[Durable]` function.** A fresh instance starts with an empty global cache, so the resumed run can take a path the trace never saw: a hit in the original run becomes a model call on resume.
  - **The roadmap's "comptime light"** (after v0.1). Working out `Remember(...)` while compiling gives a wrong answer.
  - **The handler rule** above.
- Outside the entry file, top-level `let`s are constants (decision 0039), so the gap is in the entry file only. A server of one file is all entry file.

**In Cairn (checker, milestone 6, with `Http.Serve`)**
- **The checker works out, beside `uses`, whether a function keeps state.** A function keeps state if it does any of these:
  - writes a top-level `var`;
  - changes or reads a top-level value whose type can change (a class, `List`, `Map`, `Set`, `Deque` or `Buffer`);
  - calls a function that keeps state.

  It is read from the call graph, as `uses` is, and carried on the interface.
- **What refuses it:**
  - a handler given to `Http.Serve` that keeps state is an error (this extends report D's item 1 from captures to calls);
  - `[Durable]` functions, `[Tool]` functions and compile-time evaluation refuse it too.
- **What stays legal:** entry-file statements may still change top-level values. Example 11 does this, and it stays legal.
- **The spec changes:** chapter 3's sentence becomes "... and reaches no top-level value that changes, it is pure."

```text
error: the handler given to `Http.Serve` calls `Answer`, which changes `answers`, a top-level value that outlives the request
  help: keep it in the host's store (`uses Kv.Write`), keyed by whom it is for
```

**Cost, phase, the line**
- Cost: small to medium. It is a walk like `uses.rs`'s over the call graph the checker already has, plus one error code and a corpus program for each route (a capture, a call, a call of a call).
- Phase: milestone 6, with report D's item 1, before any program serves.
- The line: "safely run". The global answer cache is the first thing a model writes when asked to make a service cheaper (judgement).

### 3. `Std.Kv`: a store the host holds, as it holds the database

**The idea**
- **Operations.** Redis and Memcached are mostly used as caches: get and set with a lifetime, add only if absent (`SET NX`, Memcached's `add`), increment, and compare-and-set.
  - Memcached does compare-and-set with `gets`/`cas`: "store this data but only if no one else has updated since I last fetched it" ([protocol.txt](https://raw.githubusercontent.com/memcached/memcached/master/doc/protocol.txt), [read]).
  - Redis does it with `WATCH`, and since 8.4 with `SET ... IFEQ` ([transactions](https://redis.io/docs/latest/develop/using-commands/transactions/), [read]).
  - Deno KV does it with versionstamps ([Deno KV](https://docs.deno.com/deploy/kv/transactions/), [read]).
- **Memory limits.** By default Redis has no memory limit on 64-bit systems. Under `noeviction` it refuses writes when full. LRU and LFU are approximated by sampling ([eviction](https://redis.io/docs/latest/develop/reference/eviction/), [read]).
- **Backends differ.** Cloudflare's KV is eventually consistent: a write "may take up to 60 seconds or more" to be seen elsewhere, and KV is "not ideal" for atomic operations ([Workers KV](https://developers.cloudflare.com/kv/concepts/how-kv-works/), [read]).
- **Lifetimes are a trap when they are bare numbers.**
  - Memcached reads an expiry over 30 days as a Unix timestamp ([protocol.txt](https://raw.githubusercontent.com/memcached/memcached/master/doc/protocol.txt), [read]).
  - Redis's own rate-limiter pattern warns that an `INCR` whose `EXPIRE` is lost leaks the key until it is seen again ([INCR](https://redis.io/docs/latest/commands/incr/), [read]).

**The gap in Cairn**
- **Nowhere to put state that outlives a request, except `Db`.** Report D said such state goes through "`Db`, or a later cache". No later cache is planned in any phase.
- **The list of capabilities is closed.** `uses Kv` is C0262, and the error lists the 13 that exist (my test). Without a store, programs will:
  - reach for an npm Redis client through `extern`, which has the whole host's power (report F, item 10); or
  - keep a global map (proposal 2).
- **The obvious name is taken.** `Cache` is chapter 5's `cache: Cache.Hour` for provider prompt caches, so this proposal uses `Kv`.

**Is a cache a capability? Yes, when it outlives a call or is shared.**
- Its reads are inputs, like `Clock`, so replay must record them.
- Its writes reach other requests.
- A `Map` local to one call is not a capability. Proposal 2 lets the checker tell the two apart.

**In Cairn (standard library and host, Phase 5)**
- **The capability.** `Kv`, with `Kv.Read` and `Kv.Write` as `Db` has them.
  - `Kv.Open()` hands over the project's store.
  - The host chooses the backend: memory bounded per instance, Redis or Valkey, Workers KV or Deno KV.
  - The host holds the address and the credential. The program names neither (0043's rule).
- **Keys and values.**
  - A key is a value of a record, tuple or enum type (proposal 4 says why not a bare string).
  - A value is a schema type (chapter 5).
- **Every write takes `ttl: Duration`** (`Std.Time`, report C item 2), set atomically with the value.
  - There is no write without one. Data that must last belongs in `Db`.
  - A grant can cap the lifetime.
- **Members follow decision 0041:**
  - `Get` gives a `Result<Entry<T>?, KvError>`, where an `Entry` has `Value` and `Version`.
  - `Add` (only if absent) gives a `bool`.
  - `Increment(by:, ttl:)` gives a `long`.
  - `Replace(..., ifVersion:)` gives a `bool`.
  - Also `Set` and `Remove`.
- **What a backend can't do is refused at start.** The module lists the `Kv` features it uses beside `cairn.needs`. A host whose backend has no atomic operations (Workers KV) refuses a program that uses `Add`, `Increment` or `Replace`, with the reason, as 0046 refuses a missing feature.
- **Memory.** The memory backend has a cap and an eviction policy, set in the host's grant, not in code. A read is a question: a program must work when every read misses.
- **Recorded.** A read's result goes in the trace, so replay and a durable resume see the same hit or miss. A write is recorded as sent.
- **Tests.**
  - `cairn test` gives each test a fresh empty store, as it gives a fresh database. Tests then get five stand-ins, not decision 0063's four.
  - Lifetimes follow the test's clock, so a test of expiry is exact.
  - `cairn test --sim` adds four faults: every read misses; entries evicted at random; reads stale by up to their lifetime; store unreachable. A test whose answer changes when every read misses is using the cache as storage, and the report names it. Only a language whose every effect passes through the host can check that.

```cairn
using Std.Kv;
using Std.Time;

record CallsKey(string Caller, long Minute);

/// At most 60 calls a minute for each caller.
async Result<bool, KvError> Allow(Kv kv, string caller, long minute) uses Kv.Write {
    let n = await kv.Increment(CallsKey(caller, minute), by: 1, ttl: Duration.Minutes(2))?;
    return Ok(n <= 60);
}
```

(A sketch: the names are settled in the design round.)

**Cost, phase, the line**
- Cost: medium.
  - What it adds: a namespace, a capability, adapters over clients the host hands over (as for Postgres in 0048), a test stand-in and trace entries.
  - Nothing is added to the compiler beyond the names. It changes `docs/stdlib.md` through a decision record.
- Phase: 5, with `Db`, grants and traces.
- The line: both halves. The model writes the obvious thing (a typed cache), and the host keeps the credential, the scope, the memory and the record.

### 4. Keys and values that can't collide, be forged or run

**The weakness**
- **Injection into text protocols.**
  - Memcached keys may not hold white space or control characters, and are limited to 250 characters ([protocol.txt](https://raw.githubusercontent.com/memcached/memcached/master/doc/protocol.txt), [read]).
  - Black Hat 2014's "Memcached injections" found client wrappers that filtered `0x0a` and `0x20` but not `0x0d` or `0x00`. This allowed writing arbitrary keys ([paper](https://www.blackhat.com/docs/us-14/materials/us-14-Novikov-The-New-Page-Of-Injections-Book-Memcached-Injections-WP.pdf), [search]).
  - Redis's protocol is length-prefixed and binary-safe, "so injection is impossible under normal circumstances using a normal client library" ([Redis security](https://redis.io/docs/latest/operate/oss_and_stack/management/security/), [read]).
  - Redis before 3.2.7 accepted HTTP sent to its port ("Cross Protocol Scripting"). It was fixed by refusing lines with `POST` and `Host:` ([CVE-2016-10517, OSV](https://osv.dev/vulnerability/CVE-2016-10517), [read]).
- **Values that run code.**
  - GitHub Enterprise was taken over by a chain: an SSRF plus CRLF injection sent raw Memcached commands to `127.0.0.1:11211`, wrote a Ruby `Marshal` object under a key GitHub's search read, and the client deserialised it, running a shell command as root ([Orange Tsai](https://blog.orange.tw/posts/2017-07-how-i-chained-4-vulnerabilities-on/), [read]).
  - Django's cache backends all use pickle. A ticket asking to sign cached data, because write access to Memcached or Redis gives code execution, was closed as wontfix ([#35905](https://code.djangoproject.com/ticket/35905), [read]).
- **Tenants in one keyspace.**
  - Redis's default user is `on nopass ~* &* +@all`.
  - A user limited to `~tenant1:*` can still run `FLUSHALL`, because key patterns don't limit commands that touch the whole keyspace ([ACL](https://redis.io/docs/latest/operate/oss_and_stack/management/security/acl/), [read]).
  - Redis's own rate-limiter example builds keys as `ip+":"+ts` ([INCR](https://redis.io/docs/latest/commands/incr/), [read]).
- **Administration over the data channel.**
  - `CONFIG SET dir` and `dbfilename` made Redis write an SSH key into `authorized_keys` ([antirez](http://antirez.com/news/96), [read]).
  - `SLAVEOF` to a rogue master, then `MODULE LOAD`, compromised at least 1,200 servers (HeadCrab) ([Aqua](https://www.aquasec.com/blog/headcrab-attacks-servers-worldwide-with-novel-state-of-art-redis-malware/), [read]).
  - P2PInfect spread through the Debian Lua escape and through `SLAVEOF` ([Unit 42](https://unit42.paloaltonetworks.com/peer-to-peer-worm-p2pinfect/), [search]).

**The gap in Cairn**
- There is no binding yet.
- The risk is that the binding, when written, wraps a general client (`sendCommand(...)`) and takes keys as strings the program builds.
- My `keys.crn` shows the collision. `"acme:eu" + ":" + "42"` and `"acme" + ":" + "eu:42"` named the same entry. The same data under a record key did not collide.

**In Cairn (`Std.Kv` and the host, Phase 5)**
- **Keys are typed values the host encodes:**
  - the type's full name, a hash of its shape, and each field prefixed with its length;
  - hashed when longer than the backend allows (Memcached's 250).
  - A key is a record, a tuple or an enum, never a bare `string` or number, so two kinds of key can't collide and a key can't be built by joining strings.
- **The tenant is the host's.** The host adds the tenant's prefix from the grant (report A, item L4). The program can't write it, so it can't name another tenant's entries.
- **Each value sits in an envelope** holding its schema's hash, its tenant and its trust tag (decision 0045, item 2).
  - On read, a different schema (the record changed in a deploy) or a different tenant is a miss and a span event, never a wrong value.
  - Optionally, the host seals the envelope with a key only it holds, as report F's item 1 seals traces. A value forged by another program sharing the server is then a miss. It costs one keyed hash per call; Django declined this for speed, but `Kv` calls already wait on the network.
- **What a value may be:**
  - Values are decoded through their schema with decision 0068's limits. Opaque types go through their own `Parse` (report D, item 12).
  - Classes, functions and `Secret<T>` are compile errors as values. A secret is also never a key field: the host derives a keyed hash where one is needed.
- **No raw commands.** The binding has no `Command`, `Eval`, `Keys`, `Flush`, `Config`, replication or module verbs, and no pub/sub across tenants. Anything else is an `extern` that declares `Ffi`.
- **Connections.**
  - The host refuses a non-loopback server without TLS and authentication.
  - Its documentation gives the account to use, for example `~app:* resetchannels -@all +@read +@write -@dangerous -@scripting`.
  - Because the host owns the prefix, it can drop one tenant's entries when asked.

```cairn
record AnswerKey(string Prompt);   // the host adds the type, its shape and the tenant
let hit = await kv.Get<AnswerKey, Answer>(AnswerKey(prompt))?;
```

**Cost, phase, the line**
- Cost: small if designed in. The encoding and the envelope belong to the adapter.
- Phase: 5.
- The line: "safely run". Every incident above came from a key or value the program built or trusted.

### 5. `GetOrAdd`: one fill per key, stale on error, no cached errors

**The idea and the failure modes**
- **The stampede.** An item read 10 times a second that takes 3 seconds to compute is computed 30 times when it expires. XFetch refreshes early with a probability drawn from an exponential distribution, which the authors prove optimal and which needs no tuning ([Vattani et al., VLDB 2015](https://cseweb.ucsd.edu/~avattani/papers/cache_stampede.pdf), [read]).
- **Facebook's leases** ([MIT 6.824 notes on the paper](https://pdos.csail.mit.edu/6.824/notes/l-memcached.txt), [read]; [paper](https://www.usenix.org/conference/nsdi13/scaling-memcache-facebook), [read]: introduction only):
  - Only the first client to miss gets a lease to refill; the others retry shortly or take stale data.
  - A delete cancels the lease, so a stale refill is refused.
  - On a write, the client deletes the key rather than setting it.
  - The notes give a hit rate near 99%, where a 1% drop doubles the database's load.
- **Stale responses.** RFC 5861 defines `stale-while-revalidate` and `stale-if-error` ([RFC 5861](https://www.rfc-editor.org/rfc/rfc5861.html), [read]).
- **The 2010 Facebook outage**, about 2.5 hours ([post-mortem](https://engineering.fb.com/2010/09/23/uncategorized/more-details-on-today-s-outage/), [read]; length [search]):
  - Clients took database errors as invalid values and deleted the cache key.
  - That kept the load up after the cause was fixed: "We had entered a feedback loop that didn't allow the databases to recover".

**The gap in Cairn**
- There is no cache API yet.
- `async` makes the naive version very easy to write: `Get`, a miss, `await` the fill, `Set`. Every concurrent request does all four.

**In Cairn (`Std.Kv`, Phase 5)**
- **`kv.GetOrAdd(key, ttl:, fill)`.** The fill is a borrowed function, so its caller pays for what it uses (0048).
- **One fill at a time.** Within an instance there is one fill per key; other callers await the same task.
  - If the first caller is cancelled, the next one waiting starts the fill again. This keeps 0045's rule that a task doesn't outlive its owner.
- **Across instances, a lease.** Where the backend has `Add`, a short-lived lease decides who fills.
- **Early refresh** by XFetch's rule, drawing from the host's `Random` so that replay is exact.
- **`stale:`** serves the old value while refreshing, and when the fill fails.
- **Errors are never stored.**
  - A fill's `Err` is not cached.
  - `None` is stored only when `missing:` gives it a lifetime of its own (negative caching).
  - After errors the fill backs off; it never deletes and retries in a loop.
- **Invalidation deletes** (`Remove`) rather than setting a new value. This is Facebook's look-aside rule; the documentation says it.

```cairn
async Result<Profile, AppError> Load(Kv kv, Db db, string id) uses Kv.Write, Db.Read {
    return await kv.GetOrAdd(ProfileKey(id), ttl: Duration.Minutes(10), stale: Duration.Hours(1),
        async () => await FindProfile(db, id));
}
```

**Cost, phase, the line**
- Cost: medium, in the adapter, plus simulation tests of a burst of misses.
- Phase: 5, or 6 at the latest.
- The line:
  - "your model writes": one call, where an agent writes five lines with a race in them;
  - "safely run": an outage of the source doesn't become an outage of everything.

### 6. Reused model answers keep their provenance, tag and tenant

**The idea and the weakness**
- **Reuse saves money.** Reusing an exact answer saves whole calls; providers' prompt caches only save a prefix (decision 0054).
- **Caches leak across users through timing.** An audit of language-model APIs found "global cache sharing across users in seven API providers, including OpenAI" ([Gu et al., arXiv 2502.07776](https://arxiv.org/abs/2502.07776), [read]).
- **Providers now isolate by organisation, but a service is one organisation.**
  - OpenAI: "Caches are not shared across organizations" ([prompt caching](https://developers.openai.com/api/docs/guides/prompt-caching), [read]).
  - Anthropic: "Different organizations never share caches" ([prompt caching](https://platform.claude.com/docs/en/build-with-claude/prompt-caching), [read]).
  - A Cairn service with many customers is one organisation.
  - OpenAI's `prompt_cache_key` is described as optional, for separate cache accounting per customer or user ([read]). Whether it isolates caches, its documentation doesn't settle ([search]).
- **A cached answer outlives what it was made from:** its model, its prompt, and the trust of what it read (judgement).

**The gap in Cairn**
- Cairn has `cache:` for providers' prompt caches (0054) and caches tests and evals by hash (report B, item M8). Nothing reuses a whole answer in production.
- Nothing says a stored value keeps its 0045 tag. A program that keeps model output in `Kv` would get back fetched text without its tag, which is what 0054 forbids for compaction's summary.
- **Shadow replay would miss these calls.** `cairn replay --live Llm` would answer such a hit from the recording and never ask the new model. The comparison then silently tests nothing for those calls.

**In Cairn (`Std.Ai`, Phase 6; a trace field in Phase 5)**
- **`reuse: Duration`** on `Llm.Ask`, `Llm.Extract` and `Llm.Embed`.
- **The host computes the key from everything that decides the answer:**
  - the provider and the pinned model version (report A, item S4);
  - the adapter's version;
  - the rendered prompt and `system:`;
  - a hash of the tools' definitions;
  - `T`'s schema hash;
  - every setting;
  - the run's tenant.

  The program can't choose the key, so it can't leave a part out.
- **The store belongs to the `Llm` grant.** The grant can forbid reuse, cap its lifetime, or set its scope: the run, the tenant (the default), or shared.
- **The entry keeps its provenance:** the model, the time, the original call's trace id, its usage, and the tag of the least trusted text in the prompt. A reused answer comes back with that tag.
- **The trace records it.**
  - The trace says "reused from" that call.
  - Usage says `reused: true`, and the call costs nothing against the budget.
  - Phase 7's report per run shows what was saved.
- **Replay sees through reuse.**
  - `cairn replay --live Llm` asks the model again for every reused answer.
  - For model output a program kept in `Kv` itself, the replay report says how many values read from `Kv` came from a model and weren't asked again. The host knows this from the tag.
- **Tenants at the provider.** The adapter passes the run's tenant as the provider's per-user cache key where one exists.
- **Sampled answers.** `reuse:` with a `temperature:` above zero is a warning, since every caller then gets one sample.

```cairn
async Result<Label, ModelError> Classify(string ticket) uses Llm {
    return await Llm.Ask<Label>($"Label this support ticket:\n\n{ticket}",
        model: "fast", temperature: 0.0, reuse: Duration.Days(1));
}
```

**Is provenance needed? Yes.**
- Without the tag, the cache launders fetched text into trusted text.
- Without "reused from", replay and cost reports are wrong.
- Without the tenant, one customer's answer serves another.

**Cost, phase, the line**
- Cost: medium, in the adapters and the trace format.
- Phase: 6, with the field reserved in Phase 5's trace format.
- The line: both halves. It is cheaper to run, and the reuse is visible in the record.

### 7. Only tools that read are memoised; embeddings are cached by model and tenant

**The idea and the weakness**
- **Tools.** Memoising a tool that reads is a cache. Memoising a tool that writes either skips a write the model asked for or makes the model ask again. Memoising is not idempotency (judgement).
- **Embeddings.** A text can be rebuilt from its embedding: about 92% of 32-token inputs were recovered exactly, and full names were recovered from clinical notes ([Morris et al., arXiv 2310.06816](https://arxiv.org/abs/2310.06816), [read]). A cache of embeddings is a cache of the text.

**The gap in Cairn**
- Decision 0045 (item 6) works out each tool's effect from its `uses`. Nothing yet uses that effect for caching.
- Report A's item S17 (`Embedding<"model">`) makes mixing models a type error. A cache keyed without the model would undo it at run time.

**In Cairn (`Std.Ai`, Phase 6)**
- **Memoising tools.**
  - `[Tool(reuse: Duration.Minutes(5))]` is allowed only on a tool whose effect is "reads".
  - On a tool that writes it is a compile error, whose message points to the idempotency key (0045, item 9).
  - A reused result keeps its tag: fetched content stays fetched.
- **Caching embeddings.**
  - `Llm.Embed(text, reuse:)` keys on the model, so a different model is a miss.
  - The value is a `Buffer<float>` (decision 0064's bulk memory).
  - Embeddings get the same tenant scope and lifetime as text.

**Cost, phase, the line**
- Cost: small.
- Phase: 6.
- The line: "safely run". A memoised write is how an agent believes it paid a bill twice, or not at all (judgement).

### 8. Serving listens on loopback by default, with limits that apply before identity

**The weakness**
- **Redis left exposed.**
  - Redis "is designed to be accessed by trusted clients inside trusted environments".
  - Protected mode came in 3.2.0 because "many instances are simply left exposed on the internet" ([Redis security](https://redis.io/docs/latest/operate/oss_and_stack/management/security/), [read]).
  - The example configuration bound to loopback, but the program itself bound every interface, and users deleted the bind line when it got in their way ([antirez](http://antirez.com/news/96), [read]).
- **Memcached, and Memcrashed.**
  - Memcached listened on every interface, with UDP on.
  - About 88,000 servers were open. A 15-byte request brought back 750 kB, about 51,200 times as much ([Cloudflare](https://blog.cloudflare.com/memcrashed-major-amplification-attacks-from-port-11211/), [read]).
  - GitHub took 1.35 Tbps ([GitHub](https://github.blog/news-insights/company-news/ddos-incident-report/), [search]).
  - Memcached 1.5.6 turned UDP off by default ([release notes](https://github.com/memcached/memcached/wiki/ReleaseNotes156), [read]).
  - Cloudflare's advice to protocol designers: a reply no larger than its request ([read]).
- **The same class, in AI tooling.**
  - MCP Inspector's unauthenticated proxy, reachable from a web page through `0.0.0.0`, gave code execution (CVE-2025-49596, [search](https://www.oligo.security/blog/critical-rce-vulnerability-in-anthropic-mcp-inspector-cve-2025-49596)).
  - The MCP specification says servers "MUST validate the `Origin` header" and, run locally, "SHOULD bind only to localhost" ([transports](https://modelcontextprotocol.io/specification/2025-06-18/basic/transports), [read]).
- **Limits before authentication.**
  - Redis allocated memory from lengths an unauthenticated client declared, in the parser `AUTH` itself uses ([CVE-2021-32675](https://osv.dev/vulnerability/CVE-2021-32675), [read]).
  - "An unauthenticated client can cause unlimited growth of output buffers" ([CVE-2025-21605](https://osv.dev/vulnerability/CVE-2025-21605), [read]).

**The gap in Cairn**
- Decision 0046 says the host decides where it listens, and leaves how it is configured open for Phase 5.
- Decision 0068 limits decoding. Nothing yet:
  - bounds what a slow reader of a streamed response makes the server hold;
  - sets limits that apply before the caller is known.

**In Cairn (`Http.Serve` in milestone 6; `cairn serve --mcp` in Phase 6)**
- **Loopback by default.**
  - `cairn run`, `cairn dev` and `cairn serve --mcp` listen on `127.0.0.1` unless `--listen` or the host's configuration names another address.
  - Another address without TLS or a layer that authenticates is refused at start, with the reason.
- **No UDP.** `Serve` is HTTP only. Any later UDP binding replies with no more than it was sent until a handshake.
- **Origin and Host.** `cairn serve --mcp` checks `Origin` and `Host` on every request. This is the same check Redis added against HTTP sent to its port.
- **Limits before the handler.**
  - Body size, header count and decoding depth are checked before the handler runs.
  - The framework's identity step (report D, item 7) comes before the body is decoded, with tighter limits for callers not yet identified.
- **Backpressure.** A streamed response waits for the client to read, and gives up past a cap.

```text
$ cairn run --grant Serve app.crn
serving on http://127.0.0.1:8080 (this machine only; --listen 0.0.0.0:8080 to accept others)
```

**Cost, phase, the line**
- Cost: small.
- Phase: milestone 6, and Phase 6 for `cairn serve --mcp`.
- The line: "safely run". Every one of these servers was safe on loopback.

### 9. Responses are `no-store` unless declared public, and `Vary` comes from what the handler read

**The weakness**
- **Web cache deception.** A dynamic page is stored by a shared cache because its path looks static.
  - ChatGPT's `/api/auth/session` with a `.css` suffix exposed names, emails and access tokens, and the first fix was bypassed ([Security Affairs](https://securityaffairs.com/144184/hacking/chatgpt-account-takeover-bugs.html), [search]).
- **Cache poisoning through unkeyed inputs.** A header like `X-Forwarded-Host`, left out of the cache key but used by the page, poisons it for everyone ([PortSwigger 2018](https://portswigger.net/research/practical-web-cache-poisoning), [read]).
- **Cache-key confusion** ([PortSwigger 2024](https://portswigger.net/research/gotta-cache-em-all), [read]):
  - It comes from delimiters (`;` in Spring, `.` in Rails, `%00`, `%0a`), from encoding and from dot-segments.
  - The defences named are `no-store` and `private` on dynamic responses, and one normalisation shared with the cache.

**The gap in Cairn**
- `Http.Serve` has no rule for caching yet.
- Edge workers, one of Cairn's first hosts, sit behind a CDN cache (judgement).

**In Cairn (`Std.Http`'s `Response`; the router in the framework)**
- **`no-store` by default.** Every response is sent with `Cache-Control: no-store` unless the code says otherwise.
- **Public only when nothing private was read.** `response.Public(maxAge:)` makes a response cacheable. The host refuses it when the handler read `Authorization`, `Cookie` or the framework's identity: an error response in development, a failed test.
- **`Vary` from what was read.** The `Request` value records which headers the handler read, and the host writes `Vary` from them. An input that isn't in the key can't shape a public response.
- **Exact routes.** The router normalises once, then matches exactly. `/me/x.css` is a 404, not `/me`.

```cairn
await Http.Serve(async request => {
    let text = await Greeting(request.Header("Accept-Language"));
    return Response.Text(text).Public(maxAge: Duration.Minutes(5));
    // sent with Vary: Accept-Language, because the handler read it
});
```

**Cost, phase, the line**
- Cost: small to medium.
- Phase: milestone 6 for the default and `Vary`; the framework for routes.
- The line: "safely run".

### 10. Rates in budgets, and idempotent endpoints in the framework

**The idea and the weakness**
- **Rate limits.** Redis's `INCR` patterns limit calls per second. The naive version leaks keys through a race ([INCR](https://redis.io/docs/latest/commands/incr/), [read]).
- **Stripe's idempotency layer** ([idempotent requests](https://docs.stripe.com/api/idempotent_requests), [read]):
  - It keeps the status and body of the first request, including a `500`.
  - Keys are pruned after at least 24 hours.
  - It "compares incoming parameters to those of the original request and errors if they're not the same".
- **Amplification has an AI form** (judgement). Memcrashed turned 15 bytes into 750 kB. In AI the same shape is a small request that starts a large model call.

**The gap in Cairn**
- Budgets cap totals (0016), and `Task.All(max:)` caps concurrency. Nothing caps a rate, or caps each caller of an endpoint.
- Decision 0045's idempotency keys (item 9) are for writes Cairn sends out, not for requests it receives.

**In Cairn**
- **A rate in the budget.** A grant's budget can name a rate as well as a total (calls or tokens per minute). The host keeps one counter per grant, across instances, through its `Kv`.
  - Going over gives `BudgetExceeded` with when to try again.
  - With report A's grants per tenant (item L4), the rate is per caller.
- **Idempotent endpoints in the framework.** `[Idempotent(keep: Duration.Hours(24))]` stores the first response under the caller and the key, with a hash of the request.
  - A different request under the same key is refused.
  - A request whose first copy is still in flight gets a `409`.
  - It is built on `Kv.Add` with a lifetime.
- **One addition to 0045, item 9.** Bind a hash of each write's arguments to its key, so a resumed run that would send different arguments under the same key is an error, not a silent skip.

**Cost, phase, the line**
- Cost: small to medium.
- Phase: 5 (with the budget syntax) and the framework.
- The line: "safely run". It bounds spending per caller, not only per run.

### 11. Queues acknowledge when a durable job finishes

**The idea**
- **Pub/Sub is at-most-once.** If a subscriber can't handle a message, "the message is forever lost". Channels ignore database numbers, so they are scoped by prefix ([pub/sub](https://redis.io/docs/latest/develop/pubsub/), [read]).
- **Streams give at-least-once delivery** ([streams](https://redis.io/docs/latest/develop/data-types/streams/), [read]; read in part):
  - Consumer groups keep a list of pending entries, and each one is acknowledged with `XACK`.
  - A failed consumer's messages stay pending until something claims them, and each delivery is counted.
  - Redis 8.6 adds idempotent processing for at-least-once delivery.

**The gap in Cairn**
- Report D's item 13 makes jobs durable functions with data-only arguments.
- Decision 0048 makes a host stream say what it holds.
- Nothing says when a job's message is acknowledged, or what happens after repeated failures.

**In Cairn (the framework, with a queue binding)**
- A message is acknowledged only when its `[Durable]` job finishes, and is delivered again after a timeout.
- The idempotency key (0045, item 9) includes the message id, so a second delivery doesn't repeat writes.
- After a set number of deliveries, a message goes to a dead-letter list the framework shows.
- A pub/sub binding is a `Stream<T>` whose binding says it drops what arrives while nobody listens. It is never the transport for jobs.

**Cost, phase, the line**
- Cost: framework work.
- Phase: after v0.1.
- The line: "safely run". A job that is lost, or run twice, is a payment that is missed or doubled.

### 12. No lock API; leases only with fencing tokens

**The weakness**
- **Kleppmann's argument.** A client holding a lease can pause (garbage collection, a page fault, the network), lose the lease, and then write. Checking just before writing doesn't help. The fix is a number that grows with each grant, which the storage checks on every write. His advice: "if you need locks for correctness, please don't use Redlock" ([Kleppmann](https://martin.kleppmann.com/2016/02/08/how-to-do-distributed-locking.html), [read]).
- **antirez's reply.** He prefers a large random token used in a check-and-set write, and conceded that the implementations should use monotonic clocks ([antirez](http://antirez.com/news/101), [read]).

**The gap in Cairn**
- Cairn runs on a collected heap, and every `await` is a place to pause. "Check the lease, then write" is exactly the unsafe pattern.
- Nothing offers a lock yet, which is right.

**In Cairn**
- `Std.Kv` has no `Lock`.
- Coordination that must be correct goes through `Db` transactions or `Replace(ifVersion:)`.
- If the framework offers leases (who owns a job), each lease carries a number that only grows, and the protected write checks it in checked SQL (`where fence < {lease.Token}`).
- The documentation calls anything else "for efficiency only".

**Cost, phase, the line**
- Cost: a rule, written into the design.
- Phase: 5 (the `Kv` design) and the framework.
- The line: "your model writes". Models reach for Redlock because it is famous (judgement), and a missing API is the cheapest guard.

### 13. `Kv` calls in a loop warn, and adapters batch

**The idea**
- **Pipelining.** At a round trip of 250 ms, a client that waits for each reply makes at most four requests a second.
- **Batches.** The server queues the replies in memory, so Redis advises batches of about 10,000 ([pipelining](https://redis.io/docs/latest/develop/using-commands/pipelining/), [read]).
- **Real requests are batches.** Facebook's clients fetch 20 to 500 keys per request ([notes](https://pdos.csail.mit.edu/6.824/notes/l-memcached.txt), [read]).

**The gap in Cairn**
- Report D's item 6 warns on a database query inside a loop.
- A `Kv` call inside a loop is the same N+1 pattern.

**In Cairn**
- The warning also covers `Kv` calls in a loop, with a fix to `GetMany` or `SetMany`.
- Adapters send concurrent calls (`Task.All`) together on one connection, in bounded batches.

**Cost, phase, the line**
- Cost: small.
- Phase: 5.
- The line: "your model writes". The fix is mechanical, so an agent can apply it.

## Already covered

- **Keyed hashing** (decision 0046). Redis seeds its hash per process and uses SipHash 1-2, chosen because it "runs at the same speed as Murmurhash2" ([siphash.c](https://raw.githubusercontent.com/redis/redis/unstable/src/siphash.c), [read]). Cairn's SipHash-1-3 with a seed per instance is stricter.
- **Sorting chosen input.** Redis's `SORT` uses a quicksort that isn't randomised, so chosen input makes it quadratic ([read]). Cairn's `Sort` is a merge sort (`list_fns.rs`). Sorted, reversed and equal inputs of 300,000 sorted at once (my test below).
- **No deserialisation that names code** (decision 0068, report D item 12). This answers `Marshal` and pickle in caches; proposal 4 adds the envelope's schema hash.
- **Decoding limits** (0068, item 9). These answer CVE-2021-32675's class of bug on Cairn's own side; proposal 8 adds limits before identity and on output.
- **The host holds credentials and the address** (0043, 0046). This is what a cache client needs; proposals 3 and 4 apply it.
- **Deny-by-default grants** (0063). Redis's default user can do everything, but its new ACL users start with nothing: "This is the best default for safety" ([ACL](https://redis.io/docs/latest/operate/oss_and_stack/management/security/acl/), [read]). Cairn chose the second for every run.
- **An import namespace per capability; the loader reads only options passed to it** (0068, items 1 and 8). CVE-2022-0543 was a Lua sandbox escape that existed only because Debian's packaging of Lua as a shared library populated a `package` variable ([Debian](https://bugs.debian.org/cgi-bin/bugreport.cgi?bug=1005787), [read]). Cairn's loader adds nothing that a grant doesn't name, whoever packages it.
- **A sandbox that is the WebAssembly engine, plus fuel** (report B, item M6). Redis's worst recent bug was in the Lua interpreter itself: CVE-2025-49844, a use-after-free about 13 years old, rated 10.0 ([Wiz via search](https://www.wiz.io/vulnerability-database/cve/cve-2025-49844), [search]). Redis can kill a slow script only if it hasn't written yet ([scripting](https://redis.io/docs/latest/develop/programmability/eval-intro/), [read]). The scripting layer and code mode rely on fuel and grants for this.
- **`uses` and `Db.Read`.** Redis scripts must pass every key they touch as an argument, and declare `no-writes` to run on a read-only replica ([functions](https://redis.io/docs/latest/develop/programmability/functions-intro/), [read]). That is the same idea, trusted at run time where Cairn checks it when compiling.
- **Traces record effects** (0016). Redis moved from replicating scripts to replicating their effects, the default since 5.0 and the only mode since 7.0, because a replicated script had to be deterministic ([read]).
- **Bound parameters** (0043). These follow the same principle as RESP's length-prefixed strings.
- **`Net` kept from private addresses** (report F, item 7). The GitHub Enterprise chain reached `127.0.0.1:11211` through an SSRF.
- **Sealed traces** (report F, item 1). A replication stream from a rogue master is the same shape: a data channel that decides behaviour.
- **Provider prompt caches** (0054). Isolation by organisation is now the providers' own ([read]); proposal 6 handles tenants within one organisation.
- **Already in the standard library:**
  - `Crypto.Equal` compares secrets in constant time;
  - `Std.Random` has only a cryptographic generator, which suits tokens;
  - `Task.All(max:)` caps concurrency.
- **Outbound idempotency keys** (0045, item 9). Stripe's comparison of parameters is the one addition, in proposal 10.

## Not worth adopting

- **`MULTI`/`EXEC`-style queued transactions.** Redis has no rollbacks, and errors after `EXEC` don't stop the other commands ([read]). Cairn has `Db.Transaction` and single-key atomic members.
- **Sending scripts to the store (`EVAL`).** It is code built at run time and sent to a server. Redis calls generated scripts an anti-pattern ([read]), and its Lua engine is where its worst bugs were.
- **Redlock.** It is unsafe for correctness under pauses (proposal 12).
- **A semantic cache in the standard library.**
  - Key-collision attacks hijacked 86% of responses ([CacheAttack, arXiv 2601.23088](https://arxiv.org/abs/2601.23088), [read]).
  - Poisoned hits reached 75% on GPTCache ([NDSS 2026](https://www.ndss-symposium.org/wp-content/uploads/2026-f2812-paper.pdf), [search]).
  - Even verified designs trade hits against a bound on errors ([vCache](https://arxiv.org/abs/2502.03771), [search]).
  - Decision 0045 already keeps retrieval and memory out of the library. A package may offer one; proposal 6's provenance and tags still apply to its hits.
- **Sorted sets, HyperLogLog and Bloom filters as library types.** They are package material, under decision 0007's size budget and 0051's list. `Kv` backends can offer them later if an application needs them.
- **Client-side sharding and consistent hashing in the language.** That is the host's or the managed service's job: a program names no server (Karger et al. 1997, [memory]).
- **Choosing an eviction policy in code.** It belongs in the host's grant.
- **A UDP binding.** The amplification history above is reason enough.
- **Keyspace notifications for invalidation.** They are at-most-once like pub/sub. Facebook invalidated from the database's commit log ([notes](https://pdos.csail.mit.edu/6.824/notes/l-memcached.txt), [read]); if Cairn ever needs that, it belongs to the framework, from `Db`.
- **A cache service run by the project.** Decision 0045 rules out hosted services of Cairn's own.
- **Following a vendor.** Redis's licence changed in 2024, Valkey forked under the Linux Foundation, and Redis 8 added AGPLv3 ([search](https://www.infoq.com/news/2025/05/redis-agpl-license)). `Std.Kv` should target the protocol and be tested against both Redis and Valkey, not one vendor.

## Effect on existing research rows

- **Report D, item 1** (handlers share nothing): a gap found, by test. Proposal 2.
- **Report D, item 6** (query in a loop): extended to `Kv`. Proposal 13.
- **Report C, item 2** (`Std.Time` without bare numbers): Memcached's 30-day rule is fresh evidence for it.
- **Report A, items S17 (embeddings typed by model), L4 (grants per tenant) and S4 (pinned models):** strengthened. Reuse keys need all three.
- **Decision 0045, item 9:** supported by Stripe's practice, with one addition (proposal 10).
- **Report B, item M6** (fuel): confirmed by Redis's slow scripts.
- **Report F, item 1** (sealed traces): extends naturally to `Kv` envelopes (proposal 4).

## Claims tested against the compiler

All of these were run with `target/debug/cairn` (version 0.0.0), with the files in my scratch folder.

| File | Command | What happened |
|---|---|---|
| `keys.crn` | check, run | No errors. String keys `"acme:eu" + ":" + "42"` and `"acme" + ":" + "eu:42"` named one entry: the other tenant got `Some("acme-eu's invoice 42")`. With a `record Key(string Tenant, string Id)`, it got `None`. |
| `memo.crn` | check, run | No errors. A function with no `uses`, writing a top-level class's map, returned `bob sees: alice's secret` for `Remember("bob", "hi")`. The same arguments give different results by history, against 0048's statement that such a function is pure. |
| `serve.crn` | check, run | No errors. A handler capturing nothing called a function that keeps a global answer cache keyed by the prompt. Bob got `(model answer written for alice)`, `hits: 1`. Report D's rule as worded (captures) would not catch it. |
| `cap.crn` | check | `uses Kv` is C0262, "there is no capability `Kv`", listing the 13 that exist. |
| `ttl.crn` | run | A lifetime as a bare `long` is accepted and printed. Nothing says whether it is seconds or milliseconds; `Std.Time` isn't built yet. |
| `sort.crn` | run | Sorted, reversed and all-equal lists of 300,000 `int`s sorted in 0.29 s, compile included. It is a merge sort (`codegen/list_fns.rs`), so Redis's quicksort worst case doesn't apply. |

What I could not test:
- The cancellation hazard (proposal 1): `Std.Db` and any cache binding are not built.
- Everything about `Http.Serve`: it is not built yet (milestone 6 status in `docs/phase-4.md`).
