# 0133: a line for each call, and what it cost

- Status: accepted (v0)
- Date: 2026-12-28

## Context

An agent that ran overnight and stopped leaves two questions: what did it do, and what did it cost? Cairn could answer neither. The log says what the program chose to say. The crash trail ([0075](0075-crash-trails-receipts-and-checked-proofs.md)) had log calls and web requests, and its record promised that models, tools and the database would come with their phases, which they hadn't. The tokens a model reported were counted against the run's limit and then forgotten.

Decision [0131](0131-phase-7-plan.md) makes this the phase's second milestone, before the evals, since an eval's report is made of the same numbers. A model call's price is the provider's, and changes when the provider likes.

## Options

**For what a line holds.** Everything, as most tracing products do and then offer to hide some of it, or names and numbers alone. A prompt is a customer's words. A file that has them needs the care the database gets, and a file made to look into a fault gets sent around. Names and numbers. Chosen.

**For where it goes.** Into the program's log, to a tracing service, or to a file somebody asks for. The log is the program's own voice, and is often off or sampled. A service means a key, an address and a format that others are still changing. A file is there on the first day, and a host written in JavaScript can be handed the lines and send them where it likes. Chosen.

**For prices.** A table shipped with Cairn, prices asked for over the network, or the project's own. The first is wrong the week after a release and looks right. The second is a request nobody asked for. Chosen: the project writes them, and where it doesn't, a line has tokens only.

**For a run that dies.** Write the file as the run ends, or each line as its call does. The first loses the trace of exactly the runs that need one. Chosen: each line at once.

## Decision

```console
$ cairn run --trace calls.jsonl
$ sed -n '7,11p;$p' calls.jsonl
{"n":6,"at":"2026-12-28T18:13:44.422Z","llm":"default","model":"claude-demo","ms":155,"tries":2,"cacheWrite":200,"in":1000,"out":50,"cost":0.0015,"ended":"tools"}
{"n":9,"by":8,"at":"2026-12-28T18:13:44.580Z","db":"update","table":"claims","rows":1,"ms":1,"ended":"ok"}
{"n":10,"by":8,"at":"2026-12-28T18:13:44.580Z","db":"select","table":"claims","rows":0,"ms":0,"ended":"ok"}
{"n":8,"by":7,"at":"2026-12-28T18:13:44.578Z","db":"transaction","ms":5,"ended":"ok"}
{"n":7,"by":6,"at":"2026-12-28T18:13:44.577Z","tool":"PayClaim","changes":true,"ms":7,"ended":"ok"}
{"total":38,"ms":253,"in":8800,"out":950,"cacheWrite":1400,"costUnknown":1,"cacheRead":7200,"cost":0.01452,"exit":101}
```

The sixth question asked for `PayClaim`, which saved one row in a transaction. Then the program crashed.

1. **`cairn run --trace <file>` adds a line of JSON to the file for each call as it ends:** of a model (`llm`), a tool (`tool`), the database (`db`), an address (`http`) and a file (`fs`). A built program takes the same option. Whoever runs a program that makes no such call is told so, and no file is made.
2. **Every line has** `n`, its number in the order the calls began; `at` and `ms`; `ended`; and `by`, the number of the call it was made for: a tool's is the question whose answer asked for it, and what a tool or a transaction did is the tool's or the transaction's. A line of a served request has its `trace_id`, the one its log records have.
3. **A line holds names, times, counts and how it ended.** A model's has its name in the project, its model, how many times it was tried, and its tokens; a tool's its name and whether it can change something; the database's the kind of statement, its tables and how many rows; an address's the method, the host, the status, and the host it was sent on to where there was a redirect; a file's what was done, the granted folder as the grant writes it, and how many bytes. **What was asked, answered or saved is in none, nor the path of a file or an address, a query, a header or an error's words.** A tool the model made up is `null`, since its name is the model's. **A host is the one name in a line that the project may not have written:** a page or a model can give a program an address, and the line says which host it had.
4. **`ended` is `ok`, or why not.** A model's is `answer` or `tools`. A tool's is `failed` where it gave an `Err`, or `unknown`, `unfit` (its arguments don't fit) or `not allowed` where it never ran. A transaction's is `undone`. An error is its name, `TimedOut`. What was cut off is `stopped`, and so is a transaction whose database went as it was being saved, since nobody knows then whether it was. What was done in a transaction keeps its own `ok` when the transaction is undone: the transaction's line, which its `by` leads to, says what became of it. A tool server ([0127](0127-a-tool-server.md)) has no line for a call of a tool it doesn't have, since nothing of the program's was asked.
5. **A model's price is in `cairn.toml`,** in dollars for a million tokens: `price = { in = 1.00, out = 5.00, cacheRead = 0.10, cacheWrite = 1.25 }`, the last two where the provider charges them apart. `--model` takes it as `price in=1,out=5`. A line then has its `cost`. Cairn ships no prices.
6. **A cost that can't be known is `null`, and the total says how many.** It can't where a kind of token that was used has no price, where a try failed in a way that may have been charged for or was cut off, and where the provider didn't say what it used, or said something that doesn't add up. A guess would be read as a number.
7. **The first line says a run began,** and the last what it came to: how many calls, how long, the tokens, the cost and the exit code. A run that is killed has no last line. A file that is there already is added to if it is a trace, and refused if it is anything else. It is made for its owner's eyes (mode 600), and for one run at a time: two at once would mix their lines, and nothing in a line says which run it is of.
8. **The program can't read its trace, write to it or remove it, nor can its next run.** A trace inside a folder the run was granted is refused before anything runs, whichever way its path goes there. One whose name, or a folder's on the way, starts with a dot is let by, since no program reaches those or sees them ([0132](0132-files-arguments-and-input.md)).
9. **A host is handed the lines:** `instantiate({ trace: (line) => ... })`. What it does with one changes nothing for the program.
10. **A crash's trail has the same calls,** with or without `--trace`, as 0075 promised. The report at a terminal shows the last twelve.

## Why

- **`by` is what makes it a trace.** "The database was written to" is a log. "The third question's answer asked for `PayClaim`, which wrote to `claims`" is what somebody needs at nine in the morning. The host knows it already: it is what runs the tool.
- **Written by the host, not the program.** A program that could write its own trace could leave something out, and an agent that has been talked into something is such a program.
- **Written at once.** A line in the file cost 16 microseconds, measured over 20,000 looks at a file that took 130 each without it (the maintainer's laptop, 28 December 2026). Handed to a host, it cost nothing we could measure. A question to a model takes a second.
- **Names are safe because the project wrote them.** Models, tools, tables and folders are in the source. The one that isn't is a web address's host. A program only reaches those it was granted, but one that was refused is named too, since that is a line somebody will look for, and an address can come from a page the model read. So a host may hold what whoever wrote the address put there. It is cut at 260 characters, and an address that isn't `http` or `https` has none.

## How we know

`tests/traces/claims.mjs` runs an agent that answers six questions, pays two claims and is stopped from paying others, reads a letter, asks for a tool that doesn't exist, and then crashes. Its trace is compared with one written out by hand, line for line, with its cost. The word "hush" is in every question, answer, row, file name, address and invented tool, and nowhere in the trace. The same script kills a run in the middle, cuts a line short, points `--trace` at the project's settings, its database and a folder it was granted, and tries to read and change the trace from inside. `kinds.mjs` has the ways a call can end: a transaction inside one that is undone, a tool given up on, an answer read as it comes and left early, a host that is a secret, a price that is missing. It then takes each of 25 parts out of the shipped loader and expects itself to fail. `host.mjs` has two programs at once, requests, and a tool that breaks. Both commands run the first, and Node, Deno and Bun the last.

No real model was asked for any of this.

## Consequences

- **An AI program was too big for it at first.** The smallest conversation had 4,175 bytes to spare of 163,840 ([0120](0120-the-loader-ships-without-indentation.md)), and the trace takes about 6,500. The rest of the room came from functions of the loader's that such a program never calls: reading a number, a buffer's bookkeeping, `ToBytes`, number formats, a failed assertion's report, searching and trimming a `string`. Each is now left out of a program that doesn't import it, which saves 3,759 bytes. The limit stays, and the smallest conversation has 1,064 bytes left.
- `Std.Agents` tells the host when a tool begins and ends, and why one didn't run.
- An OpenAI-style answer's cached tokens are counted apart, as its usage says them. The run's limit counts what it did before.
- The lines' fields aren't promised yet ([docs/promises.md](../promises.md)). The evals are the first thing to read them.

## Open

- Prompts and answers in the trace, for whoever asks for them. The plan said "unless asked for", and nobody has.
- OpenTelemetry's names for these. They weren't settled when this was written, and a host can turn a line into them.
- What a program's own JavaScript does isn't in a trace: an `extern` is code that Cairn knows the name of and nothing else.
- Recorded answers in `cairn test` make no line. The evals decide what they show.
