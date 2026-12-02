# 0032: The line: the language your model writes and your product can safely run

- Status: accepted
- Date: 2026-12-01

## Context

Decision 0001 set Cairn's focus as a general-purpose language for AI development, with two aims: building AI applications and agents, and being a language coding agents write well and whose code can be run safely. It left open which of the two leads.

With Phase 3 built, the maintainer stated what the project is for. Cairn should be the preferred language for AI development: adopted by AI startups and by developers building AI products, and depended on enough that the large AI companies take notice. Google has Go, Apple has Swift and JetBrains has Kotlin; the large AI companies have no language of their own.

## Decision

Cairn's positioning is one line:

> **The language your model writes and your product can safely run.**

The reasoning it stands on:

- **A language can't aim at being noticed. It can aim at being depended on**, and notice follows from that.
- **Go, Swift and Kotlin each solved a problem their sponsor had in-house.** So the question that matters is what problem AI companies and AI startups have that Python and TypeScript handle badly.
- **There are three such problems**, and each is something Cairn's design already answers:

| The problem | What in Cairn answers it | Arrives |
|---|---|---|
| Running code a model wrote, safely | `uses` permissions on every function, enforced by the WebAssembly sandbox, with budgets on each grant | Phase 5 |
| Reproducing what an agent did | Every side effect passes through the host, so a run can be recorded and replayed exactly | Phase 5, evals in Phase 7 |
| Code a model writes correctly the first time | One way to do things, errors that carry their own fix, typed holes, and `cairn mcp` | Phases 1 to 3 |

**The two aims of decision 0001 are one aim**, seen from two sides: neither leads. That settles what 0001 left open.

**The first user is a team or an individual developer writing a whole service in Cairn.** A small first step that leads there is kept on purpose (one typed module inside a TypeScript application, or an MCP server written in Cairn), because nobody adopts a language for a whole service before trying it on something small.

**Each phase is weighed against the line**: does it bring "your model writes" or "your product can safely run" closer, or prove one of them?

**The line is never shown without what runs today.** The second half is a promise the language doesn't keep until permissions are enforced in Phase 5. The home page, the README and the roadmap say what works now beside it.

## Why

- **A library in Python or TypeScript can offer typed model calls.** It cannot retrofit safe execution or exact replay, because both need every side effect to go through one place. That is what Cairn leads with.
- **One line that can be tested** is worth more than a list of features. "Your model writes" can be measured (decision 0033 adds the benchmark that measures it); "your product can safely run" can be demonstrated once Phase 5 lands.
- **Honesty beside the line** costs nothing and keeps the trust a new language depends on.

## Consequences

- The home page's headline, its description and the README lead with the line.
- Decision 0033 changes the roadmap so that what proves each half comes sooner.
- The outcome hoped for (adoption by AI companies) is not something the project controls. What it controls is making something a few AI teams would be worse off without.
- The social preview image (`site/og.png`) still carries the old headline until it is drawn again.

## Open

- Whether the application the project builds in Cairn for itself stays the one decision 0033 names.
