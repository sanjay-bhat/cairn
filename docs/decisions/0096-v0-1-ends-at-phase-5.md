# 0096: v0.1 ends at Phase 5

- Status: accepted (v0); it replaces [0090](0090-the-wedge.md)'s decision 2 (the rest of Phase 5 in v0.1) and [0092](0092-phase-5-plan.md)'s decision 3 (the order after the first milestone), and moves work that other records had placed before v0.1, listed below. Nothing else in those records changes
- Date: 2026-12-21

## Context

v0.1 was to ship at the end of Phase 8. The maintainer asked whether that is too complicated for a first version, and for an independent answer. Two fresh agents gave one, each without seeing the other's.

Both said yes, and both found the same cause: not the number of phases, but that every research report had been adopted almost whole and each proposal given a phase before v0.1. `docs/research/README.md` has 266 rows, and about a hundred of them name Phases 5 to 8. "Adopted, Phase N" had come to be read as a promise. Only Phase 5 has a milestone table, so the totals are the reviewers' estimates: about 27 milestones by one count and about 38 by the other.

Both cut the same large pieces: the database, the key-value store, the `Manager` chain, evals, the package manager, log export, the Rust comparison and most of the lint work. They differed on where to stop:

1. **Phases 5, 6 and 8, made smaller** (about 15 milestones): v0.1 keeps a typed model call, one layer that records every capability, and MCP servers written in Cairn.
2. **The end of Phase 5** (five milestones, one built): v0.1 is code mode, published, with what a first release needs around it.

## Decision

The second, chosen by the maintainer on 21 December 2026. **v0.1 is released at the end of Phase 5.**

**The test v0.1 has to pass:** someone outside the project installs `cairn-lang` from npm, points it at their own MCP server, runs a model's program under a grant and a budget, sees one that reaches too far refused before anything runs, and replays a run offline, from the docs alone.

**Phase 5's milestones:**

| | Milestone | Holds |
|---|---|---|
| M1 | **Code mode** | Built. What decision 0093 promised and it still lacks, `examples/16-code-mode/`, goes with M2 |
| M2 | **The npm preview** | `cairn-lang` published on npm from `main` only, with provenance and 2FA; the published build rebuilt and compared; the compiler's Rust version pinned; release tags protected; the example; a quick-start; the threat model on the site; how a host asks a person before a call, with the run's clock stopped while it waits. The search for an outside user starts here |
| M3 | **Secrets and scoped network** | `Secret<T>` and `Env`, hidden in prints, logs, panics and traces; `Net` granted by host, a credential bound to its host; private and metadata addresses refused |
| M4 | **A small tool server** | JSON Schema from types, `[Tool]`, `cairn serve --mcp`, a tool's panic told to the model as a tool error. **Dropped, not stretched, if it overruns** |
| M5 | **The release** | What preview users found; a statement of what may change, and a Cairn version in `cairn.toml`; every gap in `cairn build` that names Phase 5 built or given another phase; the security audit and the readiness score; v0.1.0 |

**If they are cheap, and only then:** enums that may gain cases (`ToolError` becomes public), the agent skill (0095, P-6), a fresh `llms.txt`, bitwise operators.

**Everything else moves after v0.1**, and is scheduled when a user or a measurement asks for it:

- From Phase 5: recording, replaying and tracing every capability (tool calls already replay); budgets on every capability (tools have them); files, arguments and standard input; the typed model call; `Std.Db` and `Std.Kv`; log export, `[Personal]` and the audit stream; `Manager`; run receipts; the keyed part of `Std.Crypto`; capabilities a package declares; capability fakes, `fuzz` blocks, `[NoPanic]` (0095, P-8) and call-log policies (P-9); a namespace's ceiling, typed configuration, quantities, `using` for any resource, workers as actors, error return traces; the Rust comparison.
- Phases 6, 7 and 8 keep their numbers and their content, less what is named above, and follow v0.1 with Phases 9 to 13. Phase 8 is packages, no longer the release.

**What an older record means now.** Where a record, a phase note or a row of the research index places work in Phases 5 to 8 and this record doesn't name it for v0.1, read "after v0.1, not scheduled". The verdict stands; the date doesn't. In particular: the AI preview's contents (0033), the Rust comparison (0065), the npm package's conditions for a first publication beyond M2's (0086, 0089), packages from git (0008), and the parts of the v0.1 library list that aren't built (0051).

**From now on, adopted means "a good idea, not scheduled".** A proposal gets a milestone before v0.1 only if the test above needs it, or it fixes a security hole.

**The rules on checking don't change.** Every milestone has its independent review, and every phase its two audits. With v0.1 at the end of Phase 5, that phase's audits are the release's. Reviews aim at what people will run: 13 of the 17 High findings in M1's four reviews were in the benchmark's judges, so the judges are left as they are unless new results are published from them.

## Why

- **Code mode needs none of what moved.** The host calls the model and holds its keys. A model's program reaches tools and nothing else, so it needs no model library, database or secret of its own.
- **The riskiest question is whether anyone wants it**, and the old plan asked it last. No one outside the project has built anything with Cairn. In the benchmark no model's answer overstepped, so refusal has been seen only on programs written to provoke it. The sooner someone uses it, the sooner the rest can be ordered by need.
- **What M3 holds isn't optional.** v0.1 ships `Std.Http`. Today a grant of `Net` is every host, and a token printed is a token leaked (audit finding 4-13).
- **"Can't delete production" survives without a database.** A host gives a model tools that read and keeps back the one that deletes. That is the same demonstration, and it runs today.
- **A person's approval survives without `Manager`.** The host owns the function that makes each call and can ask there, where the model can't answer for the person.

## Consequences

- **The story is narrower, and has to be told so.** v0.1 is "run code a model wrote, safely", not yet "the language for AI apps". The site and the README say what runs and what comes after (0032).
- **The maintainer gives up** what they chose in 0090: the database, the store, log export and `Manager` in v0.1.
- The first theme after v0.1 is expected to be the typed model call. It isn't settled here.
- The npm package needs the maintainer's own hands at M2: the account, 2FA and the trusted publisher are theirs.
- `docs/phase-5.md`, the roadmap, `README.md` and `CONTRIBUTING.md` say v0.1 is Phase 5. The compiler no longer promises `Kv` in Phase 5.
- The trace format is not promised across versions: sealing it and keying its writes will change it.

## Open

- What a grant looks like once it names a host and a credential: M3's design.
- Whether M4 stays, decided when M3 is done.
