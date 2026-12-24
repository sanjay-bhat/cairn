# 0118: What the package tells a newcomer is true, and stays true

- Status: accepted (v0)
- Date: 2026-12-24

## Context

A TypeScript developer (an agent with the public package and pages, and nothing else) tried v0.0.68. They built what they were asked to, and twelve things got in the way. The habits they brought are decision [0117](0117-one-error-for-anothers-habit.md). The rest were ours: the edge starter installed Cairn from GitHub and not from npm; the website had no description of the language; types written once fell behind the program and TypeScript passed what it shouldn't; an unknown member "couldn't be compiled yet", as if it were planned; and `using Std.Banana;` was accepted.

## Decision

1. **A starter gets `cairn-lang` from npm**, at the exact version that made it.
2. **The language is one page** ([docs/language.md](../language.md)), for someone who knows TypeScript or C#. The package carries it, and the website has it beside the reference, the guides and every error code, each also as Markdown, with an `/llms.txt` that lists them. Its code is compiled on every change.
3. **The Vite plugin keeps the types beside a Cairn file true.** By default it writes `pricing.crn.d.ts` again when the program has changed; `types: "check"` fails the build where one is behind, for CI; `types: false` leaves them alone. A file Cairn didn't write is never overwritten.
4. **A name that doesn't exist is told apart from one that is planned.** An unknown `using` under `Std` is C0240, as decision [0051](0051-the-standard-library-list.md) said it would be; a planned one is C0301. A member another language has is answered with Cairn's name for it, and offered as a certain fix only where it means the same.
5. **`createRunner({ tools: {} })` is allowed**: a model's program that reaches nothing is still worth running.

## Consequences

- A build with Vite writes a file into the source folder. It is the file `cairn types` writes, and the plugin says so when it replaces an old one.
- A program that said `using Std.Collections;` checked before and doesn't now. The error says to take the line out.
- `cairn init --agent` is still only in the native command, since what it writes sends an agent to commands npm's package doesn't have.
