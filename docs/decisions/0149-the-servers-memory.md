# 0149: The server's memory, measured to the bottom

- Status: accepted (v0); it ends the fifth milestone of [0144](0144-phase-8-plan.md), and leaves the bars of [0079](0079-the-servers-bars-by-host.md) and [0080](0080-the-typescript-the-bar-is-against.md) where they are
- Date: 2026-12-30

## Context

A Cairn server on Node is to hold no more memory at its peak than the same service in TypeScript, compiled first ([0080](0080-the-typescript-the-bar-is-against.md)). It held 1.25 times as much on 14 December. Closing that was put off to this phase, and the plan's words for being done are: the bar is met, or a measurement says why it can't be.

0080 left one question open: where the extra memory is. It is answered here, by what macOS says of both processes while they are loaded, 500 requests a second each:

| | Cairn | TypeScript | Between them |
|---|---|---|---|
| Asked for and in use, outside the engine's heap | 4.3 MB | 4.4 MB | 0 |
| **Taken for that, used once, and not given back** | **27.6 MB** | **10.1 MB** | **17.5 MB** |
| The engine's heap | 18.1 MB | 12.4 MB | 5.7 MB |
| Node's own program, the pages of it that were touched | 194.8 MB | 192.2 MB | 2.6 MB |

The second row is most of it, and it isn't Cairn's data. It is what the engine's own compilers needed while they made the program fast, for some milliseconds each. The operating system's allocator keeps it afterwards. The more there is to compile, and the larger the largest piece, the more stays.

- **What compiles largest is the server's loop.** `Http.Serve` is 1.6 KB of WebAssembly. The engine folds what it calls into it, makes 44 KB of machine code, and has 4.5 MB in use while it does.
- **Then the loader's JavaScript**: 51 functions compiled by the engine's last compiler, against 23 in the TypeScript service. The JSON reader alone took 12 ms of that, more than any other. `JSON.parse`, which the TypeScript service calls, was compiled when Node was built.

## What was tried

Peak memory on the same Mac, in runs of six seconds. The runs of one build differ from each other by up to 4 MB, so nothing smaller than that says much in a single run.

| | Peak |
|---|---|
| As it was | 85 to 90 MB |
| The young generation capped at 4, 2 or 1 MB a half, and not 8 | 85 to 88 MB |
| No folding of one WebAssembly function into another | 84 to 85 MB |
| WebAssembly by the quick compiler only | 85 MB |
| JavaScript without the last compiler | 86 to 90 MB |
| JavaScript without the last two, WebAssembly by the quick one | 62 MB |
| *TypeScript, as it is* | *65 to 71 MB* |
| *TypeScript, without the last two* | *53 MB* |

No setting closes it by itself. Taking the good compilers away does, and still leaves Cairn 9 MB over a TypeScript service treated the same. It also takes away what makes a program fast, for every program that `cairn run` starts.

Two changes to the loader looked good and were taken out again. A trace's id was written from a table, and not formatted a byte at a time. The JSON reader was three functions, where one holds all of it. Over six short runs each, taking turns, they saved 2 MB of 88. In the benchmark's five long rounds they saved nothing: 93 to 95 MB with them, 92 to 94 without.

**Nor is it something Cairn put on since.** The benchmark said 84 MB on 14 December and says 93 now. So the server of 14 December was built again and loaded today, beside today's: 87 and 90 MB, against 88 to 89 for 0.1.9 and 0.2.0. The machine was in another state then: macOS's Low Power Mode was on, and is off now. The gap was always there, and the slow requests' share of it too: 0.70 to 0.75 ms for December's server today, 0.75 to 0.82 for the newer two.

On Linux, on one of GitHub's machines, it is 93 MB against 77 in three rounds, which is 1.21 times. The best of the engine's settings gave 88. What the difference is made of was taken apart on macOS only.

## Options

1. **Lower the bar** to what Cairn does. It would be met tomorrow, and would say nothing.
2. **Have `cairn run` switch the good compilers off.** Under the bar on this service, and every program pays for it in speed.
3. **Move the JSON reader and the log's record into the module**, where they are WebAssembly. That is a rewrite of the two parts that every program with a server leans on. What it would save isn't known: the engine compiles WebAssembly too, and the largest piece today is already that.
4. **Leave the bar, and the miss, where people can see them**, say what it comes from, and stop looking for the rest on this host.

## Decision

**The fourth.** The bar stays as it is and is missed: 1.3 to 1.4 times TypeScript's on this Mac, 1.21 times on Linux. The page with the benchmarks says so. Nothing in the loader changes.

Nobody works further on this before 1.0, unless a program that somebody runs is short of memory. What would meet the bar for certain is a host without a JavaScript engine in it, which 0079 has a spike and a target for.

## Why

- **At a steady load it settles.** After four seconds of the benchmark's load the server held 89 MB, and after eighteen, 91. Asked for as much as it can answer, it holds 112 MB, and TypeScript 77.
- **A bar that is moved to where one stands is no bar.** That was said when 0080 made it harder, and holds the other way round.
- **Each thing that would close it costs something that people notice more** than 15 MB: speed, for all programs, or a rewrite of two parts that work.

## Consequences

- `bench/serve/README.md` and [the newest results](../../bench/serve/results/2026-12-30.json) have the numbers of today.
- **The other half of the bar is missed again, too.** The slowest 1% of requests took 1.30 times TypeScript's, 0.69 ms against 0.53, and the bar is 1.25; on 14 December it was 1.22. On GitHub's Linux machine it was 1.72 times, 0.19 ms against 0.11. December's server would miss it today as well, by the runs above.
- In a container, plan for a Cairn server that serves one small service at about 100 MB, and TypeScript's at about 80, and for more where it is kept busy.

## Open

- **Which machine, in which state, a bar is for.** The slowest 1% is 1.22 times TypeScript's on this Mac with Low Power Mode on, 1.30 with it off, and 1.72 on a Linux server.
- Whether an allocator that gives memory back sooner, which some teams put under Node on Linux, takes most of the difference away. It wasn't tried. It would be for whoever runs the program to choose, so it would be a line in the guide.
