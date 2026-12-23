# Audits at the end of each phase

From Phase 4 on, every phase ends with two reports by independent agents, before the phase's last merge into `main`:

1. **A security audit** of the whole project, not only of what the phase changed.
2. **An enterprise-readiness score**: how far Cairn is from being used to build enterprise-grade AI applications, on the fixed scale below, so that one phase's score can be compared with the next.

They go in this folder as `phase-N-security.md` and `phase-N-readiness.md`. `scripts/check-audits.py` (in `scripts/check.sh` and CI) fails when README.md's roadmap marks a phase from 4 on as done (✅) and either report is missing, the score is missing, or the security audit still lists an open Critical or High finding.

## Who does them

- **A fresh agent for each report**, with no context from the phase's work and not the agent that did it. It is told what the reports are for and pointed at this file; nothing else from the work is passed to it.
- **Read-only in the repository.** It may build, run the tests and fuzzers, and try attacks in a scratch copy. Fixes are made afterwards by the project's agent, each with a test or a corpus program, and the report is updated with their status.
- **At the highest effort available** (on the current models, Opus at `xhigh`). A security audit that is cheap is a security audit that missed something.

## The security audit

**Scope:** everything an attacker could reach, as it stands at the end of the phase.

- The compiler given hostile source: crashes, panics, hangs, memory or time blow-ups in the parser, checker and code generator (`cargo test --test fuzz` and the `fuzz` workflow are a start, not the audit).
- What the compiler emits: the Wasm, the JavaScript loader and every host binding. Can a program escape the sandbox, reach something it wasn't granted, or spend past its budget? From Phase 5, the permission system is the centre of the audit.
- `cairn mcp` and `cairn lsp`: reading outside the root, resource exhaustion, and text from an untrusted file or tool result steering an agent (prompt injection through the compiler's own output).
- Secrets: `Secret<T>`, traces and recordings, logs, error messages, crash reports. Anything that could print a secret.
- The playground and the website: the Content-Security-Policy, anything rendered from user input or from the search index.
- Running a program a model wrote (`cairn-lang/codemode`): the process and the worker a program runs in and what crosses to them, the tools it is given and their approval, its budgets, its traces, and the keys a run may use without reading them. The author of the program is the attacker; so is a tool's server.
- The supply chain: dependencies (Cargo, npm), the CI and release workflows (untrusted input in a workflow, token scopes, pinned actions), the release's checksums and attestation, and, from Phase 8, packages and the lockfile.
- Whatever the phase added that isn't listed here.

**Severity:** Critical (a sandbox escape, a permission bypass, a secret disclosed, code execution on a developer's or a host's machine); High (a denial of service from a single input, a bypass needing an unusual but realistic setup, a supply-chain weakness an attacker could use); Medium (defence in depth missing, a limit that is too generous); Low and Info (hardening, clarity).

**The rule:** every Critical and High finding is fixed, with a test that would have caught it, before the phase's last merge into `main`. A Medium is fixed or given a phase on the roadmap. The report keeps every finding, with its status.

### `phase-N-security.md`

```markdown
# Phase N security audit

Date, release audited, commit, the agent and model that did it, and the effort level.

## Scope and method
What was looked at, what was run (tools, fuzz seeds, attacks tried), and what was not covered.

## Findings
| ID | Severity | Where | What, and how to reproduce | Status |
|---|---|---|---|---|
| N-1 | High | crates/... | ... | Fixed in <commit>, test <name> |

## Since the last audit
Findings from earlier audits that are still open, and anything that got worse.
```

The Status cell is `Open`, `Fixed in <commit>` (the commit's hash, at least seven characters, then anything) or `Accepted: <why>` (Low and Info only). A Critical or High finding counts as done only as `Fixed in <commit>`, and only as a row of this table.

## The readiness score

**The question:** if a company asked today whether to build its AI application in Cairn, how far is the answer from yes? Scored out of 100, on ten parts. **Only what runs in a released version counts** (decision 0032: never claim more than runs today). Something designed but not built scores at most 1 on its part, however good the design.

| Part | Weight | 0 | 1 | 3 | 5 |
|---|---|---|---|---|---|
| **Isolation and permissions** | 15 | No sandbox | Designed; checked at compile time only | Enforced by the host at run time, with grants and budgets | Grants per dependency, approvals, audited escape hatches, attacked by an outside party |
| **AI capability** | 15 | None | Designed | Typed model calls and tools with one provider, used by a real program | Several providers, streaming, MCP both ways, an agent loop, used by others' applications |
| **Secrets and data** | 10 | Secrets are plain strings | `Secret<T>` designed | `Secret<T>` redacted everywhere, platform crypto | Plus a checked retention policy, key-management integration and a written threat model |
| **Reliability and testing** | 10 | No tests | Unit tests | Evals, record and replay, offline CI | Plus fault injection, property tests, resuming from a trace |
| **Observability and governance** | 10 | Nothing seen | Logs | Traces of every capability call, token and cost reports, budgets | Plus approvals (`Manager`), exportable audit logs, per-tenant limits |
| **Supply chain and releases** | 10 | Unsigned builds | Checksums | Attested releases, a lockfile with hashes and permissions | Plus reachability-aware audit, a public hash log, a vulnerability policy with response times |
| **Language and standard library** | 10 | Toy | Core language runs | A standard library that covers ordinary programs; a stability promise | Editions, breaking-change checks, no common task needing a workaround |
| **Runtime, interop and deployment** | 10 | One host | Browser or Node | Browser, Node and edge; JS and TypeScript interop; npm | Plus server hosts, native, speed and size within budgets against TypeScript |
| **Tooling and agents** | 5 | A compiler | Errors with fixes | Language server, editors, formatter, `cairn mcp` | Plus a public benchmark showing models write it well, and the tools agents use daily |
| **Documentation and support** | 5 | None | A spec | Guides, examples, a changelog | A support and security-response policy, versioned docs, people outside the project using it |

A part's points are its weight times its level divided by 5 (levels 2 and 4 fall between the descriptions). The total puts Cairn in a band:

| Score | Band |
|---|---|
| 0–24 | A research prototype |
| 25–49 | For early adopters and side projects |
| 50–74 | Production for a team that accepts the risk |
| 75–89 | Ready for enterprise pilots |
| 90–100 | Enterprise-grade |

### `phase-N-readiness.md`

```markdown
# Phase N readiness score

Date, release scored, commit, the agent and model that did it.

**Score: NN / 100** (band)

| Part | Level (0–5) | Points | Evidence |
|---|---|---|---|
| Isolation and permissions | 1 | 3.0 | spec/03-permissions.md; not enforced at run time yet |

## Since the last score
What moved, up or down, and why.

## What stands between this and the next band
The five things that would move the score most, each with the part it moves, by how much, and the phase that brings it.
```

The scorer reads the code, the tests, the releases and the website, runs what it can, and cites a file, a test or a release for every level above 0. A level it can't show evidence for is 0.

## Goals

Beside the score, the readiness report says how close Cairn is to eight concrete goals. The score asks whether Cairn is ready for enterprise AI applications; each goal asks whether it can do one particular thing yet. Each has a ladder from 0 to 5 that stays the same from phase to phase, and the same rule as the score: only what runs in a released version counts, with evidence for every step.

| Goal | 0 | 1 | 2 | 3 | 4 | 5 |
|---|---|---|---|---|---|---|
| **Solving LeetCode's hard problems** (the [fixed sample](goals/leetcode-hard-sample.md) of 50) | Under 10% of the sample can be solved | 10–29% | 30–49% | 50–74% | 75–94% | 95% or more, each within LeetCode-like time limits; the next step is the showcase of every hard problem |
| **Creating packages** | One file is a whole program | Programs of several files (modules) | `cairn add` from git, a lockfile pinning each dependency by hash | The lockfile records each dependency's permissions, and an upgrade asking for more is refused until approved | `cairn publish --npm`, with TypeScript types | A package published by someone outside the project, installed by someone else |
| **Clients for existing services**, Stripe first, then GitHub, Supabase and Resend | No HTTP | `fetch` and JSON from types | A typed client for a few Stripe endpoints by hand: its key a `Secret`, its network permission one host | A generator that writes a whole client from an OpenAPI description | The Stripe client passes its tests against Stripe's test mode, and replays them offline | Published and used by an application, with the other three services done the same way |
| **A working AI agent, end to end** | No model can be called | Designed (spec chapter 5) | A model called from a Cairn program | Typed output (`Llm.Ask<T>`) and tools that run under their function's permissions | Budgets that stop a runaway loop, and the run replayed offline from its recording | Phase 6's test: a tool-using agent with typed output in 50 lines, written by someone outside the project |
| **Running code a model wrote, safely** ("code mode") | Nothing is checked | `uses` checked at compile time | Grants enforced by the host at run time | Budgets, and a host API that runs an untrusted script with the grants it's given | Approvals (`Manager`), and every capability call recorded | Has survived a red team from outside the project |
| **Models write it, on hard tasks** (the model benchmark) | No benchmark | A benchmark, but not of hard tasks | A hard task set; the best model's first-try rate under 50% | 50–69% | 70–79% | 80% or more, for both the best open-weight model and Claude |
| **A real application in Cairn** (the maintainer's film recommendation engine, grown into a tool-using agent, as the roadmap names it) | Not started | What it needs from Cairn written down | Its core logic, without I/O, runs | Its I/O and storage run (Phases 4 and 5) | Its model calls and tools run (Phase 6) | Its owner uses it every day |
| **Speed against TypeScript** (the speed benchmarks: Cairn's time divided by TypeScript's, the geometric mean over every benchmark with both) | More than 4× slower | 2–4× | 1.5–2× | 1.2–1.5× | 1.0–1.2× | As fast or faster on every benchmark |

**How the LeetCode goal is measured.** The sample is fixed: 50 hard problems, five from each of ten kinds, by number. For each, the scorer decides whether a released Cairn can solve it in ordinary Cairn, with no workaround that a person wouldn't write in another language. It writes and tests a real solution for at least ten of them (one from each kind), and judges the rest by trying, in small programs, every feature their solutions need. The report gives the count, the share, and for each kind what blocks it. Only problem numbers and the project's own tests are kept in the repository, never LeetCode's text.

### Goals in `phase-N-readiness.md`

```markdown
## Goals
| Goal | Level (0–5) | Measure | Evidence | What comes next |
|---|---|---|---|---|
| Solving LeetCode's hard problems | n | n of 50 (n%) | ... | ... |
```

**The list grows.** A goal found or brainstormed later is added here with its ladder, and is scored from the next report on. A goal is never removed and its ladder is never moved, so every report can be set beside the ones before it; a goal that is met stays in the table at 5.
