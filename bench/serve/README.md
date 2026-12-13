# The server benchmark

[Decision 0064](../../docs/decisions/0064-memory-at-scale.md) kept the garbage collector and said what would reopen the question: a server, measured against the same service in Rust. Cairn's slowest 1% of requests and its peak memory are each held to twice Rust's. This folder is that measurement; `scripts/bench-serve.mjs` runs it.

```
cargo build --release -p cairn
node scripts/bench-serve.mjs                 # about eight minutes
node scripts/bench-serve.mjs --quick         # a few seconds: do the three agree, does it run
node scripts/bench-serve.mjs --diagnose --cold --json bench/serve/results/<date>.json
```

## The service

One endpoint of the kind an AI app has. `POST /ask` takes a user, a question and the conversation so far as JSON; decodes it exactly (a property it doesn't know is a `400`); builds a prompt; asks a model; reads the model's reply, which is JSON too; and answers with JSON. The model is a stand-in that answers at once, with a reply worked out from the prompt, so the time measured is the server's own and all three versions give the same bytes.

| File | What |
|---|---|
| [service.crn](service.crn) | Cairn, served by `Http.Serve` on Node |
| [service.ts](service.ts) | TypeScript on Node's own `node:http`, no framework: what the engine and its HTTP server cost by themselves |
| [rust/](rust/) | Rust as a Rust service is deployed: axum on tokio's multi-thread runtime, serde, built natively. A crate of its own, outside the workspace |
| [load.rs](load.rs) | The load, standard library only, built with `rustc` |

Before anything is timed, each version is sent the same 16 requests (64 to 2,489 bytes: no conversation, up to 24 turns of one), a request with an unknown property, one that isn't JSON, a path that doesn't exist and `GET /health`. The answers have to be the same, byte for byte where there is a body, or the run stops.

## The load

Decision 0064 left its shape to be settled when it was built. It is:

- **500 requests a second, on a timetable**, over 32 connections kept open, for 20 seconds after 5 of warm-up. Request *n* is due at *n*/500 seconds whatever became of the ones before it, and its time is counted from when it was due. A server that stalls is charged for every request that should have gone out meanwhile; a loop that waits for each answer before sending the next would hide the stall.
- **A rate every version sustains with room to spare**: about a sixth of what the slowest of the three can do. What is measured is how long an answer takes, not how long a queue is.
- **Five rounds, taking turns**, each version started afresh for each round, and who goes first moving on by one. The time reported is the middle round's; the memory is the most any round held; the slowest request is the slowest of all five.
- **Memory** is the resident set of the server's process, read ten times a second.
- **Capacity** is measured apart: every connection sends as soon as it has its answer, for 4 seconds.
- **A round the machine interfered with is run again.** The load's one thread never sleeps (a thread that sleeps until a request is due woke about 2 ms late on macOS, more than the times being measured). If that thread itself goes more than 5 ms without a turn, the requests due meanwhile were late by no fault of a server's, and the round is repeated.
- **Logs go nowhere** (`/dev/null`) for all three. Cairn writes a record for each request and the other two write none; `--diagnose` measures what that costs.

## What was measured

12 December 2026, on a MacBook Pro (Intel Core i9-9980HK, 16 threads, macOS), Node 24.20.0, rustc 1.100.0, without `wasm-opt`. The file is [results/2026-12-12.json](results/2026-12-12.json).

| | Half under | 99% under | Slowest | Peak memory | At rest | Processor | Can do |
|---|---|---|---|---|---|---|---|
| Cairn | 0.57 ms | **0.81 ms** | 3.82 ms | **204 MB** | 53 MB | 27% of a core | 3,120 a second |
| TypeScript | 0.40 ms | 0.48 ms | 0.76 ms | 93 MB | 74 MB | 15% | 6,716 a second |
| Rust | 0.29 ms | 0.34 ms | 0.86 ms | 3.9 MB | 1.6 MB | 8% | 19,109 a second |

The five rounds agree: Cairn's 99% mark was 0.78 to 0.81 ms, TypeScript's 0.47 to 0.48, Rust's 0.34 to 0.36.

What ships: Cairn 120 KB (a module of 23.9 KB and a loader of 96.2 KB) and TypeScript 4.4 KB of source, each beside Node; Rust 1.25 MB, the whole program. Built from nothing: Cairn in 35 ms; Rust in 45 seconds (cargo held to four jobs, its dependencies already downloaded).

## Against the bar

**Both halves miss.**

- **The slowest 1%: 2.3× Rust's**, against a bar of 2×. TypeScript, on the same engine, is at 1.4×.
- **Peak memory: 53× Rust's.** TypeScript is at 24×.

Decision 0064 says a miss names its cause before anything is built. These are the causes, each measured:

**The time is the standard library's JavaScript side, not the collector.** Cairn is 0.28 ms slower than Rust at the middle and 0.46 ms at the 99% mark: every request costs more, and a large one most (the handler's own work is 38 µs for the smallest request and 256 µs for the largest). None of that is a pause. The collector paused for 77 ms in all over 25 seconds, never more than 4.3 ms at once; that shows in the slowest request (3.8 ms) and nowhere else. Timing the handler's work on the largest request puts it here:

| Share | Where |
|---|---|
| about 30% | Reading JSON. The loader has a reader of its own, in JavaScript, because `JSON.parse` can't see a key given twice, has no limit on depth and loses a `long` past 2^53 |
| about 23% | Making each record and list that was read as a fresh array, every item defined and not set, so that a setter someone put on `Array.prototype` can't see them |
| about 12% | Text to UTF-8: `ToBytes` encodes once to learn the length and again to write |
| the rest | The stand-in model's loop over the prompt's bytes, `Split` making a string for each of 340 words through a host call each, `Trim`, and the collector |

On top of the handler, the record written for each request costs about 0.04 ms: with the log off (`CAIRN_LOG=warn`) the 99% mark is 0.76 ms and capacity is 3,521 a second.

Running a handler under `await`, on a stack of its own, is *not* the cost: a host call made there took 45 ns against 24 ns on the main stack, and the same work was 241 µs against 229.

**The memory is the engine's, then how much is allocated.**

- Node holds 53 MB before the first request, 13 times Rust's peak. No change to Cairn brings a program on Node within twice a native one's 3.9 MB.
- Under load the TypeScript version holds 93 MB.
- Cairn allocates 73 KB for each request, against TypeScript's 18 KB. All of it is freed: 8 MB is live after a full collection. But the engine grows the heap it keeps to 148 MB while it is being allocated into that fast, where TypeScript's stays at 21 MB.
- The instances are a small part: 32 of them, about 110 KB each.

Neither cause is what decision 0064 named as opening a change to the memory model (memory freed per request, or value records): the garbage is strings and arrays made by the loader's JavaScript, which neither would touch. What it opens is the maintainer's to decide.

### What the log's destination does

Node writes to a file or a pipe on `stderr` and waits for it. With the log written to a file, the 99% mark held (0.84 ms) but the slowest request was 20, 22 and 62 ms in three rounds of five; and in an earlier run, while the disk was busy with something else, single writes took 18 ms each and the 99% mark was 8 to 18 ms. A server's log usually goes to a pipe someone else reads, so this is the cost of that reader being slow.

## The pool and the queue

An instance is a place for one request in flight, so the pool's size is how many requests a program answers at once. Measured with the same service and a model that takes a second:

| | |
|---|---|
| An instance at rest | about 110 KB: a 64 KB page of linear memory, and 45 KB of the loader's own objects |
| Making one | 0.6 ms (2,000 in a row); 1.4 to 1.8 ms each for the first few of a cold process |
| 16 in flight | 69 MB held by the process |
| 64 | 82 MB |
| 256 | 162 MB |
| 1,024 | 347 MB, and each request took 73 ms longer than its model did |

And the queue, with a pool of 16 and three times the requests it can answer (48 a second, of a second each):

| Queue | What happened |
|---|---|
| 256 | No request was refused in 8 seconds. Half of those answered had waited 4.4 seconds, the slowest 8.4, and 192 were still waiting 5 seconds after the run |
| 16 | 240 of 384 were told `503` at once. Every one answered was answered within 2.0 seconds |

So the defaults are **a pool of 256 and a queue of 256** (they were 16 and 256, provisionally):

- **256 instances**, made as they are first needed and kept. With a model call of 2 seconds that is 128 requests a second from one process, where 16 gave 8. A process with all 256 in flight held 162 MB, which fits a container of 256 MB; 1,024 would not.
- **A queue as long as the pool.** A request that waits for a place then waits about as long again as one takes, and past that is told to come back (`503`, `Retry-After`). A queue sixteen times the pool had requests waiting sixteen times as long, which no caller is still there for.

A host says otherwise with `serve: { instances, queue }`.

## Not measured

- **With `wasm-opt`.** It isn't installed on the machine that measured; CI's quick run has it.
- **Hosts other than Node**, as decision 0064 says: Node first.
- **A handler that waits**, against Rust. The pool's numbers above are Cairn's alone.
- **A shared machine.** CI runs `--quick` to see that the three agree and the pieces work, and judges no time: the slowest 1% there says more about the neighbours.
