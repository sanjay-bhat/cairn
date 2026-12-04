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

- **Counting** (`crates/cairn/src/stuck.rs`). For each file, `check` follows its errors from one check to the next and counts the attempts at each that have failed.
  - **An error is its code and its place.** Its message isn't part of it: an agent trying one member name after another gets a new message each time, and is stuck on the same error all along.
  - **Places move.** Each check diffs the file's lines against the last check's: the lines that stayed, and the hunks that changed, each on its own. The diff is a patience diff: lines both versions start and end with, then lines that appear once on each side, in order. An error on an unchanged line is followed to where that line is now. One on a changed line is matched with an error of the same code in the same hunk, the nearest, and no more than three lines from where it was.
  - **What counts as an attempt.**
    - A hunk that changed an error's own line is an attempt at that error, and at no other.
    - A hunk that changed the line of another message (a warning, such as a `todo()` being filled in) is aimed at that, not at errors nearby.
    - A hunk that changed lines nothing was pointed at (a comment above the error, a declaration nearby) is an attempt at every error within three lines of it.
    - Lines only added, as new code is written, count only when they land right next to an error.

    So an agent working through a file's errors one by one hasn't tried the ones it hasn't reached, even on the very next line. Edits in several places before one check count only where they were made. Filling in holes, or writing on below an error, isn't trying to fix it. Checking the same text again, or changing only indentation or line endings, is no attempt at all. An error that is the only one of its code in a hunk, before and after, is the same error however far the hunk moved it, as when a line is rewritten as a block.
  - **A syntax error that stops the parser** hides what the checker would find, so while the file has one, the errors that have gone are kept, not forgotten. That means an unexpected character, an unclosed string, comment or interpolation, a bad number or escape, a missing token, or a file too deep or too large. Other errors with a C01 code (`null`, `new`, a cast) hide nothing. An error that disappears otherwise starts from nothing if it comes back.
  - **What isn't followed:** warnings (a `todo()` is meant to stay a while), C0120 (a count of the messages not listed), and files of more than 50,000 lines.
  - A file's counts are kept under its path made absolute, so `x.crn` and `./x.crn` share them.
- **The nudge.** At **3** failed attempts, the error in `check`'s answer carries `stuck` with the count. `check`'s answer counts the stuck errors, and says once, in `stuckAdvice`, to call `manager` with the same `file`, and the same `text` if one was sent.
- **The tool.** `manager` takes the file (and `text`), and optionally `line` or `code`. Without them it covers the stuck errors, or every error if none is stuck, at most five, with the rest counted. With `line` or `code`, warnings are included. For each error it gives:
  - where the error is, with its line of code, message, notes, and the edits it has survived;
  - each fix the compiler offers, tried on a copy of the agent's file: the lines before and after, whether the error is gone, and how many errors are left. Where there is no fix, it says so.

  For each code once, it gives what `explain` gives: the meaning, the fix in words, a program from the corpus with what the compiler says about it, and the program fixed. To that it adds the spec section the rule comes from, as the spec has it.

  `quoted` says which fields are the agent's own file (`codeLine`, `before`, `after`) and which come from the compiler, so text in the file can't pass as the manager's.
- **Limits**, so one answer can't grow without end:
  - at most five errors, and two fixes each;
  - ten lines of a fix's before and after;
  - 200 characters of any line of the file;
  - no second check of a file over 256 KB to see whether a fix clears its error (the answer says it wasn't tried).
- **The spec link.** `docs/errors.md` gains a Spec column: a link to the section of the spec each code's rule comes from. `cairn`'s build reads the section from the spec itself, subsections included, so the two can't drift, and `explain` quotes it too. Writing the column found a rule the spec didn't state, C0302's: a `Main` that runs takes no parameters and returns `void` or `int` (decision 0021). The spec now says so. Six codes have a dash instead, because no rule of the language covers them:
  - C0116, C0118, C0119 and C0120 are limits of the compiler;
  - C0301 is code the compiler can't build yet;
  - C0399 is the compiler's own fault.

  A test fails on a broken link, and on any new dash.
- **Nothing outside.** The manager here is the compiler's own documents, not a model or a person: no network, no model call, read-only, the same answer every time.

## Why

- **"Your model writes" (decision 0032).** The nudge turns a loop of guesses into one call that carries everything the compiler knows. An agent doesn't have to know the tool exists: `check` tells it, and the connection's instructions say what `stuck` means.
- **Three.** The model benchmark (milestone 9) gave four tries per task, with feedback after each. An error that survives three attempts isn't yielding to the message alone, and a smaller number would interrupt an agent that is getting there.
- **Place, not message, and near, not anywhere.** The first version followed an error by its code and message and counted any edit to the file. The independent review showed both were wrong. An agent fixing four errors from the top saw the fourth, which it hadn't touched, marked stuck. Adding a second identical error above a stuck one moved the mark onto the new one. And an agent cycling through guesses at a member's name was never caught, since each guess changed the message. Following the place through the diff, and counting only nearby edits, fixes all three; each case is now a test. The re-check then found that one changed stretch, from the first edit to the last, made two edits far apart count against every error between them. Inside that stretch, a stuck count could also move to an untouched error with the same code. Hence the separate hunks, nearest matching, and an edit to an error's own line counting for that error alone; each of those is a test too. A third pass found filling `todo()` holes near an error counting against it, which is the very workflow the server recommends. It also found a line rewritten as a block losing its count, and re-indenting counting. Those became the rules on warnings, on added lines, on the only error of its code in a hunk, and on indentation.
- **A small `check`.** Agents call `check` after every edit, so a stuck error adds only its count, and the advice is said once. The bundle comes only when asked for, usually at about 5 KB.
- **Trying the fix on the agent's file** answers the question an agent can't answer cheaply itself: does the fix the compiler offers actually make this error go away, here? Its file isn't changed; the agent decides.
- **A column, not a guess.** Searching the spec for an error's words would find the wrong section often enough to mislead. One column is something a person can read and a test can check.

## Consequences

- `cairn mcp` has nine tools. `spec/05-ai.md` and `docs/agents.md` list `manager`.
- A new error code needs a Spec cell as well as its row and its corpus program (or a dash, and a change to the test that lists them).
- The counts live in the server: a new server starts from nothing, and a file the server forgets (it holds 64) takes its counts with it. Two agents sharing one server share its counts per file.

## Open

- Whether 3 is right, and whether it should be a setting, waits for evidence. The model benchmark can measure it once its tasks are hard enough to get stuck on.
- An attempt made far from the error isn't counted: an agent that keeps changing a declaration twenty lines up, to fix an error down here, isn't caught. Counting edits within the error's function would catch it, at the cost of counting fixes to other errors in the same function.
- Moving a function elsewhere in the file starts its errors' counts again: the diff sees the smaller of two swapped blocks as removed and added. Rare in a stuck loop.
- The compiler reports some errors away from where they're fixed: C0209 at the `match` while the missing case goes among the arms below, and C0213 at the closing brace of a function whose early path lacks a `return`. Attempts there aren't counted. Diagnostics that named the place to fix as well as the place of the error would let both count.
- One link per code: a code with several rules (C0229 covers interfaces and generic bounds) links to the main one, and a few link to the nearest section rather than one that states the rule (C0205, C0207, C0213). Where the spec doesn't state a rule the compiler enforces, the spec should be fixed, as it was for C0302.
- Saying whether each fix is certain or a guess (from Rust's `cargo fix`, on the roadmap) would let `manager` say how far to trust one.
- Phase 5's `uses Manager` is a separate design: escalating what a program may not decide itself, to a chain the host names.
