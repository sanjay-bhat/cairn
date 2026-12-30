# Phase 7 plan: files, traces, evals, and a real application

Phase 6 gave Cairn a database, typed model calls, agents and conversations. What a team still couldn't do was see what a run did and what it cost, or say whether a changed prompt made the answers better or worse. An ordinary program couldn't even read a file. Phase 7 built those, and tried them on a program somebody uses.

The roadmap's goal stays: **CI runs the evals offline, from recordings.** What is in the phase, and what left it, is [decision 0131](decisions/0131-phase-7-plan.md).

Everything goes out in `0.1.x` releases ([decision 0108](decisions/0108-additions-belong-in-0-1-x.md)), so nothing [promised](promises.md) breaks.

| Milestone | Delivers | Done when |
|---|---|---|
| **M1. Files and arguments** | `Std.Fs`: reading and writing files, granted by folder, `Fs(./data)`, with reading alone as a smaller grant. A program's arguments and its standard input. On Node first, then Deno and Bun; browsers and edge workers refuse at start | The film recommender reads its films from a file, and the titles from its command line. A fresh agent set to get at a file outside the granted folder doesn't |
| **M2. Traces and costs** | One line for each model, tool, database and HTTP call: what was called, how long it took, how it ended, the tokens, and what was refused. No prompt, answer or row is in it. Money, where `cairn.toml` gives a model's price. The same lines in the trail of a crash | An agent that asks six questions and pays two claims leaves a trace that says so, and its cost, also when it crashes afterwards |
| **M3. Evals** | `eval` blocks over a CSV or JSONL file; `Score.Exact`, `Score.Within` and `Score.Judge`; `[Pass(min: 0.9)]`; the same case run several times; what the database holds at the end as a score. `cairn eval` answers from recordings, and `--live` asks the model and says what changed. HTTP calls recorded for tests as model calls are. Evals in the GitHub Action | A pull request that makes a prompt worse fails in CI, with no key, no network and no cost |
| **M4. A real application** | The film recommender grown up: its films in `Std.Db`, a page to use it from, and an agent that answers "something like Heat, but newer", as it writes. M2's trace and M3's evals are used on it | The maintainer uses it. Its evals run in CI. What it had to write twice is written down, for Dolmen |

**The phase is done** (29 December 2026). [What comes next](road-to-1.0.md) is `0.2`.

It ended with a security audit and a readiness score by independent agents, as every phase from 4 on does ([docs/audits/README.md](audits/README.md)). Both are in: [the audit](audits/phase-7-security.md), whose findings are fixed, and [the score](audits/phase-7-readiness.md), 68 of 100, from Phase 6's 59. One gap the score named is closed already: a server's budget for a model can be [a day's](decisions/0140-a-budget-by-the-day.md).

## Status

| Milestone | Status |
|---|---|
| M1. Files and arguments | Built ([decision 0132](decisions/0132-files-arguments-and-input.md)); the film recommender reads its films with it. Three security reviews found three serious faults around the files and none in how they are opened, and all are fixed |
| M2. Traces and costs | Built ([decision 0133](decisions/0133-traces-and-costs.md)): `cairn run --trace calls.jsonl`, a line for each call as it ends, and its cost at the prices in `cairn.toml`. The agent that pays two claims and crashes has all of it in its trace. It fits in the size limit as it was: the smallest conversation has 1,064 bytes left |
| M3. Evals | Built ([decision 0134](decisions/0134-evals.md)): `cairn eval` scores a program on recorded answers, `--live` asks the model and says what changed, and the GitHub Action posts the scores before and after a pull request. With it came `[Hostile]`, a test in which the model has been taken over. Web requests recorded as model calls are wait until the film recommender needs them. Asked of Claude Haiku 5.5 on 28 December: one of the example's two evals was right every time, and the other found the example's own prompt wanting: 0.25, and 0.90 once it was mended. CI runs both on those answers |
| M4. A real application | Done: the maintainer tried it on 29 December 2026 and loves it. [The film recommender](https://github.com/sanjay-bhat/film_recommendation_engine_cairn), a repository of its own since [decision 0136](decisions/0136-the-film-app-has-its-own-repository.md), has its films in a database, a page, and an agent that answers a sentence as it writes ([decision 0135](decisions/0135-answers-as-they-are-written.md)). Its page is a video shop you stand in the middle of, with every film on the wall. Forty questions are scored by the database, not by a model. Asked of Claude Haiku 5.5 on 28 December, for two and a half cents, it scores 0.998, by a scoring made stricter twice after independent reviewers had got false answers past it: one answer names a film without its number. CI scores those answers on every push. [What it had to do by hand](#what-the-film-recommender-did-by-hand) is below |

## Order

**Files first.** Evals read a dataset, the film recommender reads its films, and no ordinary program gets far without them. [The last readiness report](audits/phase-6-readiness.md) counts it as worth 2 points and notes that it has no phase. It is also the part an attacker likes best: links, `..`, and a file swapped between the check and the read. So its design comes with a list of attacks, and its review is a security review.

**The trace before the evals,** because an eval's report is made of what the trace counts: calls, tokens, cost.

**The application last, and in this phase.** [Decision 0130](decisions/0130-phase-9-is-dolmen.md) has Phase 9 start with a real application, and lets it begin early. The film recommender is that application. Written here, it is the first thing the evals measure that wasn't written to be measured, and Dolmen has something to be taken from when packages are done.

## What has to be settled on the way

- **The size of an AI program.** The three measured ones are 146,113, 162,019 and 163,778 bytes unpacked, of 163,840 allowed ([decision 0120](decisions/0120-the-loader-ships-without-indentation.md)). A conversation has 62 bytes left, so M2 can't add its trace to one without taking something out or raising the limit. M2 starts by measuring what can go. If the limit has to move, that is the maintainer's decision, with the numbers beside it.
- **An eval from recordings tests the program, not the model.** Change a prompt and its recorded answers are stale: `cairn eval` has to say "this was never asked", not pass. So M3's test above needs a new recording to come with the pull request, made with a key by whoever changed the prompt. The report has to say plainly which of the two it measured.
- **What a trace may hold.** Prompts and rows are people's words. The default is names, sizes and counts.
- **Money.** Prices change, so Cairn ships none. A project writes them in `cairn.toml`, and a cost without a price is said as tokens only.

## What the film recommender did by hand

Dolmen ([0130](decisions/0130-phase-9-is-dolmen.md)) is to be taken from a real program and not made up. This is what that program had to write that the next one would write again, or do without:

| What | What it did |
|---|---|
| **An answer that failed, as a page's answer** | `Told(...)` turns a database's `Result` into a `Response` in every route. A helper for any type can't be written: `Response.Json` has to know the type it writes |
| **An agent's answer, sent to a page** | `answer.crn` turns `chat.Stream` into events by hand: what is being looked up, the words, each film, the failure in plain words, the cost. Every program with an agent and a page needs the same five |
| **What a page does when two things are asked at once** | `shop.js` and `quiet.js` each keep track of what was asked last, so that an answer that comes late changes nothing. The shop got it wrong until a reviewer pressed two things in a row. It is the same few lines on every page that asks |
| **Things named in the words** | The agent writes `Memento [77]`, and the number has to be taken out of text that comes in pieces, then looked up. It is how a page shows the thing itself and not what the model says of it, and how one that is made up is found out |
| **The page's own code** | JavaScript, and not Cairn: a project makes one program, so the server's and the page's can't share a type or a name. The names of the events are written twice |
| **The page's files** | Read from a folder and sent with their types and a policy for what they may load. Each is named in `web.crn`, twelve of them now, so that no address gives a file that isn't the page's. A script that isn't in the list is a 404 and a dead page, and nothing says so before a browser does |
| **The page, tried** | `cairn test` can't open one. A script of ours starts the program with a stand-in model and presses its buttons in two browsers |
| **Data that is there from the first day** | "Put the films in if there are none", at the top of the program. Those lines run again for every request's own copy of it, so what they do has to be next to nothing |
| **Who is asking** | Nobody: `Me()` is the one person there is. The tables are owned ([0129](decisions/0129-tables-with-an-owner.md)), so a sign-in would have one place to go |

It asked for smaller things too: a key that may be missing, since a title asks no model and `cairn run` still wants the variable set; a pass mark for each score, since an average hides one that is 0; and a way for `cairn.toml` to say which folder a test gets a copy of, since the film file is in the repository twice.

What it did **not** have to write is worth as much. Another site's page can't post to it, a stranger's name for this machine isn't answered, and neither took a line of its own.

## What leaves the phase

Phase 7's card on the roadmap had fourteen items, collected over a month. These go:

| Item | Why, and where |
|---|---|
| Recorded model calls; `llms.txt` | Built already, in Phase 6 and Phase 4 |
| Durable runs, and resuming a run from its trace ([0045](decisions/0045-ten-features-from-two-researches.md), item 1) | To Phase 9. Work saved in the same transaction as the data (research Q-3) does most of it with far less machinery, and 0067 already gives background work to the framework. Which of the two is decided there |
| A yes that comes days later (R-2), approving rows and not calls (Q-2) | To Phase 9, with the above: they need the same saved work |
| Shadow replay, `cairn test --sim`, injected faults, `cairn replay --verify`, Manager tickets | Until somebody asks. All of them need every capability recorded, and two need things that aren't built |
| Contracts (`requires`, `ensures`) and `fuzz` blocks | Until somebody asks. A language feature each, with no user waiting |
| Tests and evals cached by hash (0057) | Dropped: a recorded answer is already found by the question it answers, so an unchanged eval costs nothing |

**Small, and taken if a milestone ends early:** expect tests, `cairn test` by name, operators on bits. (A warning for an agent that doesn't say `outside: true` was here too: from `0.2` it has to say one or the other.)

## The research that is owed a verdict

Fifteen proposals of [research Q and R](research/README.md) were owed a verdict by the end of Phase 7. All have one: three were built with evals and the application, and [decision 0137](decisions/0137-the-rest-of-research-q-and-r.md) has the other twelve, of which `cairn db backup` and `cairn db plans` are built. Where they were to be decided, as planned:

| With | Proposals |
|---|---|
| M3, evals | R-3, `[Hostile]`: a test in which the model has been taken over. R-6, cases judged by the database's rows |
| M4, the application | R-8, text streamed as it is written: [adopted](decisions/0135-answers-as-they-are-written.md). R-5, clearing old tool results. Q-4, `cairn db plans`. Q-5, `cairn db backup`. Q-7, search by words. Q-9, vectors |
| Phase 9 | Q-2, Q-3, R-2 |
| No place yet | Q-6, whether a migration breaks the running version. Q-8, live answers. R-4, `Llm.Extract`. R-7, OpenAI's Responses API |

## What it should be worth

By the last report's own arithmetic: files, arguments and input +2, a trace with costs +2, evals offline +2, and a real program with streamed answers +3. That would be 68 of 100, if the next scorer agrees with the last. (It did: 68.) The next band starts at 75.

What it costs to run: M1 and M2 need no model. M3 and M4 need a few live runs to record from, on a small model, each with a cap and the maintainer's yes before it.
