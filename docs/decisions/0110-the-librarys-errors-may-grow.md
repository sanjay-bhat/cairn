# 0110: the library's errors may grow

- Status: accepted (v0); it settles one of the questions [0108](0108-additions-belong-in-0-1-x.md) left open
- Date: 2026-12-23

## Context

A `match` handles every case of an enum, so a case added to `HttpError` breaks every program that named them all. 0108 therefore made a new case wait for `0.2`. The plans for the database and the AI library both came back asking for room: what can go wrong with a server, a database or a model isn't a list that is ever finished, and waiting for a `0.2` is a lot to ask for one more line in it.

It has to be settled before v0.1.0, since asking programs for a catch-all afterwards breaks them.

## Options

**A. Leave it.** A `match` names every failure and the compiler says which one was forgotten. A new failure waits for `0.2`, or is squeezed into a case it doesn't fit.

**B. A catch-all is needed for the library's errors,** as Rust needs one for an enum marked `#[non_exhaustive]`.

**C. A new attribute,** so that any package can say it of its own enum. Wanted once there are packages. It would be a promise about an attribute, made in the week of a release, for one user.

## Decision

The maintainer chose **B** on 23 December 2026.

1. **Outside the library, a `match` on one of its errors needs an arm that takes what it doesn't name**: `_`, or a name, or `Err(e)`. An error of the library's is an enum of the standard library whose name ends in `Error`: today `HttpError`, `EnvError`, `CryptoError` and `ToolError`.
2. **Without one it is C0209**, with a fix that adds it, and a note that says why when every case of today is named. A pattern that has to match (`let CryptoError.BadKey(why) = ...`) is C0226.
3. **The arm is reachable,** so there is no C0228 for writing it after every case.
4. **A new case in a library's error is an addition,** and goes into `0.1.x`. A new field in a case that exists is not.
5. **Nothing changes for a program's own enums,** whatever they are called, nor for the library's enums that aren't errors.

## Why

- **The catch-all is where an unknown failure belongs.** A program that has decided what to do with a failure it has never heard of is better off than one that hasn't been asked.
- **The name says it.** A rule that hung on an unseen mark would have to be looked up for each type.

## Consequences

- **The compiler no longer points at a library error a program forgot,** once it has its catch-all. That is the price, and it is paid only for the library's errors.
- The database and the AI library can ship with the errors they know about.
- When packages come, they need a way to say the same of their own enums (option C).
