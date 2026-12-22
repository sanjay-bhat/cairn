# 0098: fresh agents take the newcomer's test, and don't stand for users

- Status: accepted (v0); it changes who takes v0.1's test in [0096](0096-v0-1-ends-at-phase-5.md), and nothing else there
- Date: 2026-12-22

## Context

[Decision 0096](0096-v0-1-ends-at-phase-5.md) gave v0.1 one test: someone outside the project installs `cairn-lang` from npm, points it at their own MCP server, sees a program that reaches too far refused, and replays a run, from the docs alone. The maintainer works alone and knows nobody to ask. Left as it was, the release would wait for a person who may not come, or the test would be quietly dropped.

The test asks two things at once: can a newcomer get it working, and does anyone want to.

## Options

1. **Wait for a person.**
2. **Fresh agents take it, and count as users.**
3. **Fresh agents take it, and answer only the first question.**

## Decision

The third.

- **What the agent has:** an empty folder, the package from npm's registry and the public website. Not the repository's checkout, its notes, this project's conversations, or a hint. Its tools are a small MCP server of its own making, not our example.
- **What it does:** 0096's test, whole. It writes down each place where it stopped, guessed, or was told something untrue.
- **Three agents, each with a job of its own** (the maintainer's idea): one page can suit one job and fail the next.
- **Two models at least,** from different makers, since one maker's models may share a blind spot. The maintainer's plan runs one; any that costs money runs under a cap of cents.
- **A finding is fixed, and a new agent tries again.** One that has seen the answer isn't a newcomer. The test is passed when an agent of each model gets through it with nothing that stopped it.
- **When:** after the first publish, and again on what v0.1.0 will be.

## Why

- Milestone 2's review was this in small: a fresh agent followed the quick start and found that a failed install led to a stranger's package, which our own test had passed over.
- An agent that is stuck says so, at any hour, and a new one costs almost nothing. That suits a test to be taken many times.

## Consequences

- A rehearsal on the package and pages about to ship, before the publish, costs nothing and finds the same things sooner. It doesn't count as the test, which is on what is public.
- **No claim of outside users rests on it.** An agent tries Cairn because it was told to, and works through a page a person would close. The riskiest question in 0096, whether anyone wants it, stays open past v0.1, and the release says so.
- People can still find the package on npm, and what they report comes first when they do. Nothing is posted anywhere to look for them without the maintainer's word.
- The readiness score's line about people outside the project using it isn't earned by this.
