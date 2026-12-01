# 0024: `cairn test`: what a test runs against, and what `Assert` can do

- Status: accepted (v0)
- Date: 2026-12-01

## Context

`test "name" { ... }` blocks and `Assert` have been in the spec and the examples since Phase 0 (decision 0001 put tests in the language), and the checker has checked them, but nothing ran them. Phase 3 milestone 1 adds `cairn test`, which has to settle three things the spec never said: what state a test starts from, what `Assert` offers, and what a failure looks like to a person and to a coding agent.

## Decision

**What runs.** `cairn test [files or folders]` runs every `test` block in the `.crn` files it's given (the current folder by default).

- **Each test gets a fresh copy of the program.** Its top-level `let`s and `var`s run first, then the test. No test sees what another changed, and the order doesn't matter.
- **The program itself doesn't run.** Top-level statements that aren't `let`s, and `Main`, are left out: a test is about the functions and the globals, not about the script around them.
- **A panic fails the test** it happens in, and the others still run. If a test takes the runner itself down (out of memory, say), that test fails, the ones after it are reported as not run, and the ones before keep their results.
- **What a test prints stays with the test.** It's shown under a test that fails, and is in the JSON report for every test, so the report on stdout is never mixed with a program's own output.
- **A file that needs a later phase** (it has no errors, but uses `async`, the AI library or something else a later phase compiles) is skipped, and the command says so. A file with errors fails, and the summary counts it apart from the tests.

**`Assert`** has six members, with real signatures:

| Member | Passes when |
|---|---|
| `Assert.Equal(value, expected)` | `value == expected` (same rules as `==`: records and lists by value) |
| `Assert.NotEqual(value, other)` | they differ |
| `Assert.True(condition)`, `Assert.False(condition)` | |
| `Assert.Near(value, expected, tolerance)` | they're `double`s within `tolerance`; never for `NaN` |
| `Assert.Fail(message)` | never: for a branch that shouldn't be reached |

An `Assert` that doesn't hold is a panic, in a test or anywhere else.

**Doc examples are tests.** Code between two lines of three backticks in a `///` comment runs as a test named for its line. A fence with a tag other than `cairn` (`text`, say) is shown but not run:

```csharp
/// The nth Fibonacci number.
///
/// ```
/// Assert.Equal(Fib(10), 55);
/// ```
int Fib(int n) => if (n < 2) n else Fib(n - 1) + Fib(n - 2);
```

**What a failure says.** For `Equal`, `NotEqual` and `Near`: both values, printed as decision 0015 prints them, and the file, line and column of the `Assert`. For two long values, where they first differ. `--format json` gives the same as data: each test's name, line, status, time, and for a failure the message, the place, `left`, `right` and the Cairn functions on the stack.

## Why

- **A fresh copy per test** because shared state between tests is the commonest cause of tests that pass alone and fail together, and instantiating a module costs well under a millisecond.
- **Globals but not the script.** The examples keep their demonstration (`Console.Print(...)` of a result) and their tests in one file; running the demonstration before every test would bury the report in its output, and a script with side effects would have them once per test.
- **Few assertions.** `Assert.Equal` on values that print as code covers most of what other libraries need dozens of matchers for, and one way to do things is the rule (decision 0001).
- **JSON as a first-class report** because the reader is often a coding agent (decision 0016): it needs the failing line and the two values, not a screen of text to parse.

## Consequences

- A test that needs the program's top-level statements to have run has to call a function instead.
- Doc examples are compiled after the file's own text; an error in one is reported at the line and column of the comment it came from.
- A top-level `let` named `Assert` doesn't hide the built-in; a local, a field or a type of that name does.

## Open

- `Assert.Panics(() => ...)`: needs a panic to be catchable, which Wasm exception handling will give.
- Where a panic that isn't an `Assert` happened: the report has the functions on the stack but no line. Under `cairn run`, a failed `Assert` shows both values and the stack, also without a line.
- Filtering tests by name, running them in parallel, and `cairn test --record` for model calls (Phase 7).
