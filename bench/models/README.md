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
- **Claude through Claude Code** (`claude-code-*` in models.json) runs `claude --print` on the maintainer's subscription, with Claude Code's own tools turned off and the primer as its whole system prompt. It still measures Claude Code's agent rather than the bare model, and the results say so. It needs the `claude` command (or `CAIRN_BENCH_CLAUDE` naming it), and checks that every option it uses exists before it starts. **Not yet run:** the command isn't installed on the machine where this was written.

`scripts/test-bench-models.mjs` tests all of this without calling a model: the stand-ins, and a local server that answers like a provider. It runs in `scripts/check.sh` and in CI.

## Limits worth knowing

- **30 tasks is a small set.** A difference of one or two tasks between models is noise; repeats help.
- **The tasks are public.** A model trained on this repository later could have seen them. Results say when the tasks were published, and new tasks are added for later runs.
- **One file, no modules,** as Cairn is until Phase 4. Tasks stay within what the compiler builds today.
