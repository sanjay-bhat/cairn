# 0092: Phase 5's plan: the gate's bar, and the order after the first cut

- Status: accepted (v0); its decision 3, the order after the first milestone, is replaced by [0096](0096-v0-1-ends-at-phase-5.md)
- Date: 2026-12-18

## Context

[Decision 0090](0090-the-wedge.md) opened Phase 5 with code mode's first cut, "measured first", and kept the rest of the phase in v0.1 after it. Two things it left to the phase's plan: what result of the measurement counts as the wedge holding, and in what order the rest follows. A third came from the end of Phase 4: `cairn build` still had gaps that named Phase 4, and a phase that is finished promises nothing.

Before the questions were put, the measurement was tried with the compiler as released: a code-mode task (typed tools as an interface, each `async` and declaring a capability; a function with its `uses` given; a test against stand-in tools) builds and passes, and a function that declares only the reading capability and calls a writing tool is refused at compile time (C0261). So the gate needs no compiler work.

## Decision

Asked and answered on 18 December 2026:

1. **The gate's bar is TypeScript.** The same tasks are written by the same models in Cairn and in TypeScript. The wedge holds if Cairn's first-try pass rate, averaged over the models, is within 10 points of TypeScript's. Met, the runner is built. Missed, the work stops and the numbers go to the maintainer. The results are published either way.
2. **Which models, and what the run may spend, are decided when the run is ready.** The maintainer chose not to settle them ahead.
3. **After the first cut, the order is by what moves the readiness score**, as Phase 4's report ranks it: secrets and scoped grants with budgets on every capability; one layer that records, replays and traces every call; files and arguments; a typed model call and the AI preview; then the database, the store and log export, and the Manager chain with the rest.

And decided by the builder, with nothing for the maintainer to choose:

4. **The gaps Phase 4 left are Phase 5's.** Twelve places where `cairn build` named Phase 4, all in bindings, `async` and JSON, now name Phase 5, whose first milestone builds on exactly those (a tool is an `async` binding). The compiler's current phase and the README's "← now" move to Phase 5 with them.

[docs/phase-5.md](../phase-5.md) is the plan: nine milestones, the gate's design, and each milestone's status.

## Why

- **TypeScript is the comparison a buyer makes.** Research O's own test was "nearly as well as TypeScript", and every code-mode product named in decision 0090 has models writing JavaScript or TypeScript or Python. A bar against Cairn's own easier tasks would say less.
- **Ten points, not five.** About 25 tasks is a small set: one task is four points for one model. Ten points is a difference the set can show.
- **TypeScript gets no primer** because that is what it is: a model's own TypeScript, against Cairn taught in a few pages. If Cairn needs the primer to come close, the primer is part of the product.
- **The score orders the rest** because it is the one measure of the phase that an independent agent takes, on a scale that doesn't move. The roadmap's own order put the database early for a demo; the score says secrets, budgets and replay are what an adopter is missing first.
- **A gap names a phase that will build it.** Leaving the twelve on Phase 4 would have made each "no phase has taken this on", which `cairn test` counts as a failure and which wasn't true.

## Consequences

- `bench/models` gains code-mode tasks, a TypeScript arm, and a primer extended with chapter 3's rule and `async`.
- The compiler's `CURRENT_PHASE` is 5, and C0301's notes say "Phase 5 of the roadmap adds this" where they said Phase 4.
- Work happens on the `phase-5` branch.

## Open

- The models and the spending limit of the gate's run.
- What the TypeScript arm's hidden tests run on: Node's type stripping after a strict `tsc` check is the plan.
