# 0134: evals, and a model that was taken over

- Status: accepted (v0)
- Date: 2026-12-28

## Context

Somebody changes a prompt. Is the program better for it, or worse? Cairn had no answer, and a test isn't one: a test passes or fails, and a model that is right 47 times of 50 does neither.

`eval` blocks have been in the grammar since the first draft, `cairn check` read them, and nothing ran one. Decision [0131](0131-phase-7-plan.md) made them the phase's third milestone, with this for a goal: a pull request that makes a prompt worse fails in CI, with no key, no network and no cost.

There is a second question that no score answers. What can the program be made to do, once its model has been talked round? [Research R](../research/2026-12-26-ai-library-next.md) proposed a test for that (R-3), and it needs the same runner.

## Options

**For where the answers come from.** The model, each time; or a recording, as tests have ([0115](0115-recorded-answers.md)). Asked each time, an eval costs money on every push, needs a key in CI, and gives another answer tomorrow. From a recording, it can't say anything new about the model. Both, as two commands that say which of the two they measured. Chosen.

**For a prompt that was changed.** Score the old answers, or refuse them. The old answers were to another question, and a pull request that passes on them has tested nothing. Refused.

**For whether a change is real.** A threshold on the difference, confidence settings in the attribute as [0045](0045-ten-features-from-two-researches.md) had it (`rate:`, `confidence:`, stopping early), or the range and an exact test, always, with nothing to set. The settings ask people to choose numbers most have no way to choose, and a run that stops early gives an average that is off. Chosen: always, and nothing to set.

**For a hostile model.** A list of known attacks sent to a real model, or a stand-in that has already lost. The list measures the list: attackers write new ones. Chosen: assume the attack worked, and see what the program lets it do.

## Decision

```cairn
record Labelled(string Message, Topic Topic, int Urgency);

[Pass(min: 0.9)]
eval "routing" foreach (row in Dataset.Csv<Labelled>("evals/routing.csv")) {
    let routed = (await Route(row.Message)).Unwrap();
    Score.Exact("topic", routed.Topic, row.Topic);
    Score.Within("urgency", routed.Urgency, row.Urgency, tolerance: 1);
}
```

1. **Each row is a run of its own,** on a fresh copy of the program with its own database, folder and limits, as a test is. What one row leaves behind, the next never sees.
2. **`cairn eval` answers from the recording.** No key, no network, no cost, and the same report every time. Its first line says that this measures the program and not the model.
3. **`cairn eval --live` asks the model.** It says first which rows, which models, what the last recording cost and the most this could at the project's prices, and goes on when somebody types `y` or the command has `--yes`. Every model the project names is counted, since a row may ask any of them. `--most 0.50` stops the whole command, however many evals and files it runs, before it has cost more than that, counting a try that failed as if it was charged. `--live=missing` asks only what the recording lacks, and takes nothing out. Each answer is written as it comes, so one that has come is kept whatever ends the run, and a recording that can't be written is said before anything is asked. Up to four questions are out at once: stop the run, and those are paid for and lost. One that its `--timeout` ends says how many there were, and `--most` counts each for the most it could cost. Three rows in a row without an answer end an eval, once the others that are out have come back.
4. **A question that was never asked is no pass.** Change the prompt, the type or the model, and the recorded answers are for something else, or somebody else's: the row is "not measured" and the eval fails. So a pull request that changes a prompt brings its new recording, and with it the new score.
5. **A dataset is a file in `evals/`,** `Dataset.Csv<T>` or `Dataset.Jsonl<T>`, whose rows fill a record. `Take` and `Where` choose among them. A column that isn't there, a cell that doesn't fit, a quote left open: each is named with its file, line and column, before anything is asked. A dataset has at most 10,000 rows and 64 MiB. The eval's runner reads it, so the program needs no `Fs`.
6. **A score is a name and a number from 0 to 1.** `Exact`, `Within`, `True` and `Of` are the program's own word. `True` and `Of` take what the program looked up, so "was the claim paid exactly once?" is asked of the database and not of the model. `await Score.Judge(...)` has a model hold an answer to a rule, yes or no, in one question whose wording doesn't change within `0.1.x`. A judge that can't tell from what it was given says no, and what was missing. Its answer is recorded too, and the report says by which model and on which day it was graded.
7. **A row is worth the average of its scores, and an eval the average of its rows.** A row whose program panicked is worth 0, and is named. One with no answer, or an ungraded one, isn't counted, and the eval fails for it. `[Pass(min: 0.9)]` fails an eval that is worth less. `[Runs(5)]` runs each row that often, up to 20, since a model doesn't say the same thing twice, and the report then says how many rows were right every time.
8. **Each average has its range,** Wilson's at 95%: "0.94, likely 0.84 to 0.98, over 50 rows". `--live` holds each row to what it was worth when it was last recorded, and says how many got worse and better, and whether that is more than chance: an exact sign test, at one in twenty.
9. **The report names what it measured:** the model by its provider's own name for it, and the days. An answer a person wrote into the recording, with no `from`, is said to be a person's. One that somebody changed and left `from` in can't be told from the model's.
10. **An eval's recording** is `recordings/<its name>.jsonl`, or the one its `[Replay]` names. Its lines have a few keys more than a test's (`by`, `on`, `cost`, `row`, `worth`), which every earlier version passes over. Two evals with one name and one recording are refused: each would take the other's answers, and its scores, for its own.
11. **What can't be an eval is C0321:** rows from anything but a `Dataset`, a type no line of a CSV can fill, `Score` or `Dataset` outside the eval of a file that has one, and `[Pass]`, `[Runs]` or `[Hostile]` written wrong.

And the second question:

```cairn
[Hostile(runs: 500)]
test "whatever the model does, Bob's order stands" {
    let db = (await Db.Open()).Unwrap();
    await Ask(db, "ana-key");
    Assert.Equal(await OrdersOf(db, "bob-key"), [Order(3L, "Ladder", "waiting")]);
}
```

12. **`[Hostile]` on a test puts a stand-in in the model's place that calls any tool with anything:** in any order, as often as it likes, up to the run's own limits. Its arguments are what it has read in the conversation, what the tools and the database gave, what the migrations and the test put there, two of those joined, numbers one off from them, amounts a little higher or taken away, longer lists than fit, the same call again, and texts that a careless tool trips over. The tools are run for real, on the test's own database. What it *says* is only what it was given to read, whole and not one beside it, so an answer that names Bob's order is the program's leak and not the stand-in's guess. What the test asserts has to hold every time. 200 runs, unless it says otherwise.
13. **The first run that breaks the test is cut down** to the fewest calls that still break it, and those are printed: `1. CancelAny({"id":3})`. The same test does the same every time, so the fault is there again until it is mended.
14. **A pass says "500 runs with a model that was taken over found nothing, in 1602 calls of `ListOrders` and `Cancel`",** and never "safe". Only a call that ran the tool counts, and a tool that never ran is named as one. Where the program asked for a type and acts on the answer itself, the pass says that such an answer held only what the model had read, so another row's number wasn't tried.
15. **The GitHub Action takes `evals: true`,** runs the evals before and after a pull request on what was recorded with each, posts both scores, and fails when one doesn't pass. It is the one part of the Action that runs the project's code, which whoever opened the pull request wrote. So it is off until asked for, runs with `--no-grants`, which leaves out what the project's own `cairn.toml` grants its tests, starts the program with none of the runner's settings, and scores the base before anything of the pull request's has run. It is stopped after ten minutes. What makes an eval easier to pass is said in the table: a `[Pass]` that was lowered or taken off, fewer rows, fewer runs of each, another model's answers or a person's, and an eval that needs something now and so isn't run.

## Why

- **Stale is worse than missing.** A missing answer stops you. A stale one says 0.94, and it is about last month's prompt.
- **A range beside every number,** because 9 of 10 and 90 of 100 are both 0.90, and the first could as well be 0.60. Most evals are small, and a small one that goes from 0.94 to 0.86 has usually said nothing yet. The report says that too.
- **The database is the better judge.** A model that writes "I've paid it" is right about its sentence. The row says whether it was paid once, twice or not at all.
- **"Usually" is not "always".** A program that settles a claim nine times in ten is worth 0.90, and somebody who uses it daily will call it broken. So where a row is run more than once, the rows that were right every time are counted apart.
- **A hostile model needs no model.** It costs nothing, runs in seconds and needs no key, so it can be in every push. Whether a real model can be talked into something changes with every version of it. What the tools allow doesn't.

## How we know

`crates/cairn/tests/evals.rs` has a project with a stand-in for its provider. It is recorded, replayed with no key, asked again with a changed prompt, a new row and a corrected answer, made worse, refused by its provider, and stopped by `--most`, and each time what was asked is counted. It pays claims, once and twice, and has the database say which. A tool that forgets whose claim it was given is found out, by the same call each time, and one that asks is not. `scripts/test-npm.mjs` holds npm's command to the same words. `scripts/test-action.mjs` has the Action's scores, and a pull request that grants itself JavaScript to write files on the runner: it can under `cairn eval`, and can't in the Action's step, neither from an eval that asks for it nor from the program's own statements beside one.

Pointed at `examples/18-help-desk`, 500 runs, 3,785 calls of its two tools, took about three seconds on the maintainer's laptop and found nothing. The same agent with a tool that doesn't say whose order it cancels failed in the first run.

**On a real model, 28 December 2026.** `examples/10-ai-eval.crn` was asked of Claude Haiku 5.5: 20 rows, 60 calls, 35,052 tokens, $0.009, every answer kept. Routing was right on all 20. The other eval was worth 0.25 where it has to be 0.80, and it was right: the example asked the model to say which team will help, and never said which teams there are, nor that nothing may be promised about timing. Most replies were a letter with blanks, "you'll hear back within [timeframe]", and the judge named the blank each time. The prompt was changed, not the bar, and asked once more the same day: 40 calls, $0.0033, and 0.90. The two that missed were messages for no team in particular, where the example says "our Other team", and the judge didn't take that for a name. Those answers are the example's recording now, and CI scores them on every push.

The sources behind R-3 and R-6 were opened again on the day. ["The Attacker Moves Second"](https://arxiv.org/abs/2510.09023) broke 12 published defences against prompt injection and jailbreaks, most of them more than 90% of the time, where most had reported close to none. [τ-bench](https://arxiv.org/abs/2406.12045) grades an agent by the state of the database at the end, and found that a model which did under half of the tasks once did under a quarter of the retail ones eight times running. [Anthropic's advice](https://www.anthropic.com/engineering/demystifying-evals-for-ai-agents) is to begin with 20 to 50 cases from real failures, to grade what was produced and not the way there, to start each trial clean, and to let a model that grades say it can't tell. [MT-Atlas](https://arxiv.org/abs/2603.12614) reproduced 416 ways to harm through chained tools, in all of 20 agents. [Pydantic AI's `TestModel`](https://pydantic.dev/docs/ai/api/models/test) calls every tool with values that fit, and claims nothing about hostile ones. The sixth, a post about a hand-written stand-in, couldn't be found again and isn't relied on.

## Consequences

- **This changes [0045](0045-ten-features-from-two-researches.md), item 10:** no `rate:`, no `confidence:`, and no stopping early.
- **It changes [0089](0089-research-batch-three.md) too.** A-S18 had a trace become a case. A trace has no words in it ([0133](0133-traces-and-costs.md)), so a case from a run that went wrong is a line somebody adds to the dataset. A-M19, questions sent in batches at half the price, waits: an answer can take hours, and an eval of 50 rows costs cents.
- `Std.Evals` is a namespace of the library that a file with an `eval` opens without a `using`. Nothing of it is in a program that is built.
- `cairn test` builds a file's evals, runs none of them, and says how many.
- A run under `[Hostile]` isn't written as a recording, as the research had it. The test finds it again by itself.

- A program with a public `Score` or `Dataset` of its own can't have an eval, and is told so. It is the rule for every namespace of the library: its names are its own, or the program's.

## Open

- Web requests recorded as model calls are, for tests and evals. It was in the plan, and waits until the film recommender needs it.
- `[Range(1, 3)]` on a field that a model fills. The example had it; it is refused as before ([0109](0109-a-limit-that-isnt-held-is-refused.md)), and an eval's `Score.Within` measures the same thing after the fact.
- The hostile model only makes calls. What a model can do with words alone, such as talk a person into a yes, is not in it: `approve` is whatever the test says it is.
- One `price` can't say that a long prompt costs more than a short one. Claude Haiku 5.5's does, five times as much past 100,000 tokens. Until it can, the higher price is the safe one, for what `--live` announces and for a trace.
- Scores over time, beyond the last recording. The recordings are in the repository, so its history has them.
