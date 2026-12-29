# 0126: a conversation that remembers

- Status: accepted (v0); it builds the conversation of [chapter 5](../../spec/05-ai.md#a-conversation), over the agent of [0125](0125-an-agent-and-when-it-asks.md). The budget for how much of one is sent ([0054](0054-context-is-a-budget.md)) isn't built; that `outside` has a default is superseded, from `0.2` on, by [0141](0141-what-0-2-breaks.md)
- Date: 2026-12-26

## Context

`Agent.Run` starts with nothing said and ends with an answer. A person who asks "and the other order?" needs the program to have kept what came before. What was open: what the conversation's methods are, what can change while it goes on, what is left when a question fails half way, and how a program puts one away until the person writes again.

One fact decides much of it. A provider that lets a model think before it answers signs that thinking, and the newest of Anthropic's models refuse it back when anything before it has changed: the system text, the tools they were told of, or an earlier message.

## Options

**A. The spec's sketch,** `chat.User(text)` and then `chat.Reply(tools: [...])`. A reply to nothing can be asked for, two people's words can be put in before one, and the tools can differ from one reply to the next, which the signed thinking doesn't survive.

**B. A list of turns the program keeps and passes to `Agent.Run`.** Nothing is hidden, and every program writes the same twenty lines and gets the failures wrong.

**C. A class with one method that asks.** Chosen.

## Decision

```cairn
let chat = Chat(tools: [GetOrder, CancelOrder], system: "You help at a shop.", model: "fast");
let reply = await chat.Text("Where is order A-1042?", approve: call => Ask(call));
let form = await chat.Ask<Return>(letter, outside: true);

let kept = chat.Save();
let again = Chat.Open(kept, tools: [GetOrder, CancelOrder])?;
```

1. **`Ask<T>` gives a typed answer and `Text` the model's words,** each in a `Result` with `AgentError`. Everything said before goes with each question. `T` may differ from one to the next. Both need `uses Llm, Agent`.
2. **The system text, the model and the tools belong to the conversation,** fixed when it is made. `maxSteps`, `outside`, `approve`, `maxTokens` and `timeout` belong to a question.
3. **The rule about text from outside holds across questions.** Once a stranger's words are in, every later question's changing calls need a yes. `outside: true` says it of a question's own text.
4. **A question that fails leaves what was done.** Where a tool has run, its call and what it gave stay, so asking again doesn't cancel an order twice. A call is kept before it runs, and one that was stopped is told to the model as one that may have been made. A conversation saved while a question is under way says that of every call without an answer, the ones not begun too, since the one it was saved from may go on to make them. Where nothing ran, the question is forgotten.
5. **One question at a time.** One asked before the last was answered takes its place, and the last ends in an error. That is what a person who writes again before an answer comes wants.
6. **`Save` gives text, and `Chat.Open` goes on from it:** the version, the model's name, the system text, the tools as the model was told of them, whether outside text is in, and every turn as its provider wrote it. No key, no address.
7. **`Open` takes today's tools.** The model is still told of those it began with. One that is gone gives it an error it can read. A new one waits for a new conversation. Text from outside is in if it was when the conversation was saved, or if a tool whose answer it holds brings some today, or is gone: a mark an author forgot, and adds in the next release, reaches what was saved before it. So a release of the program doesn't break the conversations under way.
8. **A conversation stays with its kind of provider.** What one wrote, the other can't read, so a model whose name now means the other provider is refused, with nothing sent.
9. **Every later `0.1.x` opens what an older one saved.** `tests/host/chat-v1.jsonl` was written by the first, and nobody edits it.
10. **A test records it a question at a time,** as an agent's steps, found by all that was said before.
11. **A turn with nothing in it is sent back as `(no answer)`.** A model may end that way, and providers don't take an empty turn back unless it is the last, so the conversation could never go on. It is kept, and saved, as it came. A tool whose `Err` is empty is told as one that failed and didn't say why.

## Why

- **`approve` and `outside` go with a question,** because the person who can say yes is the one who asked it, and a conversation may outlive the request it began in.
- **A yes isn't kept.** It was for one call. The next is asked about again.
- **The mark for outside text is saved with the rest.** Without it, putting a conversation away and taking it out would be a way round the rule.

## Consequences

- **A saved conversation is the program's own.** Whoever can change it can change what the model has read and take the mark out, so it belongs in the program's database and never in a page's hands. It isn't signed: there is no key a program could be sure to have.
- **It holds everything that was said,** a customer's words and what the tools gave. Keep it as long as you would keep those.
- **It only grows.** Nothing is cleared or summed up yet, so a long one costs more with each question and ends in `ModelError.TooLong`. When [0054](0054-context-is-a-budget.md) is built, clearing old results has to leave out the thinking that came after them, or have the provider do it.
- **A yes has to come while the question waits.** A program that asks for one by letter, and is answered tomorrow, would have to put away a question that is half done. That isn't built.
- **An answer comes whole.** Nothing is streamed yet.
- **A conversation is about 700 bytes larger than an agent,** and fits the same limit.
