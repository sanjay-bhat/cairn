# 0054: Context is a budget

- Status: accepted (v0)
- Date: 2026-12-06

## Context

The maintainer: context matters a great deal to an agent, and it is expensive; can Cairn do something about it?

It is expensive twice over, for the two kinds of agent Cairn serves:

- **A coding agent writing Cairn** reads code before it changes it. Whole files go into its context to change one function, and most of what it reads is never used.
- **An agent written in Cairn** sends its whole conversation with every call. A `Chat` of n turns has sent about n²/2 turns' worth of input by its end, every old tool result included, and a large tool result is paid for again on every later call.

Three proposals from the feature research (decision 0045) are about this, and are validated here: A-M4 (prompts that use the providers' caches), A-M5 (a token budget for context, and compaction) and B-L2 (code mode as Phase 6's demonstration).

### What the sources say

Read on 6 December 2026.

- **Caching pays.** "Don't Break the Cache" (arXiv 2601.06007, January 2026) measured prompt caching on agentic tasks across OpenAI, Anthropic and Google: 41–80% lower cost and 13–31% less time to the first token. LangChain's account of caching in its deep agents (June 2026) found 49–80% and adds that explicit markers are needed on Anthropic and Gemini only; OpenAI caches on its own. Both say the same thing about failure: any change in the fixed opening of a prompt breaks the cache for everything after it. A-M4's figure holds.
- **How a cache works, on one provider.** Anthropic's documentation: up to four markers (`cache_control`); the prefix runs tools, then the system prompt, then the messages; nothing under a minimum length is cached (512 tokens on the 5.5 models); an entry lives five minutes unless an hour is asked for. Writing one costs 1.25 times the input price for five minutes and twice it for an hour; reading one costs a tenth, or less on the newest models. So a marker after text that changes on every call costs more than no marker.
- **Context is a budget.** Anthropic's "Effective context engineering for AI agents" (29 September 2025) calls context a finite resource with diminishing returns, and names three ways of managing it: compaction, structured notes, and sub-agents with their own context. Clearing old tool results is the lightest form of compaction. A-M5's source holds.
- **Builders feel it.** Alibaba's agent developer survey (1,906 answers, its own survey) has 60% naming state and context degrading between agents as their first problem.
- **Code mode.** Cloudflare's post on code mode for MCP (20 February 2026) puts the 2,500-odd endpoints of its API behind two tools, one to search them and one to run code against them in a V8 sandbox: about 1,000 tokens of tool definitions in place of 1.17 million, 99.9% fewer. B-L2 said it was marked experimental; the post doesn't say so. The figure measures tool definitions, not a whole task.
- **Cairn's own benchmark** (`bench/models/`, 3 December 2026): five models passed 93–100% of the 30 tasks on the first try, with and without `cairn mcp`. The roadmap built code mode only "if the Phase 3 benchmark shows models write Cairn well enough"; on these tasks it does.

## Decision

Five parts. The first was built at once; the maintainer chose the other four from the options below.

### 1. For coding agents: `context`, and answers that fit a budget

`cairn mcp` gains `context` (Phase 4 milestone 4): pointed at a function, type or member, it hands over what changing it needs, in one answer and in place of the files around it. That is its whole text; then the signature and doc comment of each declaration of the project it uses, without their bodies; then each place that uses it, tests apart. It is filled in that order until a budget in tokens is spent (`budget`, default 2,000), and `notShown` counts what didn't fit. On `examples/12-shop`, `Total` comes back in about 200 tokens.

The rule it sets: **an answer of `cairn mcp` that grows with the project is bounded, and says what it left out.** `references`, `outline` and `interface` take the same `budget` in milestone 4.

### 2. A conversation's budget (A-M5)

`Chat` and `Agent` take `context:`, the most tokens one call may send; by default the model's own window less the reply's `maxTokens`. A conversation knows its size: each reply says exactly how many tokens its call read, so only what was added since is estimated. `chat.Tokens` reads it.

When the next call would go over:

1. **Old tool results are cleared**, oldest first, until it fits. Each becomes one line saying which call it was and that its result was cleared; for a tool that writes (decision 0045 works that out from its `uses`), the line says it already ran, so the model doesn't call it again to see it. A result from the step in progress is never cleared. No model is called, and clearing is recorded, so a replay clears the same.
2. **Then, if it still doesn't fit, `Err(ModelError.ContextTooLong(tokens, limit))`**, unless the code asked for compaction. `compact: true` on the `Chat` or `Agent`, or `chat.Compact(keep: 20_000)` at any time, summarises the older turns into one message through `Llm.Ask<Summary>`. That call is recorded, its cost counts against the `Llm` grant's budget, and the summary carries the tag of the least trusted text it read (decision 0045's tags), so text fetched from outside doesn't come back as the conversation's own.

A context budget is not a grant's budget (chapter 3): a grant limits what a run spends in all; this limits the size of one call. It needs no capability syntax.

| Option | Cost |
|---|---|
| **Clear old tool results, then a typed error; compaction when asked** (chosen) | A long-running agent has to write `compact: true`, and stops for size where Claude Code would carry on |
| Compact automatically, the summary keeping its trust tag | Never stops for size; a model call nobody wrote, and it needs the tag design first |
| Clear, then compact automatically, as Claude Code does | A summary of fetched text reads as trusted history, and its cost is spent unasked |
| A typed error only | Every agent loop writes the same clearing code |

### 3. Caches, placed by the adapter (A-M4)

- **The adapter sends the fixed parts first:** the tools' definitions, then the system prompt, then the conversation. It puts the cache markers where its provider wants them: after the system prompt, and at the end of the conversation so the next turn reads the history from the cache. On a provider that caches on its own it puts none, and none on a prefix under the provider's minimum.
- **A warning when a run-time value breaks it.** The compiler knows which text is fixed: literals, top-level `let` constants (decision 0039) and `embed`. A system prompt that puts a value computed at run time (the date, an id) before fixed text of at least a thousand tokens gets a warning saying so, with the number of tokens the cache can't reuse. It has no fix: moving the value changes what the prompt says, which is the programmer's call. The code is numbered when it is built.
- **An override:** `cache: Cache.Hour` for an agent that waits longer than five minutes between calls (for a person's answer, say), `cache: Cache.None` to send no markers. `Cache.Auto` is the default.
- **Cached tokens are counted.** A reply's usage says how many tokens were read from the cache and how many written to it, the money budget counts each at its price, and Phase 7's report per run shows how much the cache saved.

| Option | Cost |
|---|---|
| **Automatic, with the warning and the override** (chosen) | Less control than writing each marker; the override covers what it misses |
| Marked by hand, as the raw API does | A forgotten or misplaced marker loses money silently; a marker means different things to different providers |
| Automatic, with no warning | The commonest way to break a cache stays invisible |

### 4. Tool results cut by their type (A-M5)

A tool result going to a model has a limit in tokens: `[Tool(maxTokens: 2_000)]`, or by default a tenth of the context budget of the conversation it goes into. Over it, the result is cut by its type, so what is sent still reads as that type:

- a list keeps its first items that fit, and a note says how many more there were;
- a string is cut, with a note of how much was left out;
- a record cuts its lists and strings, the largest first;
- a result that still doesn't fit (a record of many small fields) isn't sent: the model gets a tool error saying how large it was and asking for less.

Only a model's call is cut; code calling the same function gets the whole value. The trace records the whole result and the cut.

| Option | Cost |
|---|---|
| **Cut by its type** (chosen) | Something is left out; the note says what |
| Kept by the host, fetched by a handle | Nothing lost, but every agent gains a tool to page with, and the design is larger |
| Not cut | One large result can fill the whole context |

### 5. Code mode moves into Phase 6 (B-L2)

Code mode is Phase 6's demonstration, no longer something after Phase 7. A model given typed tools writes a small Cairn program that calls them. The host checks and compiles it (the compiler already runs as WebAssembly), returns its errors with their fixes as `check` does, and runs it with a grant narrower than the caller's, a budget and a recording. The model reads the signatures it needs in place of every tool's definition, and the values passing between the calls stay in the program, out of the context. What it is built on arrives first: grants, budgets and record and replay in Phase 5, and MCP servers as typed tools in Phase 6. Its tools and its limits are designed in Phase 6's design round.

| Option | Cost |
|---|---|
| **In Phase 6, as its demonstration** (chosen) | Phase 6 grows |
| After Phase 7, as the roadmap had it | The clearest showing of the line waits a phase |

## Why

- **Both halves of the line** (decision 0032). `context` and code mode are about "your model writes": less to read, and what it reads is what it needs. No unasked model call and the summary's tag are about "your product can safely run". A product runs with no one watching. Claude Code compacts on its own because a person sees it happen.
- **What only Cairn can do.** The cache warning needs to know which text is constant, and TypeScript can't tell a constant string from a computed one. Cutting a result so that it still reads as its type needs the type. Running a model's program with a narrower grant needs grants.
- **Clearing before summarising.** Clearing costs nothing and loses only what the model can ask for again. Summarising costs a call and loses what the summary leaves out, so it is the program's choice.

## Consequences

- Milestone 4 has `context` (built) and a `budget` on `references`, `outline` and `interface`.
- Chapter 5 gains `context:`, `compact:`, `chat.Compact` and `chat.Tokens` on conversations, `cache:`, and `[Tool(maxTokens:)]`, and lists `context` among `cairn mcp`'s tools.
- The roadmap's Phase 6 gains the context budget, the caches, cut results and code mode; Phase 7 loses code mode and its report per run shows the cache.
- `docs/research/README.md` marks A-M4, A-M5 and B-L2 adopted, with this record.

## Open

- How a summary carries its trust tag: designed with the tags in Phase 6.
- Whether a conversation's default budget should be below the model's window, since the guide's diminishing returns begin well before it is full: decided with evals in Phase 7.
- Counting: four characters to a token is crude, and some providers count for free. Which to use before a call is decided with the adapters.
- Code mode's tools and limits: Phase 6's design round.
