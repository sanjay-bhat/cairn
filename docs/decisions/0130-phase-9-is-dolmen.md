# 0130: Phase 9 is Dolmen, and it starts with a real application

- Status: accepted (v0); it gives [0044](0044-a-framework-for-ai-services.md)'s framework a phase, and takes the notebook ([0001](0001-focus.md)), native mobile apps ([0010](0010-platform-targets.md)) and [0033](0033-roadmap-after-phase-3.md)'s "Phases 10 and 13 stay where they are" off the plan. What 0044, 0065, 0067 and [0076](0076-names-from-stone.md) say of the framework doesn't change. [0131](0131-phase-7-plan.md) names the application, starts it in Phase 7 and gives Phase 9 the work that waits. [0138](0138-the-road-to-1-0.md) puts a breaking release before Phase 8 and native apps after 1.0
- Date: 2026-12-27

## Context

The roadmap had five phases after packages: a notebook (9), a UI with signals (10), WebGPU and Rust interop (11), typed data tables (12) and native iOS and Android apps (13). They were written before anything was built. Dolmen, the framework for AI services and agents, was in none of them: it was a line at the end of Phase 8, "later".

The maintainer asked for a realistic look at those five. One independent agent wrote [a report](../research/2026-12-26-later-phases.md) and a second [reviewed it](../research/2026-12-26-later-phases-review.md): both would drop all five. The maintainer then asked what Phase 9 could hold instead, and [a report](../research/2026-12-27-phase-9.md) and [its review](../research/2026-12-27-phase-9-review.md) looked for something new. The report gave Dolmen a line, "not before a real application, as 0044 says", the review none, and the proposal that came of it, to end the numbered phases at 8, left the framework out. The maintainer noticed.

## Options

**A. End the numbered phases at 8.** Honest about how little is known that far ahead. It leaves the one thing already chosen, designed in outline and named, without a place.

**B. Phase 9 is the check of whose rows a query means (0129), for products already on Postgres.** The reports' best new idea. Its reviewer gave a team one chance in ten of adopting it.

**C. Phase 9 is Dolmen,** starting with the application it is to be extracted from.

## Decision

**C**, chosen by the maintainer on 27 December 2026.

1. **Phase 9 is Dolmen, in two parts.**
   - **First a real application, written in Cairn on the standard library alone.** 0044 asks for this: the framework is what that application turns out to repeat. It needs no packages, so it may begin before Phase 8 is done.
   - **Then Dolmen, extracted from it,** as a package in a repository of its own. Creating that repository needs the maintainer's word when the time comes, as 0044 says.
2. **It is done when** the application runs on Dolmen, a route that doesn't say who may call it doesn't compile, and a fresh agent with only the public docs adds a route and a tool to a new service.
3. **Its design starts from what is built since 0044.** `Mcp.Answer` serves tools (0127), a tool is given who is asking (0128), and a table says whose its rows are (0129). What is missing between them is the step that turns a request into a `Customer`. Today one file of each program does that by hand, and it is the file to get right.
4. **The five old phases leave the plan.** None was begun. Each comes back when what is named beside it happens:

   | Was | Comes back when |
   |---|---|
   | 9. Notebook | People outside the project ask for something the playground can't do |
   | 10. UI with signals | Two real applications in Cairn repeat the same page code. The name Lintel stays kept for it |
   | 11. WebGPU and Rust interop | Somebody's real program is held up by it |
   | 12. Typed data tables | An eval or an application needs grouping that SQL and lists can't do |
   | 13. Native iOS and Android apps | Cairn has a host without JavaScript, and an app team asks |

5. **Option B isn't chosen, nor refused.** Two checks that cost nothing would say whether it is worth more: the newest fixed holes of this kind given to today's checker, and one real product worked through on paper.

## Why

- **Conventions are what agents need most and a language gives least** (0044). That hasn't changed, and Phases 5 to 8 build what the framework stands on.
- **A real application is the missing test.** [Phase 6's readiness report](../audits/phase-6-readiness.md) scores it 2 of 5, and nearly everything so far was written to try one feature. The application is worth writing even if no framework came of it.
- **A phase with a number says it will be done.** Five were kept that nobody had asked for, one of them needing a runtime nobody had checked.

## Consequences

- The README, the roadmap, the guide and chapter 7 show ten phases, 0 to 9, and list what was dropped with what would bring it back.
- Phones keep the web view. The spec no longer names a phase for native apps.
- Markup in a model's text (0089, A-M15) was to be handled with Phase 10. Until something renders markup, `ModelText` is written as text and the question doesn't come up.
- Nothing is created, registered or published by this record.

## Open

- **Which application.** 0033's first choice is the maintainer's film recommendation engine, grown into an agent that uses tools; its core is in `apps/films`, with no database, routes or model yet. It has to have accounts, routes, a database and a model for Dolmen to learn from it. The maintainer chooses when Phase 9 is planned.
- Reading files, a program's arguments and its input have no phase, and both reports want them at the start of Phase 7. That is for Phase 7's plan.
- 0044's open questions, but for the name.
