# 0114: `Std.Ai` starts with two questions and one error

- Status: accepted (v0); it replaces the sketch in [chapter 5](../../spec/05-ai.md) where they differ
- Date: 2026-12-24

## Context

[A plan](../research/2026-12-23-ai-library-plan.md) compared chapter 5 with what providers offer now. The maintainer accepted its recommendations on 24 December 2026. It is built after the database, for a `0.1.x`.

## Decision

1. **`Llm.Ask<T>` and `Llm.Text`,** and one error, `ModelError`. Streaming, tools, chats, agents and evals follow, each on its own.
2. **`Std.Ai`'s types may grow in `0.1.x`:** a program may not `extend` them, and `ModelError` needs a catch-all ([0110](0110-the-librarys-errors-may-grow.md)).
3. **A program names a model by the host's name for it** (`model: "fast"`). Which model that is, its key, its address and its limits are in `cairn.toml` and nowhere else. Cairn ships no list of models or prices.
4. **Limits are calls and tokens, not money.** Prices have tiers and dates, so a sum would be wrong. A call is counted before it is sent, with the most it may answer.
5. **Two adapters:** Anthropic's Messages, and Chat Completions as OpenAI, local servers and many others speak it.
6. **A schema comes from the type,** and only a shape every provider takes: no maps, no type that holds itself. What isn't taken is a compile error.
7. **Every `0.1.x` reads the recordings an older one made.** A recording is paid for.

```toml
[llm.fast]
model = "anthropic/claude-haiku-5-5"
key = "ANTHROPIC_API_KEY"
calls = 100
tokens = 500000
```

## How the parts meet

The host's module is `cairn:llm` with one function, `ask(request)`, where `request` is JSON: `{"model":"fast","prompt":"...","system":"...","schema":{...} or null,"maxTokens":16000,"timeoutMs":300000}`. The answer is the text the model gave. A failure is an error whose `name` is `ModelError`'s case and whose message is what the case carries, as JSON.

**Each try counts as a call, and a question that may have been received isn't sent twice.** The host asks again, at most twice, only when no connection was made, so nothing was sent, or when the provider itself answered with a status that says to: 429 with a wait, 500, 502, 503 or 529. A connection that drops after the question went out may have been answered, and paid for: it is `Unreachable`, and its tokens stay spent. One that was never made gives its tokens back, and is still a call.

**A key goes unencrypted only to `localhost`, `127.0.0.1` and `[::1]`.** And a run that grants `Env(NAME)` where `NAME` holds a model's key doesn't start: the program would read what `Llm` keeps from it.

## Why

- **A key never reaches the program,** and neither does the wider `Net`: `uses Llm` says what a function does, and a grant names the models.
- **A small surface is what can be promised** while providers change theirs every few months.

## Consequences

- No temperature: a current provider refuses any value. No effort, caching or price either, since no two agree.
- A model can still answer with something false that fits the type.
- The adapters hold keys and count what is spent, so they get a review of their own. It had an answer's text cleared of keys again once its parts are joined, a model's name held to letters, digits and `. _ - : / @ + ~`, and a wait longer than a `Duration` holds given as the longest it does.
