# 0125: an agent, and when it asks first

- Status: accepted (v0); it builds the first part of [chapter 5](../../spec/05-ai.md#tools)'s tools and agents, and holds [0033](0033-roadmap-after-phase-3.md)'s rule about text from outside until [0045](0045-ten-features-from-two-researches.md)'s item 2 replaces it
- Date: 2026-12-26

## Context

Phase 6's goal is an agent that uses tools and gives a typed answer, in 50 lines. What was open: what makes a function a tool, who runs the loop, and when a person is asked before a tool does something that can't be taken back. A tool's answer may hold a stranger's words, and a model can't be relied on to tell them from its instructions.

## Options for asking first

**A. The grant is enough,** as in code mode. A page can then have an agent do anything the program may.

**B. A yes for every call that changes something.** Safe, and so many questions that people stop reading them.

**C. Free until text from outside has come in, then a yes for each call that could change something.** Chosen by the maintainer on 26 December 2026. It is 0033's rule. 0045 called it blunt, since after the first page it asks every time, and plans tags that follow each value to where it is used. Those are a much larger piece of work and aren't built, so this rule holds until they are.

## Decision

```cairn
/// Look up an order by its id.
[Tool]
Result<Order, NotFound> GetOrder(string id) uses Db.Read { ... }

let answer = await Agent.Run<Resolution>(ticket, tools: [GetOrder, Refund], outside: true, approve: call => Ask(call));
```

1. **`[Tool]` marks a function a model may be given.** Its name, its `///` comment, and a schema made of its parameters, by the rules an answer's schema follows. What a model can't be told or can't fill in is an error (C0316), and a tool without a comment a warning (C0317).
2. **Its name, where a `Tool` is wanted, is the tool.** Whoever names it there needs all it uses, as if they had called it.
3. **`Agent.Run<T>` asks, runs what the model calls, and asks again, up to `maxSteps` questions** (8 unless said). It gives a `T`, or `AgentError.StepLimit`, or `AgentError.Model` with the `ModelError`. The calls of the last step aren't made, since nobody would read what they gave.
4. **Arguments are read strictly before anything runs.** Ones that don't fit, a tool that isn't there and a tool's own `Err` go back to the model as errors, and the run goes on.
5. **Text from outside** is in the conversation once a tool that may bring some has run, or from the start with `outside: true`. From then on, each call of a tool that could change something is given to `approve`, and made only if that gives `true`. Without `approve` it isn't made, and the model is told so. Calls that came in one turn are judged by what the model had read when it wrote them.
6. **Which tools those are is read from `uses`, on the safe side.** One that uses only `Clock`, `Random`, `Env`, `Db.Read` or `Llm` changes nothing. One that uses only those or `Db` brings nothing from outside. Any other does both: `Net` is the same word for reading a page and for sending a payment. The author can say otherwise: `[Tool(readOnly: true)]`, `[Tool(outside: true)]`.
7. **Every step is a question like any other:** it counts against the model's `calls` and `tokens`, and needs the same grant.
8. **A test replays the model's half and runs the tools for real.** A recording with an agent in it is version 2. Version 1 is still read, and still written where there is no agent.

## How the parts meet

The loop is Cairn, in `Std.Agents`. The host has one more function, `step(request)`: `ask`'s request with `tools` and `steps`, and an answer of `{text, calls, raw}`. `raw` is the model's turn as its provider wrote it, sent back unchanged, since a provider refuses one that was edited.

## Why

- **The loop is the program's own,** so a tool's `uses`, its panics and its cancelling are what they are anywhere else, and no host has to be trusted with them.
- **`Net` counts as changing something,** because a request can spend money and the compiler can't tell which do. Being asked once too often is the cheaper mistake.
- **A `false` from nobody is a no.** A program that forgot `approve` is safe, and its model says what it couldn't do.

## Consequences

- **After the first outside text, every changing call asks.** An agent that reads the web and writes a lot will ask a lot. That is the bluntness 0045 names.
- **A tool that only reads can still tell.** One that takes an address sends that address to whoever owns it, and a page can ask the model to put what it knows in one. The rule doesn't stop that; a grant that names hosts does (`Net(api.example.com)`).
- **A database's rows count as the program's own,** though strangers may have written them. A tool that gives such text back should say `outside: true`.
- `approve` sees the arguments with what can't be seen in them written out, so hidden characters show.
- **A panic in a tool ends the run,** as it does anywhere. 0033 wanted it told to the model; that needs a way to catch one, and Cairn has none.
- A tool's answer isn't cut to a size ([0054](0054-context-is-a-budget.md)), and old ones aren't cleared. A long run ends in `ModelError.TooLong` or at its limit.
- **OpenAI's newest models take tools only through its Responses API,** which isn't built. Through the OpenAI-style adapter, agents work with local servers, others that speak Chat Completions, and those of OpenAI's models that still take tools there.
- **An agent is larger than what 0120 allows a program that asks a model.** One that only asks is what it was, 155 KB unpacked. The smallest agent is 165 KB, 45 KB of it to download: the loop and the reading of calls add 10 KB. So it has a ceiling of its own, 170 KB unpacked and the same 60 KB compressed, which the site's build holds the smallest one to.
- There is no conversation a person joins (`Chat`) and no tool server yet. They are the milestone's next steps.
