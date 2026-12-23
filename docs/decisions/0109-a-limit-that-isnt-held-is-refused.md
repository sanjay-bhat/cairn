# 0109: a limit that isn't held is refused

- Status: accepted (v0); it applies [0106](0106-no-errors-means-it-builds.md)'s rule for `cairn.toml` to attributes
- Date: 2026-12-23

## Context

Planning the AI library turned up `record Review([Range(1, 5)] int Stars)`, which checked clean, built, and read 99 stars from JSON without a word. The checker knows the names of the attributes the design has ([0066](0066-ideas-from-cpp.md)), so that a misspelt one is an error. Seven of them are read by nothing yet: `[Range]`, `[MaxLength]`, `[Pattern]`, `[Example]`, `[Pass]`, `[Replay]` and `[Durable]`.

v0.1 promises that a program which builds goes on doing the same. Left alone, the day `[Range]` starts to work it would refuse input that a running program takes.

## Options

**A. A warning.** The program still builds, and still doing the same later would mean that `[Range]` can never work.

**B. An error from the build**, C0301, as for everything the design has and the compiler can't do yet.

**C. Make `[Range]`, `[MaxLength]` and `[Pattern]` work now**, in `Json.Read`. It is part of the AI library's design (what is held, by whom, and what a mismatch says), and shouldn't be settled in the week of a release.

## Decision

**B.** Each leaves the list when what acts on it is built. On a test or an evaluation it is refused when tests are built.

## Why

- **A limit nobody holds is worse than none.** Whoever writes `[Range(1, 5)]` stops checking the number.
- **An error keeps the name free.** Giving it a meaning later breaks no program, since none builds with it.

## Consequences

- `examples/08` to `10` have one more reason not to build until the AI library is there.
- **`eval` blocks and `[Tool]` are refused too,** found the same day by the agent that scored v0.1's readiness. An `eval` was read and never run, so one that asserted something false passed. `[Tool]` had one rule of its own, that it keeps no state (C0295), and handed nothing to anybody. C0295 is still said first.
