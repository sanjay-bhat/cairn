# 0131: Phase 7 is files, traces, evals and a real application, and the rest of its list goes

- Status: accepted (v0); it takes durable runs, shadow replay and simulation testing ([0045](0045-ten-features-from-two-researches.md), items 1, 5 and 10's second half), fault-injection replay and expect tests ([0033](0033-roadmap-after-phase-3.md)), contracts ([0066](0066-ideas-from-cpp.md) item 8, [0068](0068-lessons-from-javascript-and-python-security.md) item 15, [0074](0074-what-lean-teaches.md) item 9), `cairn replay --verify` ([0075](0075-crash-trails-receipts-and-checked-proofs.md)) and evals cached by hash ([0057](0057-research-batch-two.md)) out of Phase 7. What those records say of how each would work doesn't change
- Date: 2026-12-27

## Context

Phase 7 was "evals and replay". By the end of Phase 6 its card on the roadmap held fourteen items, put there one research at a time, and fifteen more proposals waited for a verdict in it. Some were built already, a few needed things that aren't, and nobody had weighed them against each other.

Meanwhile [the Phase 6 readiness report](../audits/phase-6-readiness.md) named what stands between Cairn and a team that would rely on it. First a real program that asks a model, then a trace of what a run did and cost, then evals. Files, arguments and standard input were worth as much as either of the last two, and had no phase.

## Options

**A. The list as it stood.** Fourteen items, most of them for the replay of runs that nobody has yet.

**B. Evals alone.** The phase's name and goal, and the smallest. A dataset is a file, and an eval's report counts calls, tokens and cost, so half of A's groundwork comes with it anyway.

**C. Four milestones: files, a trace with its costs, evals, and a real application to use them on.**

## Decision

**C**, chosen by the maintainer on 27 December 2026. The plan is [docs/phase-7.md](../phase-7.md).

1. **M1, files, arguments and standard input. M2, a trace of every model, tool, database and HTTP call, with tokens and cost. M3, evals that CI runs from recordings. M4, a real application.**
2. **The application is the film recommender**, 0033's first choice, and `apps/films` holds its core. [0130](0130-phase-9-is-dolmen.md) left open which application Dolmen is taken from, and let it begin early: this is it, and it begins here.
3. **Work that waits goes to Phase 9:** a yes that comes days later, approving the rows a tool will change, and jobs saved in the same transaction as the data. [0067](0067-ideas-from-php-and-laravel.md) already gives background jobs to the framework. Durable runs by replay go with them, and Phase 9 decides which of the two ways is built.
4. **Shadow replay, simulation testing, injected faults, checked receipts, Manager tickets, contracts and `fuzz` blocks wait until somebody asks,** as 0096 has it for what it moved.
5. **Evals aren't cached by a hash of what they depend on.** A recorded answer is found by the question it answers (0115), so an eval that didn't change asks nobody.

## Why

- **Each milestone is used by the next.** Evals read files and report what the trace counts, and the application is what the evals measure.
- **Something real is the missing test.** Every example so far was written to show a feature, and shows that the feature can be shown.
- **A list isn't a plan.** An idea that was adopted because it was good, and never asked for, had the same standing as one that three reports in a row had listed as missing.

## Consequences

- `Fs` is the first new way for a program to reach the machine it runs on since `Serve`. Its design has to say what an attacker would try, and its review is a security review.
- A conversation has 36 bytes left of what it may be unpacked ([0120](0120-the-loader-ships-without-indentation.md)). M2 has to find room, or ask for more.
- An eval that runs from recordings tests the program, not the model. Its report says which of the two it did.
- Phase 9 is larger than 0130 made it, by the work that waits.
- Phase 7's card on the roadmap has four things on it.

## Open

- Whether HTTP calls are recorded for tests in M3, as model calls are, or later.
- The other proposals of research Q and R: each gets its sources read and a verdict in the milestone that [the plan](../phase-7.md#the-research-that-is-owed-a-verdict) puts it with.
