# 0067: Fourteen ideas from PHP and Laravel

- Status: accepted (v0)
- Date: 2026-12-07

## Context

The maintainer asked an independent research agent what Cairn can take from PHP and Laravel. Its report is kept as it was handed back, in [docs/research/2026-12-07-php-laravel.md](../research/2026-12-07-php-laravel.md), with a row for each proposal in [docs/research/README.md](../research/README.md). It proposed fourteen things, declined about fifteen with reasons, and found three places where Cairn repeats a mistake PHP had to fix, each shown by running the compiler.

The most serious was checked again the day it came back, and held. An implementation may rename or swap its interface's parameters, and because every call may name its arguments, the same call gives two answers:

```cairn
interface Pricer { int Price(int cents, int qty); }
record Flat(int Fee) : Pricer { public int Price(int qty, int cents) => cents * 10 + qty; }
// p.Price(cents: 5, qty: 2) through Pricer is 25; Flat(1).Price(cents: 5, qty: 2) is 52
```

Decision 0066, the same day, made `"n = " + 5` a warning. This report argues for an error, from PHP's history: `1 + 2 + "x"` is `"3x"` and `"x" + 1 + 2` is `"x12"`, so the result depends on the order the operators run in, and PHP 8 had to change its precedence for it.

## Decision

Chosen by the project's owner: all fourteen are adopted, as recommended.

### Now, in Phase 4, with decision 0066's six

1. **An implementation keeps its interface's parameter names** (report item 2). A method that implements an interface's method, in a class, a record, an enum or an `extend ... : I` block, must name its parameters as the interface does: an error otherwise, with a certain fix that renames them. Phase 8's check for breaking changes on publish counts a renamed public parameter as one.
2. **`+` between a string and anything but a string is an error** (item 3), with a certain fix that writes the interpolation where it can (`"n = " + n` becomes `$"n = {n}"`). This replaces item 6 of decision 0066, which made it a warning. If the corpus, the examples or the benchmarks lean on it more than a fix can mend, it starts as a warning and becomes an error with the next edition, and this record says so when that is known.

### Later

3. **A request handler shares nothing between requests** (item 1): designed with `Http.Serve` in milestone 6. A handler may not assign to a captured `var` or capture a value it changes (a class, or a list, map, set or deque it changes); state that outlives a request goes through a capability. The host may also recycle an instance after a number of requests, or give each request a fresh one, which the report measured at about 61 µs for a small module and 2.6 ms for a large one; that is also an experiment for decision 0064 before value records.
4. **Capability ceilings for a namespace** (item 4), in `cairn.toml`, so that a function in `Acme.Pricing` that declares `uses Net` is an error naming the ceiling. Phase 5, with scoped capabilities.
5. **Configuration as a typed record checked at load** (item 5): the loader fills it and refuses to start, naming what is missing, as decision 0063 does for grants. Phase 5, with `Secret<T>`.
6. **A warning for a query inside a loop** (item 6), with a fix to one `in {ids}` query. Phase 5, with `Std.Db`.
7. **"Who may call" for the framework** (item 7, refining decision 0065): deny by default, anyone-may-call written as a named marker that shows in the pull-request report, proof of identity as an `opaque` value, nested routes checked to belong together, authorisation before validation. Framework (decision 0044).
8. **Warning baselines** (item 8): `cairn check --baseline`, and the GitHub Action fails a pull request that adds a warning outside it. Phase 8, with `[lints]`.
9. **Agent guidelines shipped by packages** (item 9): a package may carry an `AGENTS.md` fragment and skills, and `cairn init --agent` composes them for the exact versions locked. The composing in milestone 7, packages carrying them in Phase 8.
10. **`cairn dev`** (item 10): serve, rebuild on save, and swap the module for the next request. Milestone 7 or Phase 8.
11. **Upgrade guides as data** (item 11): each edition's changes in a file, each with its likelihood, an example and the fix that applies it, handed to agents by `cairn mcp`. Phase 8.
12. **Decoding always goes through a type's own check** (item 12): JSON or a model's output decoded into an `opaque` type goes through its `Parse`, and decoding never runs other code. Phase 6, with schemas; it is evidence for research proposal A-S15.
13. **Background jobs as durable functions whose arguments are data** (item 13). Framework.
14. **One shape for validation errors** (item 14). Framework.

What the report declined stays declined, for the reasons it gives.

## Why

- **The parameter-name bug gives a wrong answer with no error**, and named arguments are what agents reach for when a signature has two values of one type. It is the kind of bug the compiler exists to stop.
- **Two independent reports reached the same verdict on `"n = " + 5`**, one from C++ and one from PHP, and PHP's own history shows the warning's weakness: the result changes with the order of the operators, which is not something a warning makes safe. Breaking it now, before v0.1, costs least.
- **The later items are each a failure PHP or Laravel lived through at scale** (state shared between requests, a missing configuration key found by the first request, N+1 queries, an authorisation method left returning `true`), and each has an answer that fits what Cairn already checks.

## Consequences

- Decision 0066's status notes that its item 6 is changed by this record. Chapter 2 gains the rule for `+` and the open question in the spec's README stays settled, now as an error.
- Phase 4's small batch is seven changes. The new codes are written down in `docs/errors.md` as they are built.
- The roadmap gains the later items in their phases; `docs/research/README.md` gains report D's rows.

## Open

- Where exactly a handler's "changes" ends for collections it reads but doesn't change: settled with `Http.Serve`.
- Whether a renamed parameter in an implementation in another package is caught before Phase 8's publish check.
