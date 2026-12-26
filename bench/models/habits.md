# What a model gets wrong in its first Cairn

Measured on 25 and 26 December 2026 with `scripts/model-habits.mjs`, on Anthropic's API, in batches. It asks two things, and neither is the benchmark on [the models page](https://cairnlang.ing/bench/models/): there is one try, no tool, and much less to read.

## With only the page a coding agent reads

54 tasks, the benchmark's 30 and code mode's 24. The model is given [the language in one page](../../docs/language.md), which ships in the npm package, and the task.

| Model | Answers | Right the first time | Didn't compile | Failed a test |
|---|---|---|---|---|
| Claude Haiku 5.5, the page as it was | 540 | 477 (88%) | 52 | 11 |
| Claude Haiku 5.5, the page as it is now | 540 | **504 (93%)** | 19 | 17 |
| Claude Sonnet 5.6, the page as it was | 108 | 105 (97%) | 3 | 0 |

- **One line was most of it.** 34 of the 52 answers that didn't compile started a local with its type, as C# does: `List<string> names = [];`. The page now says first that a local starts with `let` or `var`, and 6 answers did it.
- The page also says how a class's constructor is written, that there is no `{ get; set; }`, and that a `match`'s arms end with `,`.
- The difference is more than chance gives (Fisher's exact test, p = 0.006). The tests that fail are nearly all in two tasks whose wording the model reads another way; 11 and 17 are too close to tell apart.
- Sonnet wasn't asked again: three wrong of 108 leave too little to measure.

## With one mistake and our message about it

The 260 programs of `tests/corpus/errors` without their comments, three times each, to Claude Haiku 5.5, which is told nothing of Cairn. A program is repaired if it checks and still declares what it did.

| What the model saw | Repaired |
|---|---|
| The program, and that it is wrong | 96 of 260 (37%) |
| Our message, as it was | 585 of 780 (75%) |
| Our message, after [decision 0122](../../docs/decisions/0122-a-fix-shows-the-line-it-writes.md) | **624 of 780 (80%)** |

- **Read this as a repair of the messages, not as a score.** We read what went wrong with these very programs, then changed the messages, then asked again. (p = 0.02 if every answer is taken as its own; three answers to one program are not.)
- Ten programs went from never to three times of three. 42 are still never repaired, 55 before. In most of those the first mistake is right, and a second one it uncovered is what the model never got to see.
- An answer that repairs a program by renaming what it declares isn't counted, though in a few programs the name was the mistake.

## Running it

```bash
node scripts/model-habits.mjs send --run runs/habits --set habits --model claude-haiku-5-5 --repeats 10 --ledger runs/ledger.jsonl --step habits --max-dollars 2
node scripts/model-habits.mjs collect --run runs/habits --ledger runs/ledger.jsonl
node scripts/model-habits.mjs judge --run runs/habits
node scripts/model-habits.mjs tally --run runs/habits
```

`--set repairs --arms message` is the other half. Nothing is sent unless the most it could cost fits under `--max-dollars` and under the month's limit, both counted in the ledger; the key is read from `ANTHROPIC_API_KEY` and goes to the API and nowhere else. 540 answers from Haiku cost 34 cents and 780 repairs 18. `scripts/test-model-habits.mjs` holds the script to its limits, with a stand-in for the API.
