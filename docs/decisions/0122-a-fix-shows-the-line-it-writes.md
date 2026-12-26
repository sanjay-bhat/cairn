# 0122: A fix is shown with the lines it would write

- Status: accepted (v0)
- Date: 2026-12-26

## Context

An error of Cairn's ends with `help:` and what to do. The edit itself was there for an editor, `cairn check --fix` and `--format json`, and the person or the model reading the message saw its words only:

```text
error[C0130]: Cairn has no `get` and `set`
help: write a field
```

The sample in [chapter 3](../../spec/03-permissions.md#error-messages) has shown the corrected line from the start. The compiler never did.

On 26 December 2026 we measured what the messages are worth. 260 programs with one mistake each, those of our own tests, went to Claude Haiku 5.5, which was told nothing of Cairn, three times each. With the message it repaired **585 of 780**, and without it 96 of 260. 55 programs were never repaired with the message, and what the model wrote instead was mostly what the words left open: which name goes where, or what a word such as "a field" looks like in Cairn.

## Options

1. **Say it better in each message's words.** Every fix would repeat its own edit by hand, and the two could part.
2. **Show the change with `+` and `-`,** as a patch. A line that isn't Cairn stands beside one that is, and models copy both.
3. **Show the lines as the fix would leave them,** as the excerpt above them is shown.

## Decision

The third.

- **A fix is followed by the lines it changes, numbered, as it would leave them.** Of two changes far apart, what is between them isn't shown.
- **Not where the words say it already:** "insert `;`" or "remove `new`".
- **Not where it is long:** eight lines, or a thousand bytes.
- **Not where the line would still hide a character nobody can see,** as it would look like the clean one.

The JSON is as it was: it always had the edits. The words of a message may change in any release, and only its code is promised ([what 0.1.x promises](../promises.md)).

The same measurement named messages that sent the model the wrong way, and those were rewritten with it: a pattern of another type names the type's own, a class with its constructor beside its name is one error that writes it out, a `;` after an arm of a `match` is one error where it was six, and the list of attributes says which are only planned.

## Why

It is one change that improves every fix there is, and every one still to be written. The line can't disagree with the edit, since it is made from it.

## Consequences

- Asked again with the new messages, the same model repaired **624 of 780**, and 607 on the way there. Ten programs it had never repaired came right three times of three. We had read these programs' failures before we wrote the messages, so this says that the messages were fixed, and not how a program nobody has seen would do.
- 42 programs are still never repaired. In most the first mistake is put right, and the next message, about what that brought up, is one the model wasn't shown: each had one try.
- Messages are longer by a line or a few.
- `scripts/model-habits.mjs` asks again whenever messages change, for about 20 cents. [bench/models/habits.md](../../bench/models/habits.md) has the numbers.
