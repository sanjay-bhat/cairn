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

- **It is asked before each call that the grant and the budget of calls allow**, with the server, the tool, its capability, the step, and the arguments as the JSON text that will be sent. A call past its limit is refused without asking, so a host that sets `budget.calls` bounds how often a person is asked. Without one, a program can ask as often as its steps and time allow.
- **Only `true` is a yes.** `false`, any other value and an error are a no. A string is the reason. The program gets `ToolError.Failed("not approved: ...")`, which it can handle like any failure.
- **What is shown is what is sent.** The runner reads the arguments and writes them again as one text, which is shown, recorded and sent. A call isn't made, and nobody is asked, when its arguments name a property twice, or hold a whole number past 2^53 or any number past what a `double` holds: two readers of such a text read two things. An argument the program writes as JSON itself has to be one JSON value, so it can't add another argument. Every character that can't be seen, or that a terminal acts on, is written as its escape, which is the same JSON value: the model wrote that text, and a person is about to rely on reading it. (The first cut showed the program's own text and sent what JavaScript read of it; the milestone's review had a person shown one address and another sent.)
- **While a call waits, the clock counts only the time the program is busy.** Not simply stopped: a program could ask in one task and loop in another, for as long as the person took. The worker's own event loop says how long it was idle.
- **A yes that comes after the run has ended calls nothing**, and neither does one that comes when its time is already spent.
- **A recorded no replays as a no**, and a replay asks nobody. Two tasks can ask at once and be answered in either order, so a trace keeps the order answers came in, and a replay gives them in it.
- **Waiting has no limit of its own.** How long to wait is the host's to decide, by answering.

## Why

- Asking is part of running, so the runner should know it is happening: only it can stop the clock and drop a late yes.
- A host that asks about some tools and not others writes one `if`. A list of tools that need a yes would be a second grant to keep in step with the first.
- Failing closed costs a host that returns `1` a confusing minute. Failing open costs someone their database.

## Consequences

- A tool whose ids are whole numbers past 2^53 can't be called with them as numbers. The usual MCP client is JavaScript and would have changed them silently; such a server should take them as strings.
- The trace's version is 2: each call says whether it was made, and when it was answered.
- `approve` joins `RunOptions`, typed. `calls` in a result counts calls made, so one that was refused isn't in it.
- Inline, there is no clock to stop; the rest holds.
- `Manager` keeps what this doesn't do: code that asks for something outside its grant, and a chain that asks a stronger model before a person.
