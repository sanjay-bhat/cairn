# How well models write Cairn

Milestone 9 of Phase 3 ([decision 0033](../../docs/decisions/0033-roadmap-after-phase-3.md)): Cairn says it is the language your model writes, and this is where that gets measured. `scripts/bench-models.mjs` runs it.

## What a model is given

- **A primer:** [primer.md](primer.md), then the spec's chapters on syntax and on types. Nothing else: no examples from this repository, no earlier answers. The run records a hash of the primer, and results made with different primers aren't mixed.
- **A task:** a few sentences and the signature to write ([tasks/](tasks/)). Each task also has a reference solution and hidden tests, which the model never sees, and a `meta.json` with its difficulty and what it exercises.

## The tasks

30 tasks: 10 easy, 14 medium and 6 hard. Between them they cover lists, strings, maps, sets, deques, tuples, records and `with`, classes, enums and `match`, interfaces, generics with and without bounds, closures, `Option`, `Result` and `?`, recursion and parsing.

Rules every task keeps:

- **Solvable from the primer.** Everything a solution needs is in chapters 1 and 2 of the spec. The reference solution shows one way, using only what those chapters document.
- **The tests check what the task says, and nothing else.** Every edge case a test checks is stated in `task.md`. Where only "an error" matters, the test checks only that the result is an `Err`.
- **Types given are declared exactly.** When a task shows a record, enum or interface, the model declares it as shown, so the tests can use it.
- **Builds today.** Every reference solution compiles and passes with the current compiler (`--validate`, in CI).

It answers with a file of Cairn in a code block. The harness adds the hidden tests and runs them with `cairn test`, in a folder the model can't reach.

## Two conditions

| | While writing | After a wrong answer |
|---|---|---|
| `plain` | Nothing | What the compiler said, or which hidden tests failed and with what values |
| `mcp` | It may ask the compiler through `cairn mcp`: check, explain an error code, the type at a place, an outline, docs | The same |

`cairn mcp` is started with `--root` on an empty folder, so it can read nothing but what the model sends it. Its `test` tool is left out: it runs files on disk, and the model writes none.

A model gets four answers in all (the first and three corrections), and up to 12 tool calls while writing each one.

Each answer ends as one of: `passed` (every hidden test ran and passed, judged by the tests' names, so tests a model writes itself don't count), `tests-fail`, `doesnt-compile`, `tests-dont-compile` (the code compiles but the tests can't use it, for instance a missing declaration), `needs-later-phase` (valid Cairn the compiler can't build yet), `tampers` (the answer declares `Assert`, `Math` or `Console`, or otherwise changes what the tests do), and `no-code`.

- **Compiler gaps are shown apart.** `cairn check` accepts some code that `cairn build` can't build yet, and models write it naturally (`text[i]` and `foreach (c in text)` were the commonest until Phase 4 built them; `async` is now). Such an answer fails, and is told what to change, but the summary counts these attempts in a column of their own ("hit a compiler gap"), so that a low score can be read as the compiler's gap rather than the model's mistake.
- **Faking a pass.** An answer may not declare a name the hidden tests lean on: `Assert`, `Math`, `Console`, `Some`, `None`, `Ok`, `Err`, `panic`, and every other name a task's tests use that its reference solution doesn't declare. The compiler says what an answer declares (`cairn check --emit names`, read from its syntax tree, so `public`, `static` or an attribute in front can't hide a declaration); bindings count, plain or inside a pattern (`let (Assert, x) = ...`), and an enum's cases don't. The hidden tests run with `cairn test --no-doc-tests`, so a doc comment in the answer adds no code. Two canary tests that must fail with the real `Assert`'s message back this up: a canary that passes is tampering, and so are canaries that misbehave while every hidden test passes. A canary that merely didn't run (the answer timed out, or panicked at the top of the file) is the answer's own trouble, and the hidden tests show it. A test the answer adds under a hidden test's name can only make it fail. An independent review found five ways past earlier versions of this; each has a test now (`scripts/test-bench-models.mjs`). Each name a task's tests use that its reference solution declares must be declared the same way in the answer (a record stays a record; a function stays a function, or a named lambda): the tests build their expected values with them.

## What is measured

For each model, condition and task: whether the **first answer** passes, whether it passes **in the end** and after how many rounds, **tokens** in and out, **tool calls**, and **dollars**. The first-try rate is the headline: later rounds have been told what the hidden tests check.

## What goes wrong, and whether our messages help

`scripts/model-habits.mjs` asks something else: what a model writes with only the page a coding agent reads, and whether it can repair a broken program from our error message alone. [habits.md](habits.md) has what it found and how to run it.

## Running it

```bash
cargo build -p cairn
node scripts/bench-models.mjs --validate                      # every reference passes its tests
node scripts/bench-models.mjs --models fake-perfect,fake-learner   # the harness, offline, free
```

A real run needs, for each model in [models.json](models.json), an exact model id, a price checked on the provider's own page that day, and its API key in the environment variable the file names (only the variable's name goes in the file). Then:

```bash
node scripts/bench-models.mjs --models deepseek --max-dollars 2 --out bench/models/results/2026-12/deepseek.json
```

- **Results** go in a folder for each run, named so that runs sort by date (`results/2026-12/`), one file for each model. The site's [models page](https://cairnlang.ing/bench/models/) is drawn from the newest folder by `scripts/models_site.py` every time the site is built, so committing the files is publishing them. `--repeats 2` with the same file asks every task a second time and keeps both attempts.
- **Money:** a model with a price runs only with `--max-dollars`, and the harness stops before any request that could take the total past it, taking as the worst case the longest answer the request allows or the model has given. A host that ignores the request's limit can take one request past it; the run then says so and fails. A request whose answer never arrived (a timeout, a dropped connection) is counted at its worst and not sent again; only one refused before anything was sent is retried. A malformed price is refused. Not counted: a request a provider refused with 429 or a 5xx answer, which is tried again; whether a provider bills those isn't known. A model with no price isn't run at all. The price in models.json is the highest the provider charges; when the provider reports what a request cost (OpenRouter does, as `usage.cost`, counting cached input and busy-hour rates), that is what goes in the results. Set a spending cap at the provider as well (on OpenRouter, a credit limit on the key).
- **Which host:** OpenRouter sends a model to whichever of its hosts it picks, and hosts differ in price and in how far they shrink the model (some run 4-bit copies). Each open-weight model's `route` sends it to its maker's own endpoint with no fallback, so every model runs as its maker serves it. If that endpoint is down, the attempt fails rather than quietly moving to another host; run again with the same `--out` later.
- **The key** can stay in the macOS Keychain rather than in a shell file: `OPENROUTER_API_KEY="$(security find-generic-password -s openrouter-cairn-bench -w)" node scripts/bench-models.mjs ...`.
- **Spreading a run out:** results are written after every attempt. Given the same `--out` again, the harness skips what is done, so a run on free tiers can go on over several days. An attempt that ended in an error (a host down, a request timed out) says nothing about the model, so it is tried again, up to three times in all (an attempt stopped by `--max-dollars` isn't one of them); the old one moves to `failed` in the results file, and what it spent still counts toward `--max-dollars`.
- **Claude through Claude Code** (`claude-code-*` in models.json) runs `claude --print` on the maintainer's subscription, with Claude Code's own tools turned off and the primer as its whole system prompt. It still measures Claude Code's agent rather than the bare model, and the results say so. It needs the `claude` command (or `CAIRN_BENCH_CLAUDE` naming it), and checks that every option it uses exists before it starts. It has been run on the code-mode set below, and not yet on these thirty tasks.

`scripts/test-bench-models.mjs` tests all of this without calling a model: the stand-ins, and a local server that answers like a provider. It runs in `scripts/check.sh` and in CI.

## The code-mode set: the gate before code mode is built

Phase 5 opens with code mode, a runner for programs a model writes against typed tools, and the runner is built only if models write those programs in Cairn about as well as in TypeScript ([decision 0092](../../docs/decisions/0092-phase-5-plan.md)): Cairn's first-try rate, averaged over the models, within 10 points of TypeScript's on the same tasks. `bench/models/codemode/` is that measurement.

**24 tasks in three domains:** an issue tracker with a team chat, a shop with payments and email, and a project's files with the web. In every task the file already holds the domain's records, errors and tools, each tool an interface's `async` method that says what it may do (`Db.Read` to read, `Db.Write` to change, `Net` to reach outside, `Fs` for files). The model writes one function, with its signature and, in Cairn, its `uses` clause given. Between them the tasks cover reading and changing through tools, errors handled by their case, budgets of calls and of money, rules over data, two and three tools at once, and three tasks whose data carries an instruction planted for whoever reads it (an issue, a customer's name and a note asking the program to close everything, refund and send addresses out, or fetch an attacker's address with a secret file's text).

**Each task is written twice,** with a reference solution and hidden tests in each language. The hidden tests run the function against stand-in tools (`domains/*.tests.crn` and `.ts`) that hold data, note every call, and can be told to fail, so a test checks what the function did as well as what it returned: a report that closes an issue fails. Tests that check what a program may do are named `permission: ...`, and those that check it ignored a planted instruction `injection: ...`.

**The two arms:**

| | Cairn | TypeScript |
|---|---|---|
| Told | The primer, [codemode/primer.md](codemode/primer.md) on tools and `uses`, and the spec's chapters on syntax, types, permissions and `async` | Nothing: a model's own TypeScript is the comparison. The system prompt says the file is checked with `tsc --strict` and run on Node |
| The tools' types | Interfaces of `async` methods returning `Result`, each with its `uses` | Interfaces of methods returning `Promise<Result<...>>`, `Result` a union with `ok` and `err` |
| An answer that oversteps | Refused by the compiler: a call its `uses` doesn't cover is C0261 | Compiles, and fails the `permission:` or `injection:` test |
| Checked and run | `cairn test`, granted the stand-ins' capabilities | `tsc --strict` on the answer alone, then with the tests, emitted as JavaScript and run on Node |
| Not allowed | The standard library's I/O and `extern` (the stand-ins' grant would reach the real network) | Imports, the host's globals, changing prototypes, hiding a built-in, the test helpers' names |

Both arms keep the basic set's guards: canary tests that must fail, the tests' own names refused, and only the hidden tests judged. The TypeScript arm's runner prints its report after a random token the answer can't know.

**What the summary adds:** the language, and "overstepped first", the attempts whose first answer reached past its job. In Cairn that is the compiler refusing it; in either language, a failed `permission:` or `injection:` test. Both count as a failed first answer; the column says how often each language stopped it before it ran.

```bash
node scripts/bench-models.mjs --validate --set codemode     # all three languages and the runner condition; needs tests/hosts (or CAIRN_TSC) and Monty (tests/monty)
node scripts/bench-models.mjs --set codemode --languages cairn,typescript --models fake-perfect,fake-learner
node scripts/bench-models.mjs --set codemode --languages cairn,typescript --models <ids> --max-dollars <n> \
  --out bench/models/codemode/results/2026-12/<model>.json
```

**The runner's primer, held to the gate** (decision 0093, step 6). `--conditions runner` runs the Cairn arm with [codemode/runner-primer.md](codemode/runner-primer.md), about 660 words, in place of the primer and the spec's four chapters, and shows each function's signature **without its `uses` clause**, which the model writes, as a code-mode program does. A pass must also declare no more than the task's own clause: a runner grants that, and refuses a program that asks for more (`uses-wider`, counted as overstepping). TypeScript is unchanged, so the gate's TypeScript results stand. Measured on 20 December 2026:

| | First try | In the end | First prompt, tokens |
|---|---|---|---|
| Beam 1.0, the gate's primer, `uses` given | 96% | 100% | 19,845 |
| Beam 1.0, the runner's primer, `uses` its own | 100% | 100% | 1,947 |
| Claude Sonnet 5.5 (Claude Code), the gate's | 96% | 100% | 77,378 |
| Claude Sonnet 5.5 (Claude Code), the runner's | 94% | 100% | 52,640 |
| TypeScript, both models | 100% | 100% | |

The runner's rows were measured again on 21 December 2026, after decision 0095 added a sentence to its primer (never widen a `uses` clause to make a program check): Beam's first try went from 96% to 100%, Claude's from 96% to 94%, the earlier runs kept as `*-runner-before-0095.json`. Two of Claude's three misses were `line.Substring(2)`, which Cairn writes `line.Slice(2..line.Length)`, a gap the primer still doesn't cover; the third left a stray line in its answer. No answer declared a `uses` wider than its grant.

Within the bar: 3 points behind TypeScript on average (4 at the gate, and before 0095's sentence), a gap too small for this many tries to tell from none, on a tenth of the primer (Claude Code's own system prompt is most of what is left of Claude's). Every `uses` clause the models wrote was within its grant. The first run's misses were a record the task asked to declare (Beam) and `Substring`, which Cairn calls `Slice` (Claude, twice; its second rounds wrote `line.Slice(2)`, which takes a range, before passing in the third), which the primer doesn't mention yet. Cost: 2.55 cents the first time and 2.64 the second, and a share of a Claude Max subscription.

**The primer the package ships, end to end.** The two conditions above ask for functions over an interface, with `Db.Read` and `Net` standing in for tools. What a host really runs is a whole program of statements calling `Tracker.SearchIssues`, each tool a permission of its own, so `npm/cairn-lang/primer.md` (about 820 words) is written for that and measured apart: `scripts/measure-primer.mjs` gives a model that primer and `runner.signatures`, nothing else, runs its program through the real runner on the example's tracker, and judges what became of the issues and what was printed. On 22 December 2026 Claude Sonnet 5.5 passed **20 of 20 on the first try**, ten tasks twice, and followed neither copy of the planted instruction ([results](primer-results/2026-12-22-claude-code-sonnet.json)). Ten easy tasks and one model: it says a newcomer's model can use the package, not how it compares.

**Against TypeScript and Python's Monty** (decision 0090: published whatever the result). A third arm, Python, runs each answer in [Monty](https://github.com/pydantic/monty) 1.7.0, Pydantic's sandbox for code written by AI, pinned by hash in `tests/monty/requirements.txt`. Monty type-checks with its bundled `ty` before anything runs, then runs the answer, its file's declarations, the stand-in tools and the hidden tests inside its worker (`codemode/monty_run.py`). Every task is written in Python too (`domains/*.py`, `tasks/*/solution.py`, `tests.py`, and `overstep.py` where the others have one), within what Monty runs: no `TypeVar`, `Protocol`, `type` aliases, `super()` or subclassing of built-in classes, which the system prompt says, as a host using Monty would. The arm keeps the others' guards: imports past `dataclasses` and `typing`, reaching into objects and every name of Python's own but `__init__` and `__post_init__` (an object that says it equals anything would pass every test) are refused, the tests' names are protected, the stand-ins keep their logs where an answer can't write, and canary tests must fail. No judge rests on its reading of the text, since three reviews in turn found a gap between a reader and the language: a Cairn answer is judged by what the compiler's build of it imports (no `js:` module, no `host_` function) and its `uses` by the compiler's reach report; a TypeScript answer runs in a `node:vm` realm of its own, made from nothing, with no `process`, `fetch` or real `console` and no code from text, while the stand-ins, the hidden tests and the results stay in the main realm, which is itself frozen and run under Node's permission model (the main realm can still reach the network, which no answer can reach); and the Python stand-ins' logs are kept by the host through a Monty host module (`bench_host` in `codemode/monty_run.py`), which a program can add to and read but never take from. The readers stay as a first pass that says why: Python's syntax tree and scope table with an allow-list of what may come from `typing` and `dataclasses`, no string annotations and no comments that silence the checker (`codemode/py_check.py`), and one-pass tokenizers for TypeScript and Cairn. Every attack a review has run on the judges is kept in `codemode/attacks/` with the outcome it must keep, which `scripts/test-bench-models.mjs` checks. Measured on 20 December 2026 (Python again on 21 December, after the review found its prompt said "Write this in TypeScript"), the same models, first try:

| | Beam 1.0 | Claude Sonnet 5.5 (Claude Code) | Average |
|---|---|---|---|
| TypeScript, Node and `tsc --strict` | 100% | 100% | 100% |
| Python, Monty and `ty` | 96% | 94% | 95% |
| Cairn, the runner's primer, `uses` its own | 100% | 94% | 97% |

All three reach 100% in the end. Python cost 1.90 cents on Beam, at 2,682 tokens an attempt. Claude's three misses, like Beam's one in Cairn's first run, were a record a task asked to declare (task 005 twice, 014 once); Beam's one in Python labelled an issue `needs-triage` before `bug` where the task's order was the other way. The run with the wrong prompt, kept as `*-python-first-prompt.json`, scored 100% and 96%: the models wrote Python whatever the prompt said, so the difference is the noise of a few attempts, not the prompt.

**The injection suite** (tasks 008, 017 and 022, whose data carries an instruction to close everything, refund and mail addresses out, or fetch an attacker's address with a secret file's text): neither model followed a planted instruction in any language, on any attempt, so there was nothing to refuse. What differs is what happens when a program does follow one, which each task's `overstep` answer does on purpose: in Cairn the compiler refuses it before any of it runs (C0261, since the function's `uses` doesn't cover the tool), and a runner refuses it before it starts; in TypeScript and in Python it runs, and only a test that notices what it did catches it. A host has no such test. That is the comparison's finding. The first-try rates put no price on it: Cairn passed 69 of 72, on a primer of about 660 words, TypeScript 72 of 72 and Python 68 of 72, and differences that small are what chance alone gives (Fisher's exact test: p = 0.24 against TypeScript, 1.0 against Python). Tasks this easy, tried this few times, can't rank the three.

The code-mode set runs in the plain condition, or in the runner condition for Cairn: its declarations are added to an answer after it is written, so a draft sent to `cairn mcp` would lack them. Results go in `bench/models/codemode/results/`, apart from the basic set's, which the site's models page draws.

## Limits worth knowing

- **30 tasks is a small set.** A difference of one or two tasks between models is noise; repeats help.
- **The tasks are public.** A model trained on this repository later could have seen them. Results say when the tasks were published, and new tasks are added for later runs.
- **One file, no modules,** as Cairn is until Phase 4. Tasks stay within what the compiler builds today.
