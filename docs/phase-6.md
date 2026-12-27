# Phase 6 plan: a database, then the AI library

v0.1.0 is out. It runs a model's program under a grant and a budget, and it can't remember anything or ask a model a question without writing HTTP by hand. Phase 6 opens with those two, and grows into the roadmap's goal: **a tool-using agent with typed output in 50 lines.**

Everything here goes out in `0.1.x` releases ([decision 0108](decisions/0108-additions-belong-in-0-1-x.md)), so nothing [promised](promises.md) breaks.

| Milestone | Delivers | Done when |
|---|---|---|
| **M1. The database** | `Std.Db` with SQLite: queries checked against the project's migrations when compiling, `Db.Read` held by SQLite itself, transactions, `cairn db migrate`, a fresh database for each test ([decision 0113](decisions/0113-sqlite-first-and-smaller.md), [chapter 8](../spec/08-databases.md)) | Someone follows [the guide](database.md) from an empty folder to a service that keeps its rows, changes its tables and is backed up. A script does, on every change |
| **M2. Asking a model** | `Llm.Ask<T>`: a typed answer or a typed error, two adapters, limits in calls and tokens, and tests that answer from a recording ([decisions 0114](decisions/0114-asking-a-model.md) and [0115](decisions/0115-recorded-answers.md)) | A program asks a real model, under a limit, and its test runs offline from what was recorded |
| **M3. Tools, chats and agents** | `[Tool]` under its function's permissions, the small tool server that left Phase 5, conversations and the agent's loop ([chapter 5](../spec/05-ai.md#tools)) | A tool-using agent with typed output in 50 lines |
| **M4. Whose rows** | A tool is given what only the program has, a `Db` or who is asking, and the model isn't told; a migration says whose a table's rows are, and a statement that doesn't say whose it means doesn't compile ([decisions 0128](decisions/0128-what-a-tool-is-given-by-the-program.md) and [0129](decisions/0129-tables-with-an-owner.md)) | A help desk whose model has been taken over reaches the customer's own orders and nobody else's |

The phase ends with a security audit and a readiness score, as every phase from 4 on does ([docs/audits/README.md](audits/README.md)). Phase 5's score was 56 of 100, and [Phase 6's](audits/phase-6-readiness.md) is 59. [Its security audit](audits/phase-6-security.md) found nothing critical, two High, one Medium and two Low, all fixed.

## Status

| Milestone | Status |
|---|---|
| M1. The database | Built and reviewed (25 December 2026), on Node 24.20 or later. What the fresh agent found is fixed ([decision 0121](decisions/0121-what-the-database-keeps-of-its-tables.md)). A slow statement is stopped since v0.1.2 (26 December 2026), reviewed twice more ([decision 0123](decisions/0123-a-statement-can-be-stopped.md)) |
| M2. Asking a model | Built and reviewed, released as v0.1.1 and tried on Anthropic's own API with a paid key (25 December 2026): every kind of type, five failures, and tests replayed offline from what was recorded. Asked again the same day, 270 answers of 270 were right: the nine recorded questions, five times each, of Claude Haiku 5.5, Sonnet 5.6 and Opus 5.6, through both adapters, the OpenAI-style one at Anthropic's compatible address. That one hasn't met OpenAI's own servers |
| M3. Tools, chats and agents | Built and reviewed, released as v0.1.3 (26 December 2026). The agent: `[Tool]`, `Agent.Run<T>` with both providers, a yes before a changing call once outside text is in ([decision 0125](decisions/0125-an-agent-and-when-it-asks.md)), and tests that replay it. [The example](../examples/09-ai-agent-tools.crn) is one in under 50 lines. A conversation that remembers, and can be put away and taken out again: `Chat` ([decision 0126](decisions/0126-a-conversation-that-remembers.md)). Reviewed by four fresh agents, whose findings are fixed. A small shop's agent and conversation have been tried on Anthropic's own API (26 December 2026): Claude Sonnet 5.6 did all of it right, and asked before it cancelled an order once a letter was read; Claude Haiku 5.5 now and then answered before it had used a tool, once with an empty record, because Cairn held it to a form from the first question. Text is asked for as text now, and a form only when the model is done. With each of those changes in, what it was made for was right every time: five letters answered as text, and eleven answers as a record. The tool server: `Mcp.Answer` offers a program's tools to any agent that speaks the Model Context Protocol, over HTTP or its input and output ([decision 0127](decisions/0127-a-programs-tools-for-other-agents.md)). Claude has used one. Reviewed by two fresh agents, whose findings are fixed |
| M4. Whose rows | Built (27 December 2026) and reviewed by a fresh agent, who reached another customer's rows in three ways and got a tool run without a yes in a fourth. All four are closed. A second one reached nobody's rows, and found a tool run without a yes that v0.1.3 has too, which is closed as well. [The help desk](../examples/18-help-desk/) is run with a stand-in for a model that tries for another customer's order, and random statements, which now try the first three as well, are held to the real SQLite |

## Known gaps

- **Four slow queries at once hold up the rest,** until each is stopped after 10 seconds ([the guide](database.md#11-one-slow-question), [decision 0123](decisions/0123-a-statement-can-be-stopped.md)). On Deno and Bun, where the database isn't promised, nothing stops one.
- **Deno, Bun, edge workers and browsers have no database.** Postgres isn't built.
- **An agent has about 2 KB left** of what a program that asks a model may be unpacked ([decision 0120](decisions/0120-the-loader-ships-without-indentation.md)), and a conversation 300 bytes.
- **A table has one owner,** and owning is all there is: no clerk who may read and not change, no row that is both a shop's and a customer's.
- **A conversation only grows.** Nothing of an old one is cleared yet, so each question costs more than the last.
- **OpenAI's newest models can't use tools here.** They take them only through its Responses API, which isn't built.
- **A model can't be asked for an `Instant`.** It is asked for a `string`, and `Instant.Parse` reads it.
- **What a call cost in money isn't known,** only its tokens. A limit is in tokens for the same reason.
