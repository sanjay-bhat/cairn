# How well models write Cairn

Milestone 9 of Phase 3 ([decision 0033](../../docs/decisions/0033-roadmap-after-phase-3.md)): Cairn says it is the language your model writes, and this is where that gets measured. `scripts/bench-models.mjs` runs it.

## What a model is given

- **A primer:** [primer.md](primer.md), then the spec's chapters on syntax and on types. Nothing else: no examples from this repository, no earlier answers. The run records a hash of the primer, and results made with different primers aren't mixed.
- **A task:** a few sentences and the signature to write ([tasks/](tasks/)). Each task also has a reference solution and hidden tests, which the model never sees.

It answers with a file of Cairn in a code block. The harness adds the hidden tests and runs them with `cairn test`, in a folder the model can't reach.

## Two conditions

| | While writing | After a wrong answer |
|---|---|---|
| `plain` | Nothing | What the compiler said, or which hidden tests failed and with what values |
| `mcp` | It may ask the compiler through `cairn mcp`: check, explain an error code, the type at a place, an outline, docs | The same |

`cairn mcp` is started with `--root` on an empty folder, so it can read nothing but what the model sends it. Its `test` tool is left out: it runs files on disk, and the model writes none.

A model gets four answers in all (the first and three corrections), and up to 12 tool calls while writing each one.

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
node scripts/bench-models.mjs --models deepseek --max-dollars 2 --out bench/models/results/deepseek.json
```

- **Money:** a model with a price runs only with `--max-dollars`, and the harness stops before any request that could take the total past it. A model with no price isn't run at all. Set a spending cap at the provider as well.
- **Spreading a run out:** results are written after every attempt. Given the same `--out` again, the harness skips what is done, so a run on free tiers can go on over several days.
- **Claude through Claude Code** (`claude-code-*` in models.json) runs `claude --print` on the maintainer's subscription, with Claude Code's own tools turned off and the primer as its whole system prompt. It still measures Claude Code's agent rather than the bare model, and the results say so. It needs the `claude` command (or `CAIRN_BENCH_CLAUDE` naming it), and checks that every option it uses exists before it starts. **Not yet run:** the command isn't installed on the machine where this was written.

`scripts/test-bench-models.mjs` tests all of this without calling a model: the stand-ins, and a local server that answers like a provider. It runs in `scripts/check.sh` and in CI.

## Limits worth knowing

- **Three tasks are samples,** written to test the harness. The real set is designed next: enough tasks, of a range of difficulty, that a model's score means something.
- **The tasks are public.** A model trained on this repository later could have seen them. Results say when the tasks were published, and new tasks are added for later runs.
- **One file, no modules,** as Cairn is until Phase 4. Tasks stay within what the compiler builds today.
