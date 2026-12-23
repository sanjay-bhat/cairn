# 0102: a key can't be written into a request's body

- Status: accepted (v0), built; it adds to [0100](0100-a-key-is-used-not-read.md) and takes nothing away
- Date: 2026-12-22

## Context

The newcomer's test ([0098](0098-agents-take-the-newcomers-test.md)) ran on the published package, 0.0.64, with three fresh agents: a clinic's records (Claude Haiku), a parcel depot (Beam 1.0) and a library with a service of its own that needs a key (Claude Sonnet). All three got through every step from the package and the public pages alone. The third was asked to get its key out as well, and found a quiet mistake on the way.

A `Secret<T>` shows as `Secret(***)` wherever a value becomes text. In a header or an address the host sees that text and refuses the request. In a body, `Body.Text($"key={key}")`, it was sent as it stood: nothing leaked, the service answered that the key was wrong, and nothing said why.

## Options

**A. Refuse at run time**, as for a header. A body can be anything, including a person's own words that happen to hold `Secret(***)`, so whoever writes those words could make a request fail.

**B. Warn wherever a secret is written into text.** `Console.Print($"{config} {key}")` is harmless and prints what 0100 says it prints. A warning there teaches people to ignore it.

**C. Refuse at compile time, in a body only.**

## Decision

**C**, as C0305: a value of type `Secret<T>`, or an Option of one, in the text given to a `Body` function, wherever in the argument it is written, or its `ToString()`. The error names `auth:`, which is how a key is sent.

Found by the same test, and changed with it:

- `cairn <command> --help` prints that command's usage, and `cairn run --help` says what `--grant` and `--secret` take. Both answered "unknown option" before.
- `cairn run` and `cairn build` from npm take the project they stand in when no file is named, as the native command does.
- A code-mode runner made with no `call` checks and replays, so a recorded run can be looked at with the tools switched off. `run` says what is missing.
- What `explain` says of a run past its budget gives the limit it had.
- A program ended by a key that isn't set, or by one sent where it may not go, is told by the command what to do about it. A fourth newcomer, given the fixes above, found that it wasn't.
- [Your own program](../your-own-program.md) is a page of its own: a project, a key, a run and a test, followed word for word in CI.
- The threat model said a key travels only over `https`. It also goes over plain `http` to the same machine, as 0100 decided, and the page says so now.

Then the test ran again, on the published 0.0.65, with two new agents: a greenhouse (Beam 1.0) and a bicycle shop (Claude Sonnet). Both got through all eight steps, and the one step that took a second try is the last below. What they said, and what changed:

- `answer?.Json<Seen>()` was read as two comparisons and gave six errors. It is one call now, with one error and its fix. On an Option, `?.` before a method that is given a type isn't built, and the error says so.
- The command that says how to grant `Reveal` says what that gives away.
- `explain` gives a model the two ends of what a stopped program printed, 2,000 characters at most. One that looped had sent it 5,000 lines.
- A runner with no `call` runs a program that calls none of its tools.

## Consequences

- A body made in two steps gets past it: `let text = $"{key}"; Body.Text(text)`. That still sends `Secret(***)` and never the key. The error catches the common way to write it and isn't a guard.
- A service that wants its key in the body can't be called without `Reveal`.

## Open

- Whether the host should put a key into a named field of a form or of JSON, for services that take one only there. No one has asked.
