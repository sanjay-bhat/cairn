# 0097: a host can be asked before each call, and the run's clock waits

- Status: accepted (v0); it settles how a person approves a call before `Manager` exists, which [0096](0096-v0-1-ends-at-phase-5.md) put in the npm preview
- Date: 2026-12-22

## Context

A grant says which tools a program may call, not whether this call is a good idea. [Decision 0093](0093-code-modes-runner.md) left that to `Manager`, and [0096](0096-v0-1-ends-at-phase-5.md) moved `Manager` past v0.1, on the ground that a host owns the function that makes each call and can ask a person there.

It could, badly. The run's time went on while the person read, so a 30-second budget gave them 30 seconds; the program was told the tool failed, with no word that someone had said no; and if the run ended while they thought, a late yes still made the call.

## Options

1. **Leave it to the host's `call` function**, and have it tell the runner to stop the clock.
2. **An `approve` function given to a run**, asked before each call.

## Decision

The second. `run(code, { grant, approve })`:

- **It is asked before each call that the grant and the budget of calls allow**, with the server, the tool, its capability, the step, and the arguments as the JSON text that will be sent. A call past its limit is refused without asking, so a program can't wear a person down.
- **Only `true` is a yes.** `false`, any other value and an error are a no. A string is the reason. The program gets `ToolError.Failed("not approved: ...")`, which it can handle like any failure.
- **What is shown is what is sent.** Every invisible character in the arguments is written as its escape, which is the same JSON value: the model wrote that text, and a person is about to rely on reading it.
- **While a call waits, the clock counts only the time the program is busy.** Not simply stopped: a program could ask in one task and loop in another, for as long as the person took. The worker's own event loop says how long it was idle.
- **A yes that comes after the run has ended calls nothing.**
- **A recorded no replays as a no**, and a replay asks nobody.
- **Waiting has no limit of its own.** How long to wait is the host's to decide, by answering.

## Why

- Asking is part of running, so the runner should know it is happening: only it can stop the clock and drop a late yes.
- A host that asks about some tools and not others writes one `if`. A list of tools that need a yes would be a second grant to keep in step with the first.
- Failing closed costs a host that returns `1` a confusing minute. Failing open costs someone their database.

## Consequences

- `approve` joins `RunOptions`, typed. `calls` in a result counts calls made, so one that was refused isn't in it.
- Inline, there is no clock to stop; the rest holds.
- `Manager` keeps what this doesn't do: code that asks for something outside its grant, and a chain that asks a stronger model before a person.
