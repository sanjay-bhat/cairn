# Phase 8 readiness score

Date: 30 December 2026. Scored: commit 62e1ee21, to be released as v0.2.1. The working tree was clean when I finished. That commit landed while I worked and changes only documents and results; the code is 220426d4's. Scored by an independent general-purpose agent, Claude Opus 5.6 (`claude-opus-5-6`), with no part in the phase's work. The agent can't see its own effort setting.

Method:

- **What I used:** a native `cairn` and npm's `cairn-lang`, both built for me beforehand. They call themselves 0.0.0, and I didn't check which commit they came from. Node 24.20 on an Intel Mac. The registry was the repository's stand-in, on this machine, with npm's settings pointed at an empty home folder. Nothing went to the real npm.
- **Followed in fresh folders:** `docs/packages.md` to step 7, the quick start's steps 1 to 3, "your own program" to step 5, and the database guide's first service with a backup. Everything I ran printed what the pages say.
- **Wrote:**
  - a package that says money in dollars by asking a rates service, with a permission of its own, published with `cairn publish`;
  - an expenses service that uses it, with a database whose rows have owners, a typed model call, two tests and an eval;
  - three later versions of that package, put into the registry past `cairn publish`, as somebody with a stolen account would;
  - 17 of the LeetCode sample, 16 of which the last scorer only judged.
- **Ran from copies:** the film application's check, 43 tests and eval, and the help desk's check and tests.
- **Models:** only a local stand-in for OpenAI's format. No real model was called.

`docs/phase-8.md` predicts 70. I read that before I scored. I set each level from its description and from what I ran, and the total came out the same.

**Score: 70 / 100** (Production for a team that accepts the risk)

I kept the earlier reports' rule for level 4: everything in level 3 runs, and so does part of level 5. Four levels are close calls, and a reader who took the stricter side of each would give 62:

- **Observability, 3.** The level asks for "every capability call", and a call to the project's own JavaScript isn't in the trace.
- **Language, 3.** The level asks for a library that "covers ordinary programs". This one has no calendar and no regular expressions.
- **Supply chain, 3.** The lock has each package's permissions, but nothing holds them to the package's code (fault 2).
- **Runtime, 4.** The server is now over both of the project's own bars, and by more than at the last score.

| Part | Level (0–5) | Points | Evidence |
|---|---|---|---|
| Isolation and permissions | 4 | 12.0 | **New, grants per dependency:** my package could do nothing until its line in `cairn.toml` said so (C0329). Allowed one address, a later version tried another. It was refused, even when the program itself was granted that address, under `cairn run` and in the built module. The other server got nothing. **Code mode:** steps, memory, output and calls each stopped their program, and only `true` approved a call. **Why not 5:** nobody outside the project has attacked it. That is now the main thing missing. |
| AI capability | 4 | 12.0 | **Ran:** a typed call from my service, and the film application's agent over 40 recorded answers of a real model (0.998). **Not run again:** streaming, MCP both ways, and Anthropic's format, which the last scorer ran and CI tests. **Why not 5:** no application by anybody else uses it, and OpenAI's Responses API isn't supported. |
| Secrets and data | 3 | 6.0 | **`Secret<T>`:** the key reached its service and printed as `Secret(***)`. It is refused in a log when compiling. **Data:** one person's claims weren't shown to another. **Why not 4:** still no HMAC, encryption or signing, no rule for how long data is kept, and no key management. |
| Reliability and testing | 3 | 6.0 | **Evals:** mine scored 0.88 against the stand-in, then the same from its recording with no question asked. A changed prompt failed as "not measured". **Replay:** a recorded test and a code-mode run both replayed. **Why not 4:** HTTP calls can't be recorded, there are no injected faults or property tests outside `[Hostile]`, and a run can't resume from its trace. |
| Observability and governance | 3 | 6.0 | **Traces:** a line for each model, database and web call, with its time, cost and request. **Budgets:** a limit of 40 calls stopped the 41st, and a limit can now be a day's. **Why not 4:** no limit per request or per tenant (one caller can spend everybody's), no approval written in the trace, no `Manager`. The trace doesn't say which package made a call. |
| Supply chain and releases | 3 | 6.0 | **New, a lockfile:** `cairn.lock` has each package's version, two hashes and what its code asks for. A changed file stopped the build. A version published that day wasn't taken. Two versions that asked for more were left out, by name and with the function that wanted it. `cairn publish` refused a breaking change under a small number. **Releases:** checksums and signed statements, by the release workflow and the last scorer's check. **Why not 4:** `cairn audit` doesn't say whether your code reaches a flaw, and SECURITY.md promises a reply within a week but no time for a fix. |
| Language and standard library | 3 | 6.0 | **Better:** `0.2` lets the library grow without breaking a program, and `cairn publish` checks packages for breaking changes. **Why not 4:** the holes are the last report's. I tried each: operators on bits, `int.MaxValue`, filled lists, functions inside functions, error output, a calendar, regular expressions. |
| Runtime, interop and deployment | 4 | 8.0 | **A service:** 100 callers after one item gave one 200 and 99 refusals; a `kill -9` lost none of 40 saved rows; a TERM exits 0. **From JavaScript:** a published package installed with `npm install` and ran. **Why not 5:** no native host, and the database runs on Node only. **Worse:** the server's peak memory is 1.31× TypeScript's (bar 1.0×) and its slowest 1% is 1.30× (bar 1.25×). They were 1.25× and 1.22×. |
| Tooling and agents | 4 | 4.0 | **Ran:** `check`, `test`, `eval`, `db`, `add`, `update`, `fetch`, `publish`, `audit`, `why`, and `cairn mcp`: 14 tools, one of which showed what my package offers. Most of my mistakes got an error that said what to write. **Why not 5:** no extension on a marketplace, and npm's package has no language server, `mcp`, `fix` or `why`. |
| Documentation and support | 4 | 4.0 | **Guides:** right in every step I followed, the new one included. The README installs the current release now. **Why not 5:** one version of the docs, and no sign of people outside the project using it. Several pages don't know about packages yet (fault 5). |

## Since the last score

From 68 to 70, +2. No level went down.

- **Supply chain 2 → 3 (+2.0).** The lockfile, with hashes and permissions.
- **Isolation 4 → 4.** Grants per dependency are built. The points wait for an attack from outside.
- **Runtime 4 → 4,** but the server is further from its bars. Decision 0149 says why for the memory. Nobody has measured where the time went.
- **The other seven** are where they were.

## What stands between this and the next band

The next band starts at 75, 5 points away. Any three of the first five reach it. They are in my order of least work first; none needs anybody outside the project.

1. **HMAC, encryption and signing with a key the program can't read.** Secrets 3 to 4: +2.0. The threat model is already written, so this alone does it. Any `0.2.x`.
2. **A time for fixes in SECURITY.md, by severity, and `cairn audit` saying whether your code reaches a flaw.** Supply chain 3 to 4: +2.0. No phase. The first half is a page of text, and counts only if it is kept.
3. **A model budget per request or per tenant, with approvals and the package's name in the trace.** Observability 3 to 4: +2.0. Phase 9 at the earliest.
4. **Recorded HTTP calls, with injected faults or property tests.** Reliability 3 to 4: +2.0. No phase.
5. **Regular expressions and a calendar.** Language 3 to 4: +2.0. No phase.

Two are worth 3 points each and need other people: an attack from outside (Isolation to 5), and applications by others (AI capability to 5).

## Goals

| Goal | Level (0–5) | Measure | Evidence | What comes next |
|---|---|---|---|---|
| Solving LeetCode's hard problems | 4 | 46 of 50 (92%) | **Written and passing my tests, 17, at least one of each kind:** 10, 32; 115, 174; 1192; 407, 630; 1611; 124, 297; 460; 224, 233; 84, 239; 37, 410. **Judged, 29:** 18 that the last scorer wrote, and 123, 127, 214, 273, 329, 332, 352, 381, 42, 502, 719, whose features all ran in mine. **Time against JavaScript, 5 problems, without `wasm-opt`:** 0.82× (407) to 2.56× (239), a geometric mean of 1.21×. **Bit manipulation, 1 of 5:** 847, 943, 1125 and 1879 need operators on bits (C0130). | Operators on bits would make it 50 of 50 |
| Creating packages | 4 | `cairn publish`, with TypeScript types | Up from 1. An update that asks for more is refused until approved. A package I published carries its types and ran in a JavaScript project. They come from npm's registry and not from git, as level 2 has it (decision 0144). Only against the stand-in: the project has published none. | One published by somebody outside the project and installed by somebody else |
| Clients for existing services | 1 | HTTP and JSON from types | No Stripe client in the examples. My package is the shape one would have. | A Stripe client by hand: level 2. Nothing it needs is missing |
| A working AI agent, end to end | 4 | Budgets, and an offline replay | The film application's agent replayed over 40 rows. My service stopped at its limit of calls. I didn't run a looping agent; the last scorer did. | The same in 50 lines, by someone outside the project |
| Running code a model wrote, safely | 4 | Approvals, and every tool call recorded | Refusals, four kinds of budget, `approve` and a replay, all run by me. `Manager` isn't built. | A red team from outside the project |
| Models write it, on hard tasks | 1 | A benchmark, but not of hard tasks | The only results are still from early December. | A set on which the best model fails often enough to measure |
| A real application in Cairn | 4 | Its model calls and tools run | The film application checks, passes 43 tests and scores 0.998. I found no sign that its owner uses it daily. | Its owner uses it every day |
| Speed against TypeScript | 4 | 0.99× in CI at the last score; 1.15× and 1.21× in mine | My two runs used npm's build, without `wasm-opt`, on a busy laptop: grid 1.08× and 1.18×, JSON 1.15× twice, prompts 1.21× and 1.32×. The second is a hair past this level's 1.2×. | Prompts decide level 5. What a user of the npm package gets isn't measured anywhere |

## What I relied on others for, and didn't check

- **CI,** for `cargo test`, the fuzzer, the other hosts, Windows, the editors and `wasm-opt`. I didn't look at its results for this commit.
- **The last scorer,** for the signature and provenance of a published release, streaming, MCP both ways, Anthropic's format, a looping agent and the ways a key can come back.
- **`bench/serve/results/2026-12-30.json`,** for the server's memory and time. I didn't measure them.
- **Not checked:** any real model, the real npm, a registry that wants a sign-in (decision 0147 says it can't be used yet), a package with JavaScript, the Vite plugin, `cairn lsp`, `tsc` on a package's types, the website, and the phase's security audit, which I haven't seen.

## Wrong today

The worst first.

1. **`cairn why Net` says that nothing needs the network when something does.** It misses a function that says `uses` a narrower permission. The spec has allowed that since this phase (decision 0146, point 7), so the fault is new. The README offers this command as the way to see what code can reach. It happens with my package, and in one project with none:

   ```cairn
   // src/web.crn, in a project named `why`
   using Std.Http;

   public capability Why.Send : Net;

   public async bool Tell(string what) uses Why.Send => (await Http.Post("http://127.0.0.1:8552/told", Body.Text(what))) is Ok(_);
   ```
   ```cairn
   // src/main.crn
   uses Why.Send;

   Console.Print(await Tell("hello"));
   ```

   `cairn why Net` prints "Nothing here declares `uses Net`, so nothing needs it." `cairn run --grant "Net(127.0.0.1:8552)"` then sends the request. `cairn why Why.Send` is right. The Action's list of what the code may do names `Why.Send` and not `Net`, though its interface part shows the declaration. The run itself holds: without a grant it doesn't start.

2. **Nothing holds the permissions in `cairn.lock` to the package's code, and an update believes them.** With a package locked as `uses = ["Rev.RatesKit.Read: Net"]`:
   - Change that to `uses = []`, and `cairn check` says "no errors".
   - Change it to `uses = ["Net", "Rev.RatesKit.Read: Net"]`, and `cairn update` takes the version that newly wants `Net`, which it had left out before.

   The package's line in `cairn.toml` still holds it, so this is a lost warning and not a hole. It needs somebody who can change the lock.

3. **A trace doesn't say which package made a call.** The refused request of my package reads `{"n":3,...,"http":"GET","host":"127.0.0.1:8552","ms":0,"ended":"Refused"}`, the same as one of the program's own. Decision 0146 leaves open whether such a refusal belongs in the trace. It is there, without the name.

4. **`cairn eval --live --most 0.05` asked nothing and didn't say what would be enough.** With `price = { in = 1.00, out = 5.00 }`, all 8 rows failed with "one more question could take it past that: $0.00 is spent or set aside". One question is set aside at the default 16,000 tokens of answer, about $0.08. With `--most 0.50` the same eval cost $0.0012. The plan it prints first could name the least that works.

5. **Pages that don't know about packages:**
   - `docs/promises.md` lists what `cairn.toml` may hold without `[dependencies]`, and doesn't mention `cairn.lock`. So nothing says whether either is promised.
   - `SECURITY.md`, under what protects you today, says nothing of Cairn packages.
   - The README's table of commands has no `add`, `update`, `remove`, `fetch`, `publish` or `eval`.
   - `site/llms.txt` has no link to the guide.
   - `docs/road-to-1.0.md` (line 22) still says "No" to packages having their rules.

6. **The home page, by reading `scripts/build-site.py` and not by building it:**
   - "Runs today" will end "plus the rules, what a package may do, getting one, giving one", which means nothing to a visitor. That sentence no longer names files, traces or evals.
   - The "files" and "evals" chips follow milestones 1 and 3 of whatever phase is current. When Phase 9 starts they will say "soon" again, which is what the last two reports found.

## Added afterwards

*By the project's own agent, 30 December 2026. The score above is the scorer's and stays as it was given.*

What was done about the six faults, in 75c6c96d:

1. **`cairn why`** follows a package's own permission to what it is a narrower one of.
2. **`cairn.lock`** is held to each package's code by every command that reads the project, so neither edit gets by.
3. **The trace** still doesn't say which package made a call. It goes with the budgets for a request and a tenant, which the scorer places in Phase 9: both need a trace that knows on whose behalf something was done.
4. **`cairn eval --most`** says what the question it stopped at could have cost, which is the least that would have let it be asked.
5. **The five pages** know about packages.
6. **The home page** says what runs today in words that don't change with the phase, and its chips for files and evals stay as they are.
