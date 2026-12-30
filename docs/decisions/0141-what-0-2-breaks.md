# 0141: what 0.2 breaks

- Status: accepted (v0); it settles the list in [the road to 1.0](../road-to-1.0.md), and supersedes [0112](0112-small-things-before-v0-1.md) on what `Json.Write` makes of a number JSON hasn't got, [0125](0125-an-agent-and-when-it-asks.md) and [0126](0126-a-conversation-that-remembers.md) on `outside` having a default, and [0139](0139-a-tostring-that-printing-doesnt-use.md) on a warning
- Date: 2026-12-29

## Context

`0.2` is the one release before 1.0 that may stop a program from building ([0138](0138-the-road-to-1-0.md)). It comes before packages, while no program depends on somebody else's. Each line of the road's list was tried, and a fresh reader looked for what it lacked. Most of what turned up is one fault in many places: Cairn accepts something and then doesn't do it.

The maintainer took every recommendation on 29 December 2026, and seven more the same day, from a second reader who looked at the parts the first never reached.

## Decision

**A break is loud.** A program that has to change is refused, with the fix written out, wherever the compiler can know that it has to. What does something else without a word from the compiler is listed further down, and opens the release's notes.

**Six choices:**

1. **`outside` has no default,** for `Agent.Run` and for `Chat`'s `Ask`, `Text` and `Stream`. Left out, an agent trusted its prompt: a stand-in for a hijacked model made 273 refunds in 200 runs, and none where `outside: true` was said.
2. **`Json.Write` of a `double` that isn't a number panics** and names the field. `double?` says that there may be none.
3. **`Db.Write` leaves.** `Db` reads and writes, `Db.Read` reads. To hold SQL to writing alone isn't possible: how many rows an `update` changed says what was there.
4. **Generic code says what it needs of `T`,** and the call is held to it. `Equatable` is what `==` needs, `Hashable` what a key, a `Set` and `Distinct` need. A type has them by what it is made of and never claims them.
5. **A program's own member wins over the library's** of the same name, so that the library can grow without breaking anybody.
6. **One failure, one name.** A spent budget is `BudgetExceeded` and an answer of the wrong shape is `Mismatch`, wherever it happens. A model that took too long is `TimedOut`, no longer `Unreachable`. `HttpResponse.Status` is `StatusCode`, as on `Response`. `PublicKey` is `Ed25519PublicKey`, and making one checks its length.

**Refused, where it was accepted and ignored:**

- An interface that is claimed without its method, that doesn't exist, or that nothing calls: `Display`, `Iterable` and `Schema` leave. A `public Equals` or `GetHashCode` of one's own, which `==` and `Map` never asked.
- A `ToString` or `CompareTo` without `public` (C0322 becomes an error). `private` says that it isn't meant for the language.
- The value of an `if`, a `match`, a block or a loop's body that stands as a statement (C0323), and a task started there that nothing waits for (C0259).
- A top-level name declared twice, and one read before its `let` by a statement that calls the reader there and then. Where that can't be known, reading it panics and says which name it was, whatever its type.
- A default that differs from the one in the interface.
- Type arguments that do nothing (C0318), attributes and `where` clauses that mean nothing where they stand, an interface named twice.
- A library record taken apart by position. Its fields are read by name, so that it can gain one. An enum of the library's may gain a case, but for `Option` and `Result`.

**Seven at the edges.** The compiler refuses the `Instant` and the `version`; the others are told when they happen:

- A JavaScript function that gives a promise to an `extern` without `async` is a failure that says to write `async extern`. It was `Ok(())`, and the promise's own failure then ended the process.
- A negative `limit` in a query is `DbError.Refused`. SQLite takes it for "every row".
- An `Instant` put straight into one of SQLite's date functions is refused by the compiler. They count seconds and a stored `Instant` is milliseconds, so the answer was nothing.
- Code mode that can't start says so, as an outcome of its own. It was the program's panic, which tells a model to rewrite a good program. The outcomes, the reasons for a refusal and the limits may grow from here on.
- `DbError.TooLarge` is a case for each thing that can be too large, since `100000` doesn't say whether it counts rows or bytes.
- A built module's `instantiate` refuses an option that it doesn't know: `{ step: 5 }` was no limit at all.
- `version` in `cairn.toml` is three numbers, `1.2.3`, before packages need it to be.

**Changed without a word from the compiler,** so said first in the notes:

- `Json.Write` of a `double` that isn't a number (2).
- An `Instant` keeps and prints every digit that it has. It read nine and kept three.
- A model's timeout goes where `TimedOut` is matched (6).
- Of the seven at the edges, the five that the compiler can't see. Each stops, or fails with a reason, where the program was told that all was well.
- Where a type has a member of the library's name, the type's own is called (5).
- In the commands' JSON one thing has one name, and `cairn eval --live` asks for what is missing, as `cairn test --record` does. `--live=all` asks everything again.

## Why

After packages, each of these would break somebody who never wrote the line at fault. Refusing comes before making work: what is refused can be allowed in any `0.2.x`, and what is allowed can't be taken back. That is why a type can't choose its own `==` yet.

## Consequences

- A project that says `cairn = "0.1"` goes on, and is told line by line what to write. `cairn fix` writes what is certain.
- `scripts/test-older-programs.mjs` lists each program of a `0.1.x` that `0.2` refuses, with this record.
- **Left as they are:** `Duration.TotalMilliseconds` stays a whole number, since changing it would change sums without a word. `Task.All` over `Result`s still stops at the first `Err`. In a generic function it goes by the function's own types, but for one whose answer is dropped where it stands, which stops at the first `Err` as in every `0.1.x`.
- **A record keeps two shapes:** its names as written where it crosses to JavaScript, and camelCase, or `[Name]`, in JSON. One shape would change what plain JavaScript reads without a word. A warning for `[Name]` on a type that crosses can come in a `0.1.x`.
- What turns up later is added to the road's list, with a record of its own if it is a choice.
