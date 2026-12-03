# 0037: A Result left unused is a warning

- Status: accepted (v0)
- Date: 2026-12-03

## Context

Cairn has no exceptions: a function that can fail returns a `Result`, and the error travels only as far as code carries it. Until now, a call whose `Result` nothing used compiled without a word:

```cairn
Result<void, SaveError> Save(Note n) uses Fs { ... }

void Close(Note n) uses Fs {
    Save(n);   // if this fails, nobody hears about it
}
```

That is the easiest way to lose a failure, and it is a mistake models make: they write the call, as they would in a language with exceptions, and move on. Rust marks `Result` `#[must_use]` and warns at the same place; the maintainer asked for the same, when reviewing what Cairn could take from Rust.

## Options

**A. A warning.** The program still builds; the warning says where an error would be lost, and how to keep it.

**B. An error.** Stricter. But a warning already stops an agent that reads `cairn check`'s output, a deliberate drop is common enough in scripts and tests to be worth only a word, and an error would make the compiler refuse code that does nothing wrong.

**C. Warn about `Option` too.** It would catch `First();` with nothing taking the value. But dropping an `Option` is ordinary (`list.RemoveLast();` to drop the last item, `queue.PopFront();`), so it would be a warning people learn to ignore, and a warning people ignore is worse than none.

## Decision

**A, for `Result` only.** A statement whose value is a `Result` gets warning C0238: the value and any error in it are thrown away. The warning names three ways to keep it:

- `?`, which passes the error on. It is offered as a fix only where it compiles as it stands: in a function that returns a `Result` with the same error type.
- `match`, or `is Err(e)`, which deals with it there.
- `let _ = ...;`, which drops it on purpose and says so.

A `Result` whose type isn't fully known (`Err("x");` alone) already has its own error (C0234) and gets no warning as well.

## Why

- **"Your model writes" means catching what models get wrong.** A model trained mostly on languages with exceptions writes `Save(n);`. The warning, with `cairn mcp` returning it as JSON, puts the fix in front of it.
- **One way to drop a result on purpose.** `let _ = ...;` already exists; the warning makes it the way to say "I mean to ignore this".

## Consequences

- No program in the repository was affected, apart from one that already had an error on the same line.
- A function returning `Result<void, E>` now has to be used. That is the point.
- The warning is not yet given for a `Result` returned by a lambda whose value is dropped (`items.ForEach(x => Save(x))`). It could be, once the checker knows which function parameters discard what their lambda returns.

## Open

- Whether `cairn fix` (on the roadmap for Phase 4) applies the `?` fix by itself, or marks it as one to confirm: it changes where an error goes.
