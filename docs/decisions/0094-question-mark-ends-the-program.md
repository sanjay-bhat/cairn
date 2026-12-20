# 0094: `?` in the entry file's statements ends the program with the error

- Status: accepted (v0)
- Date: 2026-12-20

## Context

`expr?` unwraps an `Ok` or a `Some`, or returns the `Err` or the `None` from the function it is in (chapter 2). The entry file's statements are in no function, so until now a `?` there was C0214: "there's no function to return from".

Code mode makes this matter. A model's program is one entry file of statements ([decision 0093](0093-code-modes-runner.md)), and almost every line of it calls a tool that gives a `Result<T, ToolError>`. Decision 0093's own example program wrote `(await Tracker.Search("open"))?` at the top level, and building `cairn tools` found that it didn't check: the spec's example had to move its loop into a function and unwrap what was left. A model that writes `?` where the error should end the run is writing what Rust and Swift programmers write, and what a code-mode program means.

## Options

1. **Keep it refused.** A program puts its work in functions, or unwraps (`Unwrap()` panics, with the line), or matches. Nothing changes, and the primer teaches the habit.
2. **Allow it in the entry file's statements: an `Err` or a `None` there ends the program, and says so.** As Rust's `main` returning `Result` does.

## Decision

The second, chosen by the maintainer on 20 December 2026.

- **In the entry file's statements, `expr?` gives what an `Ok` or a `Some` holds; an `Err` or a `None` ends the program.** Any error type will do: there is no function whose error type it must match, so nothing is converted.
- **Ending is reported as an error, not a panic.** The host writes `error: a `?` ended the program:` and the value as `Console.Print` would print it (`Err(Failed(Message: "there is no issue #404"))`, or `None`), with the line of the `?`, and the program exits with code 1. A panic is still exit code 101 and the word `panic`.
- **Under the hood it is a kind of panic** (the loader's `CairnEnded`, a `CairnPanic`), so everything that already stops on a panic stops on it the same way: a test whose setup meets one fails with its message, a task's owner sees it, and a server's request ends.
- **Only the entry file.** A test file's or a namespace's top-level code doesn't run as a program, so `?` there is still C0214. Inside a function or a lambda written at the top level, `?` returns from that function, as it always has.
- **Code mode's runner reports it as a sixth outcome, `ended`**, beside decision 0093's five: the value and the line of the `?`. It differs from `panicked` (a bug, or the program stopping itself on purpose) in what a model should do next: an `ended` run met an error a tool gave and passed it on.

## Why

- A code-mode program is a script of tool calls whose errors usually mean "stop and say why". `?` says exactly that, on the line where it happens, and the gate's programs and decision 0093's example were written that way by the people and models who wrote them.
- It costs nothing elsewhere: no program that checked before changes meaning, since a top-level `?` was always an error.
- An error, not a panic, because meeting an `Err` from outside is not a bug in the program.

## Consequences

- C0214's top-level case is gone from the entry file; its message elsewhere says that only the entry file's statements may end the program with `?`.
- The loader gains an import, `cairn.ended`, and `CairnEnded`; the native and npm `run`, the playground and the runner report it.
- Decision 0093's outcome table gains `ended` when the runner is built.
- The primer (decision 0093's step 6) can teach `?` everywhere.
