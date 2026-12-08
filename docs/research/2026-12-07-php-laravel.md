# Research D: what Cairn can take from PHP and Laravel

- Date: 2026-12-07
- By: an independent research agent, read-only, asked by the maintainer
- Asked: what qualities of PHP and Laravel (the language, its request model, its deployment, its tooling, and the framework's conventions and developer experience) can Cairn adopt, given what Cairn already has and has decided?
- Status of each proposal: [README.md](README.md)

This is the agent's report as it was handed back, unedited except that the path of its scratch folder is left out. It is a model's output: its sources were found by the agent and, where it marks them read, read by the agent alone; anything marked memory or judgement is its own. Its finding that an implementation may rename its interface's parameters was checked against the compiler the day it came back, and held: the same call gave 25 through the interface and 52 on the record.

---

# PHP and Laravel: what Cairn could adopt

## Summary

I read AGENTS.md, the spec (chapters 1, 3, 6, 7 and parts of 2, 4, 5 and 8), the decisions index, decisions 0043, 0044, 0046, 0047, 0063, 0064 and 0065 in full, docs/phase-4.md, the roadmap and docs/research/README.md. I also ran the compiler. My scratch files are in the session's scratchpad. I edited nothing in the repository.

Three of the findings are about Cairn as it is today. Each one was confirmed by running the compiler, and each matches a mistake PHP later had to fix:

1. **Handlers can share changeable state between requests.** This is the bug Laravel Octane's docs warn about. A test program let one "request" read the paths of an earlier one.
2. **An interface's parameter names are not held.** A class can implement an interface with its parameters renamed or swapped, and no error is reported. Since named arguments work on every function, the same call gives different answers depending on how it is made: `Price(cents: 5, qty: 2)` returned 25 through the interface and 52 on the concrete type.
3. **`+` silently turns numbers into text.** `1 + 2 + "x"` is `"3x"`, but `"x" + 1 + 2` is `"x12"`. PHP needed a precedence change in 8.0 for exactly this.

Ranked proposals follow. Each source is marked **[read]** (I opened it) or **[memory]** (I did not).

---

## 1. Handlers that share nothing between requests (Http.Serve design, milestone 6)

**PHP and Laravel.** Under PHP-FPM, every request starts clean and all its memory is freed at the end. Octane, FrankenPHP's worker mode, Swoole and RoadRunner give that up for speed, and their docs then spend pages on what goes wrong:
- Octane's docs say a static array that grows is a memory leak: "Octane keeps your application in memory between requests". [read: laravel.com/docs/12.x/octane]
- They warn that objects built once may hold "a stale version of the container or request on subsequent requests". [read: same page]
- Octane restarts each worker after 500 requests as a safety net (`--max-requests`). [read: same page]
- FrankenPHP says static properties, globals and caches persist, that `$_ENV` carries data from one request to the next, and that workers should restart after `MAX_REQUESTS`. [read: frankenphp.dev/docs/worker/]

**Cairn today.** Nothing stops a handler from capturing a top-level `var` or a class instance and changing it. I ran this as `b.crn`, with a function that calls a borrowed handler once for each "request":
```cairn
var seen: List<string> = [];
ServeAll([Request("/a?user=alice"), Request("/b?user=bob")], r => { seen.Add(r.Path); return $"{seen}"; });
// request 2 printed: ["/a?user=alice", "/b?user=bob"]
```
Bob's request saw Alice's path. Once `Http.Serve` exists, that is a leak between users and a memory leak at the same time.

**Proposal.**
- Make "the handler shares nothing" a compile-time rule for `Http.Serve`, and later for `[Tool]` and jobs.
- A handler may not assign to a captured `var`. It may not capture a value whose type can change: a class, or a `List`, `Map`, `Set` or `Deque` that it changes.
- State that has to outlive a request goes through a capability (`Db`, or a later cache). The fix offered says so.
- Separately, the host can offer to recycle an instance after N requests, or to give each request a fresh instance. A fresh instance would also answer decision 0047's open question, "keeping a panic to one request".

```cairn
uses Serve;
var count = 0;
await Http.Serve(async request => {
    count += 1;    // proposed error: a handler can't change what outlives its request
    return Response.Text($"{count}");
});
```

**What a fresh instance costs (measured on Node 24.20, module compiled once, release builds):**

| Module | Fresh instance per call | One instance reused |
|---|---|---|
| 2 KB | 61 µs | 0.47 µs |
| `apps/films`, 950 KB | 2.6 ms (instantiation alone) | — |

So a fresh instance per request is PHP's model at about PHP's price. It is fine for small edge handlers and expensive for modules carrying a lot of data. That is why the compile-time rule should be the default, with fresh instances as an option.

**Why it fits Cairn's line.**
- Agents write global caches without thinking. Octane's docs exist because people did the same.
- A product that holds one user's data in a pooled instance can leak it to the next user.
- It keeps the speed of a long-lived worker without its failure mode.
- On decision 0064: the per-request instance is PHP's "memory freed per request" without any new memory model. A whole-instance drop reclaims linear memory immediately; GC objects still need the collector. This is a cheaper experiment to run before value records if the server benchmark misses its bar.

**Cost.**
- The checker needs "contains something changeable" per type. That is the same kind of analysis as "can be a key", which it already does.
- It needs a list of which `stdlib.rs` members change their receiver.
- It conflicts with nothing decided. It narrows decision 0019's shared captures for this one parameter, and builds on 0046, 0047 and 0048.

**Verdict:** adopt, designed with `Http.Serve` in milestone 6. Confidence high on the rule, medium on the exact boundary for collections.

## 2. Parameter names are API: hold them across interfaces (now, and Phase 8)

**PHP.** The named-arguments RFC (8.0) says names "are now part of the API contract" and "should not be changed during inheritance". PHP still accepts renames silently, which can fail at the call. [read: wiki.php.net/rfc/named_params] Laravel's release notes exclude named arguments from its compatibility promise. [read: laravel.com/docs/12.x/releases]

**Cairn today.** Named arguments work on every function: `Sub(b: 1, a: 10)` gives 9 (`a.crn`). An implementation may rename or swap parameters, and checks with no errors (`g.crn`):
```cairn
interface Pricer { int Price(int cents, int qty); }
record Flat(int Fee) : Pricer { public int Price(int qty, int cents) => cents * 10 + qty; }
// p.Price(cents: 5, qty: 2) through Pricer = 25; Flat(1).Price(cents: 5, qty: 2) = 52
```
This is worse than PHP, which at least throws on an unknown name. Here the arguments are silently swapped.

**Proposal.**
- An implementation (and an `extend ... : I` block) must use its interface's parameter names: an error, with a certain fix that renames them.
- Phase 8's breaking-change check on publish (the roadmap's cargo-semver-checks item) counts a renamed public parameter as breaking.

**Why.** Agents call with names often, and this bug passes every check. Cost is small: one comparison where the checker matches implementations to interfaces (decision 0062's path). It needs a new error code and a corpus program. **Verdict:** adopt now, in milestone 6 or 8. Confidence high.

## 3. Refuse `+` between a string and a non-string (settles an open question in spec/README.md)

**PHP.** PHP gave `.` the same precedence as `+`, so `"Sum: " . $a + $b` went wrong. PHP 8 changed the precedence: `"3" . "5" + 7` used to give 42 and now gives "312". [read: wiki.php.net/rfc/concatenation_precedence] PHP 8 also stopped `0 == "foobar"` from being true (vote 44 to 1). [read: wiki.php.net/rfc/string_to_number_comparison]

**Cairn today.**
- Ints, doubles and strings: `"n = " + 5` is `"n = 5"`, `1 + 2 + "x"` is `"3x"`, `"x" + 1 + 2` is `"x12"` (`a.crn`).
- Two number types: `int == double` is refused with C0204, "Cairn never converts numbers by itself" (`d.crn`).

So the one implicit conversion left is the one whose result depends on evaluation order.

**Proposal.** Settle the open question as an error, with a certain fix to interpolation: `"n = " + 5` becomes `$"n = {5}"`. It is one way to do it (decision 0001) and matches chapter 2's rule. It has to happen before v0.1, while it is still cheap to break. Cost: one checker rule and a fix.

**Verdict:** adopt in Phase 4. Confidence high.

## 4. Capability ceilings for each namespace (Pest architecture tests, Phase 5)

**Pest.** A test can say `arch()->expect('App\Domain')->not->toUse('request')` or `->toOnlyBeUsedIn(...)`. It also has presets: `security` blocks `eval`, `md5` and the like; `php` blocks `die` and `var_dump`. [read: pestphp.com/docs/arch-testing]

**Cairn.** Cairn already knows what every function uses, so the rule can be written in the manifest and checked by the compiler, not by a test:
```toml
[namespaces]
"Acme.Pricing" = { uses = [] }           # rules only: pure
"Acme.Orders"  = { uses = ["Db.Read"] }
```
A function in `Acme.Pricing` that declares `uses Net` would be an error naming the ceiling.

**Why.** A person pins the architecture once, and an agent can't drift past it: the agent's change fails to compile instead of failing review. This is the "layers" half of `uses`. Nothing like it exists today: `[package] uses` covers only the public API.

**Cost.** Low: compare each function's `Caps` against its namespace's ceiling with `Caps::within`. It belongs with Phase 5's scoped capabilities and next to Phase 8's `[lints]`.

**Verdict:** adopt later, Phase 5. Confidence medium-high.

## 5. Configuration as a typed record, checked at load (Phase 5, with `Secret<T>`)

**Laravel.**
- `env()` is safe only inside config files. After `config:cache`, the `.env` file is not loaded, and `env()` returns only system environment variables. [read: laravel.com/docs/12.x/configuration]
- `APP_DEBUG=true` in production risks "exposing sensitive configuration values". [read: same page]
- The docs added typed getters that throw at run time (`Config::integer`). [read: same page]

**Cairn today.** Decision 0036's example reads `Env.Get("NOTES_KEY")` anywhere, at run time.

**Proposal.**
- A program declares one configuration record. The compiler writes its schema into a custom section.
- The loader fills it from the host's environment or configuration and refuses to start, with exit code 2 and the missing keys named, as decision 0063 does for grants.
- Reading it needs `Env`. Sketch only; the attribute and method names are placeholders:
```cairn
[Config] record Settings(string Region, int MaxTokens, Secret ApiKey);
let settings = Env.Settings<Settings>();   // can't fail: the loader checked it
```

**Why.** A missing key is found at deploy, not on the first request that reads it. Agents get one place to look. It fits "nothing fails halfway through a run".

**Cost.** Medium: schemas from types already exist, and `Secret<T>` is Phase 5's. **Verdict:** adopt later, Phase 5. Confidence medium.

## 6. A warning for a query inside a loop (Std.Db, Phase 5)

**Laravel.** Eloquent's N+1 problem is common enough that the framework added `Model::preventLazyLoading(! $this->app->isProduction())`, which throws `LazyLoadingViolationException`. [read: laravel.com/docs/12.x/eloquent-relationships]

**Cairn.** Cairn has no ORM, so there is no lazy loading (decision 0043). But an agent can still write a checked query in a `foreach`, or inside `Task.All(xs, x => db.First(...))`, with a parameter taken from the loop variable. The checker can see this statically:
```cairn
foreach (id in ids) {
    let order = await db.First<Order>($"select id, customer, cents from orders where id = {id}")?;
}
// proposed warning, with a fix: one query, `where id in {ids}`
```
Decision 0043 already supports `in {list}`, so the fix has a target.

**Cost.** Low to medium in the checker, built with `Std.Db`. **Verdict:** adopt later, Phase 5. Confidence medium.

## 7. Laravel's lessons for "who may call" (decision 0065, item 4: the framework)

Decision 0065 already adopts this. Laravel's experience suggests four refinements:

- **Deny by default, and make "anyone" explicit.** Laravel's docs say that if authorization is handled elsewhere, "you may remove the `authorize` method completely, or simply return `true`". [read: laravel.com/docs/12.x/validation] An agent under pressure will do exactly that. In Cairn, "anyone may call" should be a named marker (say `[Public]`) that shows up in the pull-request reach diff (decision 0045, item 8), not an empty body.
- **Proof of identity as an opaque value.** An endpoint takes a value only the authorization file can build (decision 0040):
```cairn
public opaque record Admin(string UserId) { public static Admin? Check(Session s) => ...; }
async Result<Response, HttpError> Refund(Admin admin, long orderId) uses Db.Write { ... }
```
  That turns "who may call" into an ordinary type error. Note that `[Allow]` is already taken by tests, so don't reuse it.
- **Scoped bindings.** In `/users/{user}/posts/{post}`, the post must belong to the user. This is how IDOR bugs are prevented. [memory: Laravel routing docs, "scopeBindings"]
- **Authorization runs before validation**, as FormRequest does: 403 before 422. [memory]

**Verdict:** adopt as input to the framework's design. Confidence medium.

## 8. Warning baselines (PHPStan, Phase 8 with `[lints]`)

**PHPStan.** `--generate-baseline` records the errors that exist today, so only new code is held to the rule. When a baselined error is fixed, PHPStan reports the stale entry. The docs say a baseline file's "life goal" is "to not exist". [read: phpstan.org/user-guide/baseline]

**Cairn.** Cairn is strict from day one, so baselines are not about the language. They matter for each new warning, for the `[lints]` profile (decision 0057) and for editions. Proposal: `cairn check --baseline cairn-baseline.json`. The GitHub Action fails a pull request that adds a warning outside the baseline.

**Why.** "An agent's pull request adds no new warnings" becomes something CI can enforce, even on an older codebase.

**Cost.** Low: diagnostics already carry codes and places, and `stuck.rs` already follows errors by code and place. **Verdict:** adopt later, Phase 8. Confidence medium-high.

## 9. Agent guidelines shipped by each package (Laravel Boost, M7 then Phase 8)

**Laravel Boost.** [read: laravel.com/docs/12.x/boost]
- Its MCP tools: Application Info, Browser Logs, Database Connections, Database Query, Database Schema, Get Absolute URL, Last Error, Read Log Entries, Search Docs.
- Guidelines are versioned per package (Laravel core, 10.x, 11.x, 12.x; Livewire 2.x to 4.x).
- A third-party package ships its own guidelines in `resources/boost/guidelines/core.blade.php`, and skills in `resources/boost/skills/{name}/SKILL.md`.
- `boost:update` regenerates them, and can be hooked to Composer's post-update.

**Cairn already has:** a `schema` tool (designed), `interface`, `context`, `run` and `manager`.

**Cairn is missing:**
- last error and logs (A-M9, the `trace` tool, still to validate);
- version-matched docs (A-S13, deferred to Phase 8);
- guidelines that come from dependencies.

**Proposal.** A package may carry an `AGENTS.md` fragment and skills. `cairn init --agent` (adopted for M7) composes them from the lockfile's exact versions and rewrites them whenever the lockfile changes. No code runs to do this, consistent with B-S11.

**Verdict:** adopt later. The composition hook in M7, packages carrying fragments in Phase 8. Confidence medium.

## 10. `cairn dev`: edit and refresh (M7's edge starter, or Phase 8)

**PHP.** PHP's appeal is "save and refresh, no build". `php -S` starts a server in one command. Octane has `--watch`. [read: Octane page, "Watching for File Changes"]

**Proposal.** `cairn dev` serves, rebuilds on save, and swaps to the new module for the next request while requests in flight finish on the old one. Wasm makes the swap natural, and decision 0014's `--watch` database already keeps checking incremental. Deploying is already "copy two files" (`.wasm` and `.mjs`).

**Cost.** Low to medium. **Verdict:** adopt later. Confidence medium.

## 11. Upgrade guides as data (Phase 8, with editions)

**Laravel.** Each breaking change is tagged "Likelihood Of Impact: High / Medium / Low / Very Low", and the guide opens with "Estimated Upgrade Time: 5 Minutes". [read: laravel.com/docs/12.x/upgrade] Majors come out yearly (around Q1), with 18 months of bug fixes and 2 years of security fixes. [read: releases page]

**Proposal.** Each edition's changes are a file. Every entry has a likelihood, a corpus example, and the `cairn fix --edition` rule or `[Deprecated(use:)]` fix that applies it. `cairn mcp` hands that file to agents. Rector's per-version rule sets and Laravel Shift show this is worth automating. [memory: getrector.com; read: the Shift link in the upgrade guide]

**Verdict:** adopt later, Phase 8. Confidence medium.

## 12. Decoding never skips a type's own check (evidence for A-S15)

**PHP.** `unserialize()` on user input can lead to "code being loaded and executed due to object instantiation and autoloading", even with `allowed_classes` set. [read: php.net/manual/en/function.unserialize.php] The underlying lesson is that deserialization which builds objects without their invariants is a hole.

**Cairn.** Decoding JSON or model output into an `opaque` type must go through its own `Parse`. Decoding into a class must never run arbitrary code. This is A-S15, which is still to validate. PHP's history is the strongest evidence for adopting it.

**Verdict:** adopt, when schemas are built in Phase 6, and validate A-S15 with this source. Confidence medium-high.

## 13. Background jobs: answer decision 0044's open question (the framework)

**Laravel.** [memory] Jobs have `$tries`, `backoff`, `ShouldBeUnique` and a failed-jobs table. `SerializesModels` stores ids, not objects. A closure inside a job fails only when it is queued.

**Proposal.**
- A job is a `[Durable]` function (decision 0045) whose parameters all have schemas.
- A function value in a job's arguments is a compile error.
- Retries and idempotency keys come from decision 0045.
- The queue is a host binding (for example Cloudflare Queues). The framework holds only the conventions.

**Verdict:** adopt later, framework. Confidence low-medium.

## 14. One shape for validation errors (the framework)

**Laravel.** A failed validation returns 422 with `{"message", "errors": {"users.0.email": [...]}}`. [read: validation docs]

**Cairn.** Decision 0049's checked decoding already reports paths. The framework should pick one response shape so clients and agents can rely on it.

**Verdict:** adopt later, framework. Confidence low-medium.

---

## Already in Cairn (one line each, with where it falls short)

- **Edit and deploy by copying files:** `cairn build` writes one `.wasm` and one `.mjs`. Short: no dev loop (proposal 10).
- **OPcache and preloading:** the module is compiled once, and constants are worked out by the compiler (`consts.rs`). Short: instantiating a 950 KB module costs 2.6 ms.
- **Scalar and union types, `match`, enums:** stricter in Cairn (exhaustive `match`, enums with data).
- **Readonly classes and `clone with`:** records and `with`.
- **Typed constants:** yes.
- **Attributes:** yes. `#[\NoDiscard]` (8.5) is C0238. `#[\SensitiveParameter]` will be `Secret<T>` (Phase 5).
- **First-class callables:** functions are values.
- **Fibers:** JSPI stacks (decision 0047). Cairn keeps the `async` keyword, which PHP avoided.
- **`strict_types`:** Cairn is always strict. Short: string `+` (proposal 3).
- **Arrays as both list and map:** split into `List` and `Map`; `Map` keeps insertion order as PHP arrays do.
- **`eval`, `extract`, `include` of user paths:** none; JavaScript modules only from `[modules]` (decision 0063).
- **Global state:** no mutable statics. Short: entry-file `var`s captured by a handler (proposal 1).
- **`die` and `exit`:** no exit; a panic ends the instance. Short: on a server it ends every request in flight (decision 0047).
- **Composer:** the Phase 8 lockfile has content hashes and capability approvals. Short: per the May 2023 Packagist takeover, where package URLs were repointed to forks, a dependency's source changing should be an approval event too. [search summary only: blog.packagist.com/packagist-org-maintainer-account-takeover/]
- **The 2021 php-src compromise** (malicious commits pushed under two core developers' names; PHP moved to GitHub): supports Phase 8's checksum log and decision 0065's "cite primary sources". [search summary only: news-web.php.net/php.internals/113838]
- **PSR-4 autoloading:** a folder is a namespace (decision 0039).
- **Pint and PHP-CS-Fixer:** `cairn fmt`, no options.
- **Rector:** `[Deprecated(use:)]` with certain fixes; `cairn fix --edition`.
- **Pest:** `test` blocks and power asserts. Laravel's `Http::preventStrayRequests` is the default in Cairn tests (`Net` refused).
- **Laravel fakes:** capability fakes (B-M3, Phase 5).
- **`tinker`:** the `run` tool in `cairn mcp`.
- **`dd()`:** `dbg`.
- **Migrations, `--pretend`, a fresh database per test:** decision 0043.
- **`preventAccessingMissingAttributes`:** rows are checked against records at compile time.
- **Telescope and Pulse:** OpenTelemetry from the capability layer (decision 0045).
- **Psalm taint analysis:** decided otherwise; the host tags values (decision 0045, A-N3).

## Looked at and declined

- **Pipe operator:** accepted for PHP 8.5, vote 33 to 7 [read: wiki.php.net/rfc/pipe-operator-v3]. Decision 0033 rules it out, and `extend` (decision 0062) already chains left to right.
- **Property hooks and asymmetric visibility (8.4)** [memory]: `=>` properties and records cover them; more syntax for little gain.
- **Backed enums:** fold "another name for a case" into decision 0049's open naming question instead.
- **Service container and facades:** a hidden global; decision 0044 requires plain handlers.
- **Events and listeners:** control flow nobody can see in a signature.
- **Eloquent's ActiveRecord:** decision 0043 chose checked SQL.
- **Blade, Livewire, Inertia:** Phase 10. Blade's escaping by default, with `{!! !!}` for raw output, supports A-M15 [memory].
- **Horizon:** a dashboard for after the framework exists.
- **Octane cache and tables:** shared state belongs behind a capability.
- **Composer scripts:** B-S11, no code runs at install.
- **Sail and Herd:** Cairn needs only Node.
- **Xdebug:** B-M14 declined.
- **PHPStan levels:** a dial of strictness contradicts "one way"; baselines (proposal 8) are the useful part.
- **`make:` generators as such:** decision 0044's scaffolding. Its stubs could contain `todo()` holes (decision 0031) that agents then fill.
- **Factories and seeders:** revisit with `Std.Db` in Phase 5. The schema model could fill required columns.
- **`schema:dump`:** only if replaying migrations slows builds.
- **Yearly majors:** editions already cover this.

## Why models write Laravel well, and what Cairn can copy

My judgement:
- **Conventions are stable across many versions.** There is one sanctioned way per task.
- **The docs are full of complete, copyable examples.**
- **There is a large training corpus.**
- **When drift hurt, Laravel shipped Boost:** versioned guidelines and docs search.

Cairn cannot buy the corpus. It can copy the other three: editions, the primer and `llms.txt`, and proposal 9.

## Sources

Opened and read:
- laravel.com/docs/12.x/octane
- frankenphp.dev/docs/worker/
- laravel.com/docs/12.x/boost
- laravel.com/docs/12.x/eloquent-relationships
- laravel.com/docs/12.x/validation
- laravel.com/docs/12.x/releases
- laravel.com/docs/12.x/upgrade
- laravel.com/docs/12.x/configuration
- phpstan.org/user-guide/baseline
- pestphp.com/docs/arch-testing
- php.net/manual/en/function.unserialize.php
- wiki.php.net/rfc/pipe-operator-v3
- wiki.php.net/rfc/named_params
- wiki.php.net/rfc/concatenation_precedence
- wiki.php.net/rfc/string_to_number_comparison

Search summaries only (primary posts not opened): the php-src 2021 compromise and the Packagist 2023 takeover.

From memory: everything else marked [memory] above.

## What I ran

Compiler: `./target/debug/cairn check` and `run` on files in the scratchpad.
- `a.crn`: named arguments, string `+`, `int.Parse` strictness (`"12abc"` and `" 12"` give `None`).
- `b.crn`: state shared across "requests".
- `d.crn`: C0204 refusing `int == double`.
- `g.crn`: an interface parameter swap.

Timing: `cairn build --release` on `e.crn` and `apps/films`, timed by `time.mjs` and `time2.mjs` on Node 24.20.

## Table

| # | Proposal | Verdict | Phase | Confidence |
|---|---|---|---|---|
| 1 | Handlers that share nothing between requests; optional recycling or a fresh instance | Adopt | M6, with `Http.Serve` | High (rule), medium (collections) |
| 2 | Implementations keep their interface's parameter names; renames count as breaking | Adopt | M6 or M8; Phase 8 check | High |
| 3 | `+` between a string and a non-string is an error, fixed to interpolation | Adopt | Phase 4 | High |
| 4 | Capability ceilings per namespace in `cairn.toml` | Adopt later | Phase 5 | Medium-high |
| 5 | Typed configuration checked at load | Adopt later | Phase 5 | Medium |
| 6 | Warning for a query inside a loop | Adopt later | Phase 5 | Medium |
| 7 | "Who may call": deny by default, explicit `[Public]`, opaque proof of identity, scoped bindings | Adopt (refines 0065) | Framework (0044) | Medium |
| 8 | Warning baselines | Adopt later | Phase 8 | Medium-high |
| 9 | Agent guidelines and skills shipped by packages, composed by version | Adopt later | M7, then Phase 8 | Medium |
| 10 | `cairn dev` with an instance swap | Adopt later | M7 or Phase 8 | Medium |
| 11 | Upgrade guides as data, with likelihood and fixes | Adopt later | Phase 8 | Medium |
| 12 | Decoding goes through a type's own `Parse` (evidence for A-S15) | Adopt | Phase 6 | Medium-high |
| 13 | Jobs as durable functions with data-only arguments | Adopt later | Framework | Low-medium |
| 14 | One validation error shape | Adopt later | Framework | Low-medium |
| — | Pipe operator, property hooks, container and facades, ORM, Blade, Sail and Herd, Xdebug, PHPStan levels | Decline | — | High |
