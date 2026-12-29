# 0135: answers read as they are written

- Status: accepted (v0)
- Date: 2026-12-28

## Context

An answer of four sentences takes a model three or four seconds, and one that looks things up first takes ten. Until now a Cairn program waited for all of it. `Http.Serve` has sent a page an answer in parts since [0083](0083-streamed-answers.md), and `Std.Http` reads one, but `Std.Ai` had nothing to put in it: [Research R](../research/2026-12-26-ai-library-next.md) proposed it (R-8), and [0131](0131-phase-7-plan.md) left it to the milestone that would need it. The film recommender does: somebody types a sentence, and should see the answer begin.

It should also say what the answer cost. The trace ([0133](0133-traces-and-costs.md)) has that, for whoever runs the program, and the program itself couldn't ask.

## Options

**For what a part is.** The provider's own events, passed on; or text, with everything else kept back. The events differ between providers and between months, and a program that reads them is written for one of them. Text, chosen.

**For how an answer that fails is told from one that is over.** An exception, which Cairn doesn't have. A last call that says how it went, which is easy to leave out, and then half an answer is taken for a whole one. Or each part a `Result`, so that a failure is the last thing the loop is given and has to be looked at to get at the text. Chosen.

**For typed answers.** `Ask<T>` could give a record that fills up. Half a record isn't a value of its type, and nothing a program could do with it is safe until it is whole. Not built.

**For a type added to a namespace that programs have open.** `ChatPart` and `LlmUsed` are new names in `Std.Agents` and `Std.Ai`, and a program that declares its own would have stopped building, which [the promises](../promises.md) rule out: "your own names win over new ones". Prefixes nobody would write, or a rule that the program's own declaration wins. Chosen, for every name added from now on.

## Decision

```cairn
await foreach (part in Llm.Stream("Three sentences on tides.")) {
    match part {
        Ok(text) => yield ServerEvent(text),
        Err(why) => Log.Warn("the answer broke off", error: why),
    }
}
```

1. **`Llm.Stream(prompt)` gives a `Stream<Result<string, ModelError>>`,** with `Llm.Text`'s settings. Each `Ok` is the next piece of the text. **An `Err` is the last item, and without one the answer is whole.** So an answer cut off at `maxTokens` gives its words and then `Err(CutOff)`, where `Llm.Text` gives only the error.
2. **`chat.Stream(prompt)` gives a `Stream<Result<ChatPart, AgentError>>`:** `Text(text)`, or `Tool(name)` when a tool starts. A tool's arguments and its answer aren't in it, since a program that shows a visitor what its agent is doing shouldn't show them what it read. `ChatPart` may gain cases in a `0.1.x`, so a `match` on it needs `_`. What the conversation keeps is what `chat.Ask` would have kept.
3. **The question is asked when the first part is waited for,** and leaving the loop ends it: the connection is closed, and the provider stops writing. What was written by then is paid for.
4. **An answer isn't asked for twice once it has begun.** Before the first part, a provider that is too busy is waited for as it is for `Llm.Text`. After it, the program has shown somebody the beginning. A provider that says "too busy" as the first thing in an answer it has already called a success is waited for too: nobody has seen a word yet. Any other failure said there is the one its status would have been, and no wait mends it, so it isn't asked again.
5. **No key gets out in two halves.** An answer is cleared of the run's keys ([0111](0111-every-answer-is-cleared.md)), and a key can be written over two parts, so what could be the start of one waits for the next. That is a word at most in most languages: text goes out up to its last space, or its last character that no key can hold. A key that has spaces or lines in it holds back more, so that it is never cut either. And an answer that breaks off ends at its last whole word: the half that was waiting could have been the start of a key, and nobody can say any more.
6. **`Llm.Used()` says what this request has used,** or this run where there is no request: `Calls`, `Tokens`, and `Dollars`, which is `None` when a price is missing from `cairn.toml` or a call's cost isn't known. It is counted as the trace counts it, and needs no trace. A question still being answered is counted among the calls, and `Dollars` is `None` until it is over.
7. **In a test, a recording is read a word at a time.** The question is recorded and looked up as it is for `Llm.Text`, so one recording answers both, and `[Hostile]` and evals work as they are.
8. **Your own names win.** A file that declares a type with the name of one the library has *added* since `v0.1.0` has its own, and the rest of the namespace as before. The library's is written in full there: `Std.Agents.ChatPart`, and a record of it is made so too, `Std.Ai.LlmUsed(1, 2L, None)`. A full name is never the program's own function or type, unless the program has a type called `Std`, which then wins like any other. The library itself always means its own.

## Why

A program that shows half an answer has to know that it is half. Every other design here lets the common mistake through: the loop ends, the page looks finished, and nobody was told that the connection had broken in the middle. With a `Result` in each item there is no text without the `match`.

## Consequences

- A type of the library's written in full (`Std.Time.Duration.Seconds(2L)`) was charged for the whole of its namespace, `Clock` here, where the same call by its short name wasn't. It is charged for what it uses now. Nothing that built before stops building; a `uses` that was needed only for this is warned of.
- A program that reads no answer in parts carries none of this: the three new parts of the loader go only where something calls them.
- `Agent.Run` and `Ask<T>` don't stream.
- A key that a model writes half before a tool call and half after it is in two messages, in what is shown as in the conversation that is kept. Neither half is the key, and a program that joins the two has it back.

## Open

- Whether `Agent.Run` should. An agent with no conversation can be a `Chat` asked once, which is what the film recommender does.
- Real providers' own oddities. The formats are from their documentation, and the tests speak them from a stand-in. Anthropic's was read for real on 28 December 2026, some two hundred calls to Claude Haiku 5.5 from the film recommender, and none broke off. OpenAI's own hasn't been.
