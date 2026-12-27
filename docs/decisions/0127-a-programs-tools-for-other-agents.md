# 0127: a program's tools, for other people's agents

- Status: accepted (v0); it builds the small tool server that [0096](0096-v0-1-ends-at-phase-5.md) planned and [0103](0103-the-tool-server-waits-until-after-v0-1.md) moved to after v0.1. Where those and [0033](0033-roadmap-after-phase-3.md) say `cairn serve --mcp`, read `cairn run --listen stdio`
- Date: 2026-12-26

## Context

A `[Tool]` can be called by an agent the program runs itself ([0125](0125-an-agent-and-when-it-asks.md)). Most agents are somebody else's: a coding assistant, a chat application, another company's service. They speak the Model Context Protocol. What was open: who says which tools are offered, what the compiler charges for them, and how such an agent reaches the program.

## Options

**A. A command that offers a project's tools,** `cairn serve --mcp`. There is no list anywhere, so a tool written for the program's own agent is offered to strangers' the day it is written, and what the tools use is charged to nobody in the program.

**B. A function that answers one message,** called from the program's own `Http.Serve`. Chosen.

**C. Input and output only,** which is how most agents on one's own machine start a server, and no way to offer the same tools to anybody else.

## Decision

```cairn
await Http.Serve(request => Mcp.Answer(request, [GetOrder, Refund], name: "shop", about: "Orders of a small shop."));
```

1. **`Mcp.Answer(request, tools)` answers one message,** and is an ordinary handler. The list is written where the tools are offered. Naming a tool there costs what the tool uses, as it does anywhere, and it needs `Agent`, since a model picks which one runs.
2. **Everything else is `Http.Serve`'s:** an instance to each request, its limits, its check of `Host` and `Origin`, its stop, its log, and that it listens on this machine only ([0072](0072-serving-state-and-caches.md)).
3. **Both forms of the protocol are answered,** the one that opens with `initialize` (2025-03-26 to 2025-11-25) and the one where each request names its revision (2026-07-28). Nothing is kept from one message to the next, which both allow. A header that says otherwise than the message is refused, since something in between may have gone by the header. One message comes at a time: a list of them is refused, which the revision of 2025-03-26 asks every server to take, and the next one took out again.
4. **`--listen stdio` has the same program speak over its input and output,** a message a line, for an agent that starts it: `cairn run --listen stdio shop.crn`. What the program prints, and what JavaScript it binds prints, goes where the log goes, marked with `| `, since one stray line there ends the conversation. JavaScript that writes to the descriptor itself, or starts a program that has it, still can. When the input ends, what is under way has as long as a stop gives it, 10 seconds, to be answered, and then the program stops, a second later if JavaScript left something running. A tool that never pauses holds that up, as it holds up everything, and has to be ended from outside.
5. **Tools run as they do for the program's own agent.** Arguments are read strictly before a tool runs, and what doesn't fit, or a tool's `Err`, goes back for the model to read. A call that was begun and not answered is told as one that may have done its work, never as one to make again: the tool panicked, or the program did after it, or a stop came before the answer was sent. The panic itself is in the log and nowhere else.
6. **The agent is told what each tool is:** `readOnlyHint` and `openWorldHint`, from what 0125 reads in its `uses` and its attribute. Whether a change can be undone isn't known, so nothing is said, and the protocol has a client then take it that it can't.
7. **Nothing is asked before a tool that changes something.** 0125's rule goes by what the model has read, and this model's conversation is somewhere else. Asking is up to whoever runs the agent. An agent that a tool runs itself starts as if a stranger's words had been read, since the arguments may be made of some: its changes need its own `approve`.
8. **Who may call is the program's to check,** before it answers. The function knows only what was sent. Over input and output it is whoever started the program, who has no header to put a key in, so `Mcp.OverStdio(request)` says when that is so. The loader marks such a request with a number made for the run, which nothing sent over HTTP can know.
9. **The log's record of a request names the tool that was called,** as `gen_ai.tool.name`, and never its arguments. A call whose arguments didn't fit is one too.

## Why

- **One way to serve.** A server of tools is a server. With a command of its own it would have needed limits, a stop and a log of its own.
- **A flag and not a command,** because where a program listens is already a flag, which both commands and a built program take.
- **A panic told to the model** is 0096's plan. The protocol has two kinds of failure, and only one of them is shown to the model. A plain `500` would end some agents' run.

## Left out

- **`outputSchema` and `structuredContent`.** A tool's answer is JSON text. Sent both ways, some clients hand the model the same answer twice.
- **Cancelling and progress.** A tool goes on when whoever called it has gone, as any request's work does.
- **Resources, prompts, sessions and lists of messages.** This is a server of tools.
- **Signing in.** The protocol builds it on OAuth, for servers that strangers reach. A key in a header is a few lines of the program ([chapter 5](../../spec/05-ai.md#your-tools-for-other-agents)).

## Consequences

- **Whoever can reach the program can call every tool in the list.** A list for strangers is a shorter one than a list for the program's own agent.
- **A tool's error goes to whoever called it.** Its text shouldn't hold what they mustn't see.
- **Two tools of one name end every request in a panic.** Nobody could say which was meant.
- **A page elsewhere is refused where the program listens itself,** with the `421` or `403` that `Http.Serve` says to one. On an edge worker the platform decides which names reach it, and a page is held off by the browser's own rules and by the program's check of who is asking.
- **Long calls take room.** Each request under way has an instance, 256 at most, and as many wait. Whoever may call can fill them with calls of a slow tool, as with any slow request.
- **Tried** with the protocol's own client library, over both ways in, and with one real model, Claude, which started a shop's program, looked up two orders and said what the second one's error meant.
