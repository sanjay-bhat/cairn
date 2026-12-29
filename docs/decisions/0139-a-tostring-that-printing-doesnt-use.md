# 0139: a `ToString` that printing doesn't use is warned of

- Status: accepted (v0); it changes nothing in [0015](0015-printing-and-equality.md), whose rule it tells people about; its warning is an error from `0.2` on ([0141](0141-what-0-2-breaks.md))
- Date: 2026-12-29

## Context

A type chooses its own text with `public string ToString()` (0015). One without `public` is a method like any other: `p.ToString()` calls it, and `$"{p}"` and `Console.Print(p)` don't. Nothing said so. It turned up while the list of what `0.2` has to break was made ([0138](0138-the-road-to-1-0.md)).

It isn't only untidy. A common reason to write a `ToString` is to leave a field out:

```cairn
record Login(string User, string Password) {
    string ToString() => $"login of {User}";
}
```

Printed, that shows the password, and the author has seen `login.ToString()` do the right thing. A `Secret<string>` shows `Secret(***)` either way, and most people begin with a `string`. It goes for a type whose interface asks for a `string ToString();` as well.

## Options

1. **Let one without `public` count too.** Then the two agree. A program that builds today would print something else, which no `0.1.x` may do ([what v0.1 promises](../promises.md)).
2. **Refuse it.** That breaks a program too.
3. **Warn, with `public` as the fix.** Breaks nothing, and says it where it is written.

## Decision

The third, now. A `ToString` with no parameters and a body that gives a `string`, in a record, an enum, a class or an interface, and without `public`, gets the warning C0322. The fix writes `public`.

One written `private string ToString()` gets none: whoever writes the word says that it is meant.

The fix is offered and not made by itself, since it changes what the program prints.

## Why

A warning is what a `0.1.x` may add, and it reaches a person or a model while the line is still on the screen. `private` is a way to answer it that is part of the language already, so nothing is needed to turn it off.

## Consequences

- `0.2` still has to choose between the first two options. Its list has two neighbours of this one now: a `CompareTo` counts without `public`, where a `ToString` doesn't; and a record that holds a function, which can't be printed, passes for one that can if it has a `ToString` of either kind.
- One program of the corpus has such a method on purpose, and its expected messages have the warning.
