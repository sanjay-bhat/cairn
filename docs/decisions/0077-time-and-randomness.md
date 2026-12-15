# 0077: `Std.Time` and `Std.Random`, the first namespaces written in Cairn

- Status: accepted (v0)
- Date: 2026-12-12

## Context

Decision 0048 put `Std.Time` (the time now, a clock that never goes backwards, `Sleep`, ticks, `WithTimeout`, under `Clock`) and `Std.Random` (numbers and bytes from the host's cryptographic generator, under `Random`) in milestone 6, each "Cairn code over a few `extern` declarations of the host's own functions". It also said what a test gets: a clock that moves only when every task of the test is waiting, and a seeded generator. Decision 0066 added that every time in the library is a `Duration`, never a bare number, and that the wall clock and the clock that never goes backwards give different types. It left the names to be settled when the work began.

Until now the compiler knew `Duration` only as a name a later phase would bring: anything after `Duration.` passed without a type, and nothing compiled. There was no way to carry standard-library code written in Cairn: `Patch<T>` (decision 0072) is one declaration with no methods.

## Decision

Chosen by the project's owner: the design proposed, as follows.

### `Std.Time`, under `Clock` wherever it reads the clock

| Written | Gives |
|---|---|
| `Duration.Seconds(5)`, `.Milliseconds`, `.Microseconds`, `.Nanoseconds`, `.Minutes`, `.Hours`, `.Days`, `Duration.Zero()` | A `Duration`, whole nanoseconds. `TotalMilliseconds`, `TotalSeconds`, `TotalNanoseconds`, `IsZero`, `IsNegative`; `a.Plus(b)`, `a.Minus(b)`, `d.Times(3)`, `d.Abs()`; it compares and sorts by its own `CompareTo`. It prints as Go writes one: `1h30m0s`, `1.5s`, `250ms`, `1.2µs`, `500ns`, `0s` |
| `Time.Now()` | An `Instant`, a moment in UTC from the wall clock. `later.Since(earlier)`, `t.Plus(d)`, `t.Minus(d)`, `t.UnixMilliseconds`, `Instant.FromUnixMilliseconds(ms)`. It prints as RFC 3339 to the millisecond (`2026-12-12T09:30:00.000Z`). `Instant.Parse(text)` reads RFC 3339, `Z` or an offset, and is a question: `None` for anything else, the 29th of February of a year that has none included |
| `let watch = Stopwatch.Start();` … `watch.Elapsed()` | A `Duration`, from a clock that never goes backwards. A `Stopwatch` is not an `Instant`, so the two can't be subtracted |
| `await Time.Sleep(d)` | A pause; a cancelled task stops waiting at once |
| `await task.WithTimeout(limit)` | `Result<T, TimedOut>`: the task's value, or `TimedOut(After: limit)` with the task cancelled |

`Duration`, `Instant` and `Stopwatch` are `opaque`: made through these members, never `Duration(5)`.

### `Std.Random`, under `Random`, from the host's cryptographic generator

| Written | Gives |
|---|---|
| `Random.Int(1, 7)` | From 1 up to but not including 7, as C#'s `Random.Next`; a `max` at or below `min` gives `min` |
| `Random.Double()`, `Random.Bool()` | A number in [0, 1); true or false |
| `Random.Pick(list)` | `T?`: `None` for an empty list |
| `Random.Shuffle(list)` | A shuffled copy, every order as likely |
| `Random.Bytes(16)`, `Random.Id()` | Bytes; a version 4 UUID. These replace `Std.Crypto`'s planned `Crypto.RandomBytes` and `Crypto.RandomId`, so randomness has one home |

Numbers are uniform: an integer is drawn by rejection, so no value is likelier than another.

### In `cairn test`

The clock is virtual. It starts at 2026-01-01T00:00:00Z, and a sleep is a timer the loader fires, earliest first, once nothing else can run: a 30-second timeout is tested in milliseconds, and the clock then says exactly 30 seconds passed. The generator is seeded with the same seed for every test. `instantiate({ clock: "virtual", seed })` gives an embedding host the same.

### How they are built

- **Each namespace is a file of Cairn source in the compiler** (`crates/cairn-compiler/src/std/`), with a file number past any project's, so its spans never meet a program's (a project may now have up to 1,016 files).
- **A program that says `using Std.Time;` has the namespace's declarations collected with its own**, and the code generator compiles them with it, taking their bodies' types from the namespace's own check. The bodies are checked once, by the compiler's tests, never with each program.
- **A file sees a namespace's types only if it opens it.** Without `using Std.Time;`, `Time` is an unknown name (C0202) whose fix, adding the line, is certain. A program that declares a type of one of a namespace's names has its own, and not that namespace.
- **The namespace's code reaches the host through `Host.X(...)`**, which only a standard namespace's file may call: the wall clock and the clock that never goes backwards in nanoseconds, a sleep, a race of a task against a timer, and the generator. Each is checked as a function of its signature, so `await`, `uses` and arguments work as they do for any function. In the loader they sit in a region a module that calls none of them doesn't carry, as the logs' do.
- **The rest is not in this decision**: time zones and calendar dates, a seeded generator held as a value (with Phase 5's simulation testing), and a stream of ticks, which comes with `Std.Dom`'s event streams.

## Why

- **Cairn code over a few host functions is what decision 0048 said**, and it keeps the compiler small: `Duration`'s arithmetic and printing, `Instant`'s calendar and RFC 3339, and `Random`'s choices are about 300 lines of Cairn, not code generation. `Std.Http`, `Std.Dom` and `Std.Crypto` are built the same way.
- **Names models already know.** `Duration.Seconds` and Go's printing, `Random.Int` with C#'s bounds, `Stopwatch`: a model writes them without being taught.
- **Types that can't be mixed** (decision 0066): a `Duration` is never a bare number, and an `Instant` minus a `Stopwatch` doesn't compile.
- **Exact tests.** A clock that moves only when everything waits, and a seeded generator, make a test of time or chance give one answer, at once, every time.

## Consequences

- `docs/stdlib.md` lists both namespaces' names as built; `Crypto.RandomBytes` and `Crypto.RandomId` are now `Random.Bytes` and `Random.Id`.
- `spec/07-runtime.md` says how a namespace written in Cairn is reached; C0202's row says a namespace's types need its `using`.
- `Duration` is no longer a later phase's name, so the corpus and the tests that used it as one use `Schema`.
- Found while writing them: in a static method, a sibling static method can't be called by its bare name (`Digits(...)` must be `Instant.Digits(...)`), which C# allows. It is to be fixed in milestone 6.

## Open

- Time zones and calendar dates.
- Whether a `Duration` adds with `+` when decision 0066's quantities arrive in Phase 5.
- `Random.Bytes` makes its bytes one host call each; a host function that fills a buffer at once can replace it when a program needs many.
