# 0038: A manager for coding agents stuck on an error

- Status: accepted (v0)
- Date: 2026-12-04

## Context

A coding agent that can't fix an error tends to try the same idea again: it reads the message, makes an edit, checks, and reads the same message. `cairn mcp` already had the parts of a way out. `check` gives each error with its fix, and `explain` gives what a code means and a program that produces it. But an agent in that loop rarely thinks to ask for more, and nothing tied an error to the rule in the spec behind it: `docs/errors.md` said what each code meant, not where the language says so.

The roadmap put this on Phase 4's list as small enough to come earlier (the journal, 2026-12-03, "Cairn can ask to speak to the manager"): after an agent fails to fix the same error a few times, a `manager` tool in `cairn mcp` hands over everything at once. That is what the error means, a program that causes it, the fix, and the part of the spec it comes from. It is the coding agent's half of the manager idea. The program's half, `uses Manager`, is Phase 5's and has its own decision to come.

## Options

1. **The agent calls it.** No counting: `manager` is a fuller `explain` about the agent's own file, called whenever the agent decides to. Simplest, but nothing tells an agent stuck in a loop that it exists.
2. **`check` nudges, the agent calls.** `check` counts how many edits each error survives. Past a threshold it marks the error stuck and says to call `manager`, which can also be called at any time.
3. **`check` hands it over itself.** After the threshold, `check` puts the whole bundle inside the error, once. Nothing for the agent to remember, but some `check` answers get several times bigger, and there is no tool to call when the agent wants the bundle sooner.

## Decision

Option 2, chosen by the maintainer.

- **Counting.** For each file, `check` keeps how many edits in a row each error has survived. An error is its code, its message, and which of the errors with both it is; its place isn't part of it, because the place moves when lines above it change. An edit is any change to the file's text between two checks, so checking the same text again counts nothing. An error that disappears starts again from nothing if it comes back. Warnings aren't counted: a `todo()` is meant to stay a while.
- **The nudge.** At **3** edits, the error in `check`'s answer carries `stuck`: the count, and advice to call `manager` with the file and the line. `check`'s answer also counts the stuck errors.
- **The tool.** `manager` takes the file (and `text`), and optionally `line` or `code`. Without them it covers the stuck errors, or every error if none is stuck, at most five, with the rest counted. With `line` or `code`, warnings are included. For each error it gives:
  - where the error is, with its line of code, message, notes, and the edits it has survived;
  - each fix the compiler offers, tried on a copy of the agent's file: the lines before and after, whether the error is gone, and how many errors are left. Where there is no fix, it says so.

  For each code once, it gives what `explain` gives: the meaning, the fix in words, a program from the corpus with what the compiler says about it, and the program fixed. To that it adds the spec section the rule comes from, as the spec has it.
- **The spec link.** `docs/errors.md` gains a Spec column: a link to the section of the spec each code's rule comes from. `cairn`'s build reads the section from the spec itself, so the two can't drift, and `explain` quotes it too. Six codes have a dash instead, because no rule of the language covers them:
  - C0116, C0118, C0119 and C0120 are limits of the compiler;
  - C0301 is code the compiler can't build yet;
  - C0399 is the compiler's own fault.

  A test fails on a broken link, and on any new dash.
- **Nothing outside.** The manager here is the compiler's own documents, not a model or a person: no network, no model call, read-only, the same answer every time.

## Why

- **"Your model writes" (decision 0032).** The nudge turns a loop of guesses into one call that carries everything the compiler knows. An agent doesn't have to know the tool exists: `check` tells it, and the connection's instructions say what `stuck` means.
- **Three.** The model benchmark (milestone 9) gave four tries per task, with feedback after each. An error that survives three edits isn't yielding to the message alone, and a smaller number would interrupt an agent that is getting there.
- **A small `check`.** Agents call `check` after every edit, so its answer stays as it was. The bundle comes only when asked for, at about 5 KB.
- **Trying the fix on the agent's file** answers the question an agent can't answer cheaply itself: does the fix the compiler offers actually make this error go away, here? Its file isn't changed; the agent decides.
- **A column, not a guess.** Searching the spec for an error's words would find the wrong section often enough to mislead. One column is something a person can read and a test can check.

## Consequences

- `cairn mcp` has nine tools. `spec/05-ai.md` and `docs/agents.md` list `manager`.
- A new error code needs a Spec cell as well as its row and its corpus program (or a dash, and a change to the test that lists them).
- The counts live in the server: a new server starts from nothing, and a file the server forgets (it holds 64) takes its counts with it. Two agents sharing one server share its counts per file.

## Open

- Whether 3 is right, and whether it should be a setting, waits for evidence. The model benchmark can measure it once its tasks are hard enough to get stuck on.
- Saying whether each fix is certain or a guess (from Rust's `cargo fix`, on the roadmap) would let `manager` say how far to trust one.
- Phase 5's `uses Manager` is a separate design: escalating what a program may not decide itself, to a chain the host names.
