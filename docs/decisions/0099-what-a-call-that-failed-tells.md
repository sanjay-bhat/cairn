# 0099: what a tool's answer and a failed call tell the program, the host and the model

- Status: accepted (v0); it fills gaps in [0093](0093-code-modes-runner.md)'s runner and generated tools that three newcomers found ([0098](0098-agents-take-the-newcomers-test.md))
- Date: 2026-12-22

## Context

Three fresh agents used code mode from its package and pages alone. All three got it working. On the way:

- A refund tool that declared no output returned `{ ok: true }`. The money moved, and the program was told `Malformed`, since a tool that declared nothing was read as promising a text. It told the customer the refund had failed.
- A run whose calls ran out, or whose tools threw, ended `finished`, and the host had nothing to see that in but a trace it hadn't asked for.
- Each wrote its own code to turn errors into words for the model.
- A property that must be there and may be `null`, inside an argument, was left out when it was `None`, which the server refused. Choices, limits and formats inside a record weren't in its types at all, so a wrong status compiled and found nothing.

## Decision

- **A tool that declares no answer may give any.** A text comes as it is, anything else as its JSON text. It promised nothing, so nothing it gives is wrong.
- **`result.failures`** lists every call that failed, wasn't allowed, was past a budget, or had no answer when the run ended, with whether it reached the tool. It is there without a trace, and holds no answers.
- **`explain(result)`** is any result as text for the model: its errors with their fixes, a refusal, where it stopped and why, and the calls it had already made, since a model that doesn't know of them makes them again.
- **An argument that has to be able to say `null` inside an object is JSON text,** as other schemas without a Cairn type are. A record's `None` is left out when it is written, which is right for every property that may be missing.
- **What a schema says beyond a type is in the doc comments,** of parameters and of records' fields: the texts it may be, its range, its format, its default.

- **Nothing is called, asked or added to a result once its run is over.** A call that was still on its way when the run ended isn't made, so `failures` and `calls` are the whole truth when the host gets them.

## Why

- Reporting a call as failed after it was made is the worst answer there is: the natural next step is to make it again.
- A second record field kind for "missing or null" (as `Patch<T>` is) would put a rare server's habit into every model's reading.
- Choices as Cairn enums would be checked, not only read. They need enums that may gain cases, which [0096](0096-v0-1-ends-at-phase-5.md) lists as "if cheap": not built, so the comment is what there is.

## Consequences

- Files `cairn tools` wrote before this go on working, with the old reading; generating them again gives the new one. Pins are of the server's definition, so none changes.
- A tool that does declare its answer and gives another is still `Malformed`, after the call was made. The primer says such a call may have done its work.
- A tool's own error text reaches the program, `failures` and `explain`, word for word. A host whose errors can hold a secret has to clean them before it throws; the quick start and the threat model say so.
