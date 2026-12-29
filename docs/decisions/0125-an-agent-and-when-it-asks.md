# 0125: an agent, and when it asks first

- Status: accepted (v0); it builds the first part of [chapter 5](../../spec/05-ai.md#tools)'s tools and agents, and holds [0033](0033-roadmap-after-phase-3.md)'s rule about text from outside until [0045](0045-ten-features-from-two-researches.md)'s item 2 replaces it; that `outside` has a default is superseded, from `0.2` on, by [0141](0141-what-0-2-breaks.md)
- Date: 2026-12-26

## Context

Phase 6's goal is an agent that uses tools and gives a typed answer, in 50 lines. What was open: what makes a function a tool, who runs the loop, and when a person is asked before a tool does something that can't be taken back. A tool's answer may hold a stranger's words, and a model can't be relied on to tell them from its instructions.

## Options for asking first

**A. The grant is enough,** as in code mode. A page can then have an agent do anything the program may.

**B. A yes for every call that changes something.** Safe, and so many questions that people stop reading them.

**C. Free until text from outside has come in, then a yes for each call that could change something.** Chosen by the maintainer on 26 December 2026. It is 0033's rule. 0045 called it blunt, since after the first page it asks every time, and plans tags that follow each value to where it is used. Those are a much larger piece of work and aren't built, so this rule holds until they are.

## Options for what running a tool costs

A tool's type doesn't say what the tool uses, so `cairn why` and the `uses` of whoever runs one could be wrong.

**A. Follow each value that may hold a tool,** and charge whoever reads one from outside itself. Built first, and taken out: three reviews in a row found values it didn't follow. A tool put in a list after the lambda over the list was made, one named in an outer lambda, one behind an interface or a `T`.

**B. Say it in the type,** `Tool uses Net`. A list of tools then has one type for all of them, the largest, and every function that hands tools on repeats it.

**C. A capability for running what a model picks.** Whoever runs an agent declares `Agent`, whichever tools it has, and whoever names a tool pays for what that tool uses, where it is named. Chosen. It is held by the rules every capability is held by, so there is nothing to follow and nothing to guess.

`Tool` was the obvious name and is taken: it covers every tool of every server ([0093](0093-code-modes-runner.md)), which is far more than an agent asks for.

## Decision

```cairn
/// Look up an order by its id.
[Tool]
Result<Order, NotFound> GetOrder(string id) uses Db.Read { ... }

let answer = await Agent.Run<Resolution>(ticket, tools: [GetOrder, Refund], outside: true, approve: call => Ask(call));
```

1. **`[Tool]` marks a function a model may be given.** Its name, its `///` comment, and a schema made of its parameters, by the rules an answer's schema follows. What a model can't be told or can't fill in is an error (C0316), and a tool without a comment a warning (C0317).
2. **Its name, where a `Tool` is wanted, is the tool.** Whoever names it there needs all it uses, as if they had called it.
3. **Running tools a model picks needs `Agent`,** beside `Llm`. `Agent.Run` declares both, so whoever calls it does, and so does the type of a function that does it. `Agent` says that a model decides what is done. It doesn't say what can be done: that is the `uses` of whoever named the tools, and the host grants each part by name. A question with no tools needs `Llm` alone.
4. **`Agent.Run<T>` asks, runs what the model calls, and asks again, up to `maxSteps` questions** (8 unless said). It gives a `T`, or `AgentError.StepLimit`, or `AgentError.Model` with the `ModelError`. The calls of the last step aren't made, since nobody would read what they gave. The model is asked for text until it calls no more tools. Then one more question, beside the `maxSteps`, asks for the `T` in its form, unless `T` is `string` or there are no tools. A provider that is given a form and tools lets the model do either at every step, and a form filled in is an answer: on its own API, Claude Haiku 5.5 filled one in with what it was about to do, twice, and once with nothing, before it had used a tool. In that last question it may still call one, since it is only then that it sees what the answer needs.
5. **Arguments are read strictly before anything runs.** Ones that don't fit, a tool that isn't there and a tool's own `Err` go back to the model as errors, and the run goes on.
6. **Text from outside** is in the conversation once a tool that may bring some has run, or from the start with `outside: true`. From then on, each call of a tool that could change something is given to `approve`, and made only if that gives `true`. Without `approve` it isn't made, and the model is told so. Calls that came in one turn are judged by what the model had read when it wrote them. An agent that a tool runs is part of its caller's conversation: it begins with what that one has read, asks its own `approve`, and what it reads its caller has read too.
7. **Which tools those are is read from `uses`, on the safe side.** One that uses only `Clock`, `Random`, `Env`, `Db.Read`, `Llm` or `Agent` changes nothing: what an agent inside a tool does is asked about call by call, in the same conversation. One that uses only those or `Db` brings nothing from outside. Any other does both: `Net` is the same word for reading a page and for sending a payment. The author can say otherwise: `[Tool(readOnly: true)]`, `[Tool(outside: true)]`. Where they say nothing, a tool is also what it comes to: it changes something, or brings something from outside, when any tool it calls says so, or when it gives a top-level value whose text wasn't written in the program. A list, a map, a record or an enum's case made of literals was.
8. **Every step is a question like any other:** it counts against the model's `calls` and `tokens`, and needs the same grant.
9. **A test replays the model's half and runs the tools for real.** A recording with an agent in it is version 2. Version 1 is still read, and still written where there is no agent. A question of an agent's is found by all that was said before it, so a tool that gives something else two steps earlier makes its answer stale. A test is given its answers one at a time, in the order it asked, so agents in a race end as they did when recorded, unless what decides the race is a tool that takes real time. Every test has `Agent`, as it has `Llm`: what its tools use is allowed by name as ever.

## How the parts meet

The loop is Cairn, in `Std.Agents`. The host has two more functions. `step(request)` is `ask`'s request with `tools` and `steps`, and an answer of `{text, calls, raw}`. `raw` is the model's turn as its provider wrote it, sent back unchanged, since a provider refuses one that was edited. `talk(what)` keeps whether text from outside is in the conversation, with the task that runs it and not in the loop: that is how an agent inside a tool finds its caller's.

What a tool comes to is read from the graph the compiler already has for state (C0295): what each function calls, through lambdas and values.

## Why

- **The loop is the program's own,** so a tool's `uses`, its panics and its cancelling are what they are anywhere else, and no host has to be trusted with them.
- **`Net` counts as changing something,** because a request can spend money and the compiler can't tell which do. Being asked once too often is the cheaper mistake.
- **A helper's conversation is its caller's,** because a job a model hands to a helper is made of what it read. With a conversation of its own, one yes to "hand this to the helper" was a yes to every payment the helper made, and a tool that needed no yes could pay with none.
- **A `false` from nobody is a no.** A program that forgot `approve` is safe, and its model says what it couldn't do.

## Consequences

- **After the first outside text, every changing call asks.** An agent that reads the web and writes a lot will ask a lot. That is the bluntness 0045 names.
- **A tool that only reads can still tell.** One that takes an address sends that address to whoever owns it, and a page can ask the model to put what it knows in one. The rule doesn't stop that; a grant that names hosts does (`Net(api.example.com)`).
- **A database's rows count as the program's own,** though strangers may have written them. A tool that gives such text back should say `outside: true`.
- `approve` sees the arguments with what can't be seen in them written out, so hidden characters show. A joiner between two letters of a script that spells with it, or inside an emoji, is left as it is: Persian and Hindi would be unreadable otherwise.
- **`uses Llm` still means a question and no more.** Code that was given tools and says only `Llm` can't run them.
- **`cairn why Net` finds where a tool is named, not where a model picks it.** `cairn why Agent` finds that. Between the two is a value, and the compiler doesn't say which tools are in it.
- **A project may already have a group of its own called `Agent`,** `capability Agent.Search : Tool;`, and its own names win. It keeps the group where it doesn't open `Std.Agents`, and is told of the clash where it does (C0279).
- **An `extern` is believed.** One that declares `uses Clock` and does more is a tool that only reads.
- **A panic in a tool ends the run,** as it does anywhere. 0033 wanted it told to the model; that needs a way to catch one, and Cairn has none.
- A tool's answer isn't cut to a size ([0054](0054-context-is-a-budget.md)), and old ones aren't cleared. A long run ends in `ModelError.TooLong` or at its limit.
- **OpenAI's newest models take tools only through its Responses API,** which isn't built. Through the OpenAI-style adapter, agents work with local servers, others that speak Chat Completions, and those of OpenAI's models that still take tools there.
- **An agent fits what 0120 allows a program that asks a model,** 160 KB unpacked and 60 KB compressed. The first one built was 167 KB. A program now carries only the library functions it can reach, and only the parts of the loader's bindings it has a use for, and the smallest agent is under 159 KB.
- A conversation a person joins is [0126](0126-a-conversation-that-remembers.md). There is no tool server yet.
