# 0140: a model's budget can be a day's

- Status: accepted (v0); it adds a line to what [0114](0114-asking-a-model.md) put in `cairn.toml`, and changes nothing where the line isn't there
- Date: 2026-12-29

## Context

`calls` and `tokens` in `[llm.<name>]` are the most a run may spend on a model (0114): 50 and 200,000 unless the project says. That suits a program that runs and ends. A server is one run for as long as it is up, so once its budget is spent, every request that asks the model fails until somebody starts it again. [Phase 7's readiness report](../audits/phase-7-readiness.md) puts it first among the behaviour that surprised its author. A support bot would do it on its first busy morning.

## Options

1. **Leave it.** A project can write a budget large enough for months. Then a bug or a flood can spend months of it in a night, which is what the budget is there to stop.
2. **A budget that comes back a little at a time**, as rate limits often do. It is smoother. What a day can cost is then harder to work out, and to hold against a provider's bill.
3. **A budget for each visitor.** That is a fair share, and another question: one visitor could still not spend everybody's day. Cairn has no way yet to say who a visitor is that a visitor can't choose.
4. **The whole budget again each day**, where the project says so.

## Decision

The fourth. `every = "day"` beside `calls` and `tokens` makes both a day's:

```toml
[llm.default]
model = "anthropic/claude-haiku-5-5"
key = "ANTHROPIC_API_KEY"
calls = 1000
tokens = 2000000
every = "day"
```

- **A day begins at midnight, UTC,** whatever the server's time zone, and all of the budget is there again. What wasn't used is gone: the most a day can cost never grows.
- **Without the line, nothing changes.** `"day"` is the only word it takes.
- **A question belongs to the day it was sent on**, answered after midnight or not.
- **The clock only counts forwards.** One that is put back gives no budget back.
- **What is refused says so:** `Spent` reads "`default` may be asked 1000 times a day, and has been: its day ends at midnight, UTC". A question that no day has tokens enough for isn't told to wait for one.
- **A test and an eval have no day.** Each is one run, whatever the hour, and `cairn eval --live` has said what it may cost at most.
- On a command's line it is `every day`, and a host gives the loader `every: "day"`.

## Why

The most a day may cost is a number a person can choose, and check against the provider's page. A word in the file is also all there is to learn. UTC is what a server's clock and a provider's bill can agree on without knowing where anybody lives.

## Consequences

- **The count is kept in the running program.** A server that is started again begins a new budget, as it did before, and two copies of one have a budget each. The limit in the provider's own dashboard stays the last word, and [the page on servers](../deploying.md) says so.
- One visitor can still use up everybody's day. A budget for each needs the program to say who is asking, and has no place yet.
- `"hour"` and `"month"` can be added in a `0.1.x`, if somebody needs them.
