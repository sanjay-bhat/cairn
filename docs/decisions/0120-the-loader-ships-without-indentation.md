# 0120: The loader ships without its indentation, and an AI program may be 160 KB unpacked

- Status: accepted (v0); it raises one number of [0007](0007-size-budget.md)
- Date: 2026-12-25

## Context

[0007](0007-size-budget.md) lets a typical program that asks a model be 60 KB compressed and 150 KB unpacked. `examples/08-ai-triage.crn` asks one since [0114](0114-asking-a-model.md). It was 43 KB compressed and 173 KB unpacked: fine to download, 23 KB over once it is there. Nearly all of it is the loader, the JavaScript beside the module: asking brings the client for HTTP, streams, retries, the guard that keeps a key out of what the program can read, and two providers' formats.

## Options

1. **Raise the ceiling to 175 KB.** Nothing to build, and a budget that moves whenever it is reached.
2. **Minify the loader.** The smallest. It needs a minifier the project trusts in every build, or one written here, and an error inside the loader would name `a.b` on line 1.
3. **Leave the indentation out,** and raise the ceiling by what is still missing.

## Decision

The third. The maintainer chose it on 25 December 2026.

- **A program's loader has no indentation,** as it had no comments and no blank lines before. Every line of code is still a line, with its own names, so a stack trace that points into it can be read. No string in the loader spans lines, which a test holds, so leaving out what a line starts with changes nothing it does.
- **The unpacked ceiling for a typical AI program is 160 KB.** The 60 KB it may be compressed stays, and so do hello world's and the compiler's budgets.

| | Before | After |
|---|---|---|
| Hello world, unpacked | 43 KB | 39 KB |
| A program that asks a model, unpacked | 173 KB | 155 KB |
| The same, compressed | 43 KB | 41 KB |

## Why

What a visitor waits for is the download, and that was always inside its budget. The unpacked ceiling is there to notice growth, so it should sit just above what the program is: 5 KB of room says so the next time something large comes in.

## Consequences

- The loader is harder to read where it lands, in a project's build folder. The one to read is in the repository.
- The next part that asking a model needs has to fit in 5 KB, or take something out.
