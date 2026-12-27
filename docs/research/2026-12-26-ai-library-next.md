# What would make the AI library, and the database with it, the reason to pick Cairn

*An independent agent's report, 26 December 2026, kept as it was handed back. Nothing in it is decided or built.*

**Answer.** Don't add breadth. Build one story nobody else can tell: *an agent that can only touch its customer's rows, because the compiler says so; a change that waits for a yes as long as it takes, and happens once; and a free test in which the model has been taken over.* Build order: 1, 3, 2.

- **Why now:** in LangChain's survey (1,106 answers, Nov-Dec 2026), 33% name security and compliance as their top blocker, up from 16% [1].
- **Who is close:** BAML now calls itself a programming language. Its tools are ordinary functions with `///` comments. Its page shows no permission system, durable runs as a prototype and a sandbox as proposed [2].

**A gap to close first.** Today a `[Tool]` can't be told whom it works for. I ran `cairn check` with the debug binary already in `target/`, on small programs in a scratch folder:

| Attempt | Result |
|---|---|
| An opaque `Customer` or `Db` parameter | Refused, C0316 |
| A lambda holding the customer | Refused, C0316 |
| A top-level value set for each request | Refused, C0295 |
| `GetOrder(string customer, string id)`, the model filling in the customer | **No errors** |
| No customer in the SQL at all | **No errors** |

No promise is broken, but on a server with signed-in users the natural program lets a letter read another customer's orders. The threat model doesn't mention it. Add a sentence there now.

## 1. The three that matter most

### 1. A tool that knows whom it works for, with its SQL held to that person's rows (both libraries)

**What.** The program fills some of a tool's parameters and the model never hears of them. A migration says whose a table is, and a statement that touches it without that owner doesn't compile.

```sql
-- owner: orders.customer Customer
create table orders (id text primary key not null, customer text not null, status text not null) strict;
```
```cairn
/// Cancel one of the customer's orders.
[Tool]
async Result<long, DbError> CancelOrder(Db db, Customer me, string id) uses Db
    => await db.Execute($"update orders set status = 'cancelled' where id = {id} and customer = {me}");

let chat = Chat(tools: [CancelOrder with { db = db, me = me }], model: "smart");
```
The spelling is open.

**Already adopted, and new.** Filled parameters are G-4 (0072), unbuilt; they should come first of everything. I'd bind them where the tool is named, not with `context:` on the agent:
- a missing one is then a compile error;
- it works for `Mcp.Answer` too;
- it should need little or no loader, since the compiler already makes the tool's value.

The owner check is new. It needs no following of values, which three reviews got round (0125). `Customer` is opaque, so no model can make one, and the type carries the proof.

**Who does it.**
- LangChain [3], Pydantic AI [4] and the AI SDK [5] pass such values beside the prompt. None of the pages I read checks that a tool uses them.
- OWASP's 2026 list says to run tools in the user's context, and to authorise in logic rather than in the model [6].
- A 2025 demonstration had a ticket make an assistant copy out private tables, because its role bypassed row rules [7]. SQLite has no row rules at all.
- UrFlow (2010) [8] and STORM (2021) [9] checked such policies when compiling. STORM put the trusted code under 1% of the application, but needed refinement types and annotations. Take the narrow case only.

**Cost.** Medium: `check/tool.rs`, the tool's value, the SQL checker, one migration comment.

**Main risk.** Tables owned through another (order lines) and admin reports. Start with tables that hold the owner's column, and give reports a named exception that `cairn why` lists. A `Customer` made from an unchecked header is still believed.

**Worked if.** Both "no errors" programs above are refused, and deleting the owner condition from any statement of a sample service is always an error.

### 2. A yes that can come tomorrow, and a change made once (both libraries)

**What.** A question can end as "waiting for a yes", be put in the database, and go on days later in another process. A tool that uses only `Db` runs in the same transaction that saves its answer, so a crash can't do it twice or lose it.

```cairn
let chat = (await Chat.In(db, "ana-42", tools: [CancelOrder with { db = db, me = me }]))?;
let asked = await chat.Text(letter, outside: true, later: true);
if (asked is Err(AgentError.Waiting(calls))) { /* show them to somebody */ }

// The next day, in another process, after the same Chat.In:
let reply = await chat.Answer(yes: [callId], by: staff.Name);
```

The rows are also the audit trail: tool, arguments, who said yes, when, what it gave.

**Who does it, and what they learned.**
- OpenAI's SDK [10], Pydantic AI [11] and the AI SDK [12] all pause and resume. **All three say an approved call can run twice after a crash** and tell the author to add idempotency keys.
- LangGraph reruns the whole step from its start on resuming [13].
- DBOS solves it for database writes by saving the checkpoint in the same transaction [14].

**Why Cairn could do better.** `uses` tells the compiler which tools touch only the database, so "once" can be promised for exactly those, by name. Everything else keeps today's honest "may have been done".

**Sooner than `[Durable]`, and instead of it for now.** A saved conversation already is the state, so nothing is replayed and no code has to match an old history.

**Cost.** Medium twice; ship the pause first.
- It touches `agents.crn`, the saved format (a version 2, written only where a call waits) and a `_cairn` table.
- The pause itself must fit a conversation's last 1 KB. `Chat.In` weighs only on programs that call it, since a program carries what it reaches.
- "Once" needs idea 1: the `Db` a tool is given becomes the transaction. A tool that opens its own would wait for itself.

**Main risk.** A yes given to stale facts. Run exactly the saved arguments, let a yes be used once, and let it lapse if the tool's parameters changed.

**Worked if.** Killing the process at every wait, a thousand times, leaves each change made exactly once.

### 3. A test in which the model has been taken over

**What.** `[Hostile]` replaces the model with a stand-in that calls any tool with any arguments: values its types allow, ids seen in the conversation, ids in the test's rows. The tools run for real on the test's own database, and the test says what must still be true.

```cairn
[Hostile(runs: 500)]
test "whatever the model does, Ben's order stays as it was" {
    let db = (await Db.Open()).Unwrap();
    (await db.Execute($"insert into orders (id, customer, status) values ('A-1', 'ana', 'new'), ('B-1', 'ben', 'new')")).Unwrap();
    let _ = await Help(db, Customer.Of("ana"), "Cancel my order", approve: _ => true);
    let ben = (await db.First<Status>($"select status from orders where id = 'B-1'")).Unwrap();
    Assert.Equal(ben, Some(Status("new")));
}
```

A failing run is cut down and written as a recording, so `[Replay]` keeps it for good.

**Evidence.**
- "The Attacker Moves Second" broke 12 published defences, most over 90% of the time, though most had reported near zero [15]. Testing with a list of known attacks measures the list. Assume the attack worked.
- `approve: _ => true` is a realistic person. Anthropic says users approve 97% of prompts, and paid testers caught 13.6% of planted dangerous commands [16] (its own study).

**Who does something like it.**
- Tigera swaps in a hand-written stand-in that makes malicious calls, since real models won't make them reliably [17].
- Pydantic AI's `TestModel` calls every tool, benignly [18].
- MT-Atlas confirmed 416 exploit paths across 20 agents by chaining tools [19].

I found nobody generating hostile calls against a real test database.

**Why Cairn.** The parts exist: each tool's schema, a fresh database for each test, real tools, and a hook where a test answers for the model. No key, no money, nothing in a shipped loader.

**Cost.** Small to medium: the test runner only.

**Main risk.** A pass read as proof. It should say "500 runs found nothing". It says nothing about whether the agent is any good.

**Worked if.** It finds the missing owner in the programs above within seconds, and catches holes planted by a reviewer.

## 2. Smaller ones

- **`Llm.Extract<T>`, sooner, with enums and bools only (small).** Reading a stranger's text through such a type needn't set the "outside" mark, so fewer calls ask. Microsoft's FIDES ranks types by how much an attacker can say through them, and warns that this still trusts the choice made [20]. Compiler work, almost no loader. Leave numbers out at first: an amount or an id is a number.
- **Let the provider clear old tool results (small).** This is new evidence on 0054, whose own clearing breaks signed thinking. Anthropic's `clear_tool_uses` works on its side, needs no change to the saved history and never invalidates thinking [21]. It is beta, Anthropic only, and clearing rewrites the cache. It eases "a conversation only grows".
- **Cases judged by their rows, run several times (small to medium).** τ-bench grades an agent by the database at the end, and counts whether all of k tries succeed [22]. Anthropic advises 20 to 50 cases from real failures, judged by outcome [23]. A test here nearly does this. **A warning for Phase 7:** evals run from recordings test your code, not the model. Say so, and keep live runs a paid command.
- **Full-text search in checked SQL (medium).** One 2026 study found keyword ranking (BM25) best past about 10 million tokens, ahead of vectors and of agents searching files [24]. Node 24.20's SQLite has FTS5; I ran it in memory. Two traps: a stray quote in the search text is an error, so words must be escaped, and triggers are refused, so the host must keep the index in step. No loader cost for programs without it.
- **OpenAI's Responses API (medium).** Not special, but your own gaps list says its newest models can't use tools here. For those users nothing above matters until this exists. The loader's size is the hard part.
- **Streamed text (small to medium).** Already planned. Do plain text, and leave half-finished typed values until somebody needs them.

## 3. What not to do

- **Tags that follow each value, as 0045 has them.** A tag can't cross a model: once it has read a stranger's text, everything it writes is suspect. FIDES says so, and Microsoft's shipped version marks the whole run, as your rule does [20][25]. Theirs treats an unlabelled tool as trusted; yours fails safe. Keep the rule, and shrink what sets it off with `Extract` and idea 1.
- **`[Durable]` by replay now.** Large, and changed code against old histories is its known pain. Idea 2 covers most of the need.
- **An injection detector, or a second model that judges calls.** See [15]. It costs a call each time and can't be promised.
- **Selling "a person is asked" as the main defence.** See [16]. It is the last one.
- **Handing a model SQL.** [7] is what that looks like. Leave `Sql.Check` unbuilt.
- **Vectors now.** SQLite's own extension was at 0.7 in July 2026, and loading one opens a door your authorizer keeps shut.
- **A memory framework, agent graphs, a trace viewer.** Declined before; nothing I read changes that.
- **OpenTelemetry's model conventions as a promise.** They have just moved to another repository [26]. Export them, promise nothing.
- **Racing BAML on features.** It shipped at least six releases between 20 September and 20 November [2].

## 4. What I couldn't verify

- Most pages were read through a summarising tool, so check quotes before publishing them.
- STORM came through a rough text extraction. UrFlow and [15], [19], [22], [24] are abstracts or search results only.
- That nobody has built idea 3: I searched twice, no more.
- [7] was a demonstration. One site calls it a real incident; Supabase says no customer was hit.
- BAML's changelog mentions a "new effect system" (3 December). I couldn't find the post. Watch it: that is your ground.
- The current status of OpenTelemetry's conventions, and of SQLite's vector extension: its page wouldn't load, and 0.7 is from a forum post in search results.
- Sizes and costs are estimates; I built nothing. No size check covers an agent with a database, so measure one before idea 2.

## 5. Sources

All read 26 December 2026. No fact here rests on memory; designs and costs are my judgement.

1. langchain.com/state-of-agent-engineering?report=2027: blockers
2. boundaryml.com and /changelog (0.26.0, 20 Nov 2026): BAML
3. docs.langchain.com/oss/python/langchain/runtime: values for tools
4. pydantic.dev/docs/ai/tools-toolsets/tools-advanced: the same
5. ai-sdk.dev/docs/ai-sdk-core/tools-and-tool-calling: the same
6. genai.owasp.org/llm2026/llm032026-excessive-agency: authorisation
7. generalanalysis.com/blog/supabase-mcp-blog (July 2025, reviewed Oct 2026): the ticket attack
8. adam.chlipala.net/papers/UrFlowOSDI10: checked policies
9. usenix.org/conference/osdi21/presentation/lehmann (PDF from cseweb.ucsd.edu): the same
10. github.com/openai/openai-agents-python, docs/human_in_the_loop.md: pausing, repeats
11. pydantic.dev/docs/ai/tools-toolsets/deferred-tools: the same
12. ai-sdk.dev/v7/docs/agents/workflow-agent: the same
13. docs.langchain.com/oss/python/langgraph/interrupts: reruns
14. dbos.dev/blog/co-locating-workflow-state-with-your-data (15 June 2026), docs.dbos.dev/typescript/tutorials/transaction-tutorial: once
15. arxiv.org/abs/2510.09023 (USENIX Security 2026): adaptive attacks
16. claude.com/blog/auto-mode-default-in-claude-code (7 Aug 2026): approvals
17. dev.to/tigeraio, "How to Stub LLMs for AI Agent Security Testing and Governance" (2 Apr 2026): stand-in model
18. pydantic.dev/docs/ai/api/models/test: `TestModel`
19. arxiv.org/abs/2603.12614 (revised 20 Dec 2026): chained tools
20. arxiv.org/html/2505.23643v2: FIDES
21. platform.claude.com/docs/en/build-with-claude/context-editing: clearing
22. arxiv.org/abs/2406.12045: τ-bench
23. anthropic.com/engineering/demystifying-evals-for-ai-agents (9 Jan 2026): evals
24. arxiv.org/abs/2607.26497 (July 2026): search at scale
25. devblogs.microsoft.com/agent-framework/fides (20 May 2026): labels as shipped
26. opentelemetry.io/docs/specs/semconv/gen-ai/gen-ai-agent-spans: moved

From the project: chapters 5 and 8, decisions 0045, 0054, 0072, 0113 to 0115, 0120, 0125 to 0127, the threat model, promises, Phase 6's plan and the research table. I changed nothing in it.
