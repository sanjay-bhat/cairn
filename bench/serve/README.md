# The server benchmark

[Decision 0064](../../docs/decisions/0064-memory-at-scale.md) kept the garbage collector and said what would reopen the question: a server, measured under load against the same service in Rust. This folder is that measurement; `scripts/bench-serve.mjs` runs it.

The bar it is held to depends on the host ([decision 0079](../../docs/decisions/0079-the-servers-bars-by-host.md), which replaced 0064's bar of twice Rust's everywhere). **On a JavaScript engine**, which is every host Cairn has: the slowest 1% of requests within 1.25× the TypeScript version's on the same engine, and peak memory no more than its. The TypeScript version is the one compiled to JavaScript first, as a service is deployed ([decision 0080](../../docs/decisions/0080-the-typescript-the-bar-is-against.md)); run from its source it is measured too, and is no bar. **On a native host**, which is not built: the slowest 1% within 1.5× Rust's and peak memory within twice Rust's, a target that a spike has to measure before it is promised.

```
cargo build --release -p cairn
node scripts/bench-serve.mjs                 # about ten minutes
node scripts/bench-serve.mjs --quick         # a few seconds: do the four agree, does it run
node scripts/bench-serve.mjs --diagnose --cold --json bench/serve/results/<date>.json
```

## The service

One endpoint of the kind an AI app has. `POST /ask` takes a user, a question and the conversation so far as JSON; decodes it exactly (a property it doesn't know is a `400`); builds a prompt; asks a model; reads the model's reply, which is JSON too; and answers with JSON. The model is a stand-in that answers at once, with a reply worked out from the prompt, so the time measured is the server's own and all three versions give the same bytes.

| File | What |
|---|---|
| [service.crn](service.crn) | Cairn, served by `Http.Serve` on Node |
| [service.ts](service.ts) | TypeScript on Node's own `node:http`, no framework: what the engine and its HTTP server cost by themselves. Measured twice: with its types taken out first (`stripTypeScriptTypes`, the least a build does), which is the bar, and run from its source as `node service.ts`, where Node's type stripper stays in the process |
| [rust/](rust/) | Rust as a Rust service is deployed: axum on tokio's multi-thread runtime, serde, built natively. A crate of its own, outside the workspace |
| [load.rs](load.rs) | The load, standard library only, built with `rustc` |

Before anything is timed, each version is sent the same 16 requests (64 to 2,497 bytes, the largest 2,489 characters, which is what the record's `largest` counts: no conversation, up to 24 turns of one), a request with an unknown property, one that isn't JSON, a path that doesn't exist and `GET /health`. The answers have to be the same, byte for byte where there is a body, or the run stops.

## The load

Decision 0064 left its shape to be settled when it was built. It is:

- **500 requests a second, on a timetable**, over 32 connections kept open, for 20 seconds after 5 of warm-up. Request *n* is due at *n*/500 seconds whatever became of the ones before it, and its time is counted from when it was due. A server that stalls is charged for every request that should have gone out meanwhile; a loop that waits for each answer before sending the next would hide the stall.
- **A rate every version sustains with room to spare**: about a ninth of what the slowest of them can do now (a sixth when the load was settled), so one request is in flight at a time, nearly always. What is measured is how long an answer takes at a light load, not how long a queue is, and not how any of them behaves near its limit.
- **Five rounds, taking turns**, each version started afresh for each round, and who goes first moving on by one. The time reported is the middle round's; the memory is the most any round held; the slowest request is the slowest of all five.
- **Memory** is the resident set of the server's process, read ten times a second.
- **Capacity** is measured apart: every connection sends as soon as it has its answer, for 4 seconds.
- **A round the machine interfered with is run again.** The load's one thread never sleeps (a thread that sleeps until a request is due woke about 2 ms late on macOS, more than the times being measured). If that thread itself goes more than 5 ms without a turn, the requests due meanwhile were late by no fault of a server's, and the round is repeated.
- **Logs go nowhere** (`/dev/null`) for all three. Cairn writes a record for each request and the other two write none; `--diagnose` measures what that costs.

## What was measured

**The newest: 30 December 2026**, on the same MacBook Pro, with macOS's Low Power Mode off, Node 24.20.0, rustc 1.100.0, without `wasm-opt`: [results/2026-12-30.json](results/2026-12-30.json).

| | Half under | 99% under | Slowest | Peak memory | At rest | Processor | Can do |
|---|---|---|---|---|---|---|---|
| Cairn | 0.40 ms | **0.69 ms** | 5.33 ms | **94 MB** | 54 MB | 19% | 6,203 a second |
| TypeScript, compiled first (the bar) | 0.34 ms | 0.53 ms | 64.43 ms | 71 MB | 50 MB | 14% | 11,238 a second |
| TypeScript, run from its source | 0.34 ms | 0.50 ms | 0.93 ms | 99 MB | 76 MB | 13% | 11,157 a second |
| Rust | 0.27 ms | 0.43 ms | 0.69 ms | 3 MB | 1 MB | 7% | 24,021 a second |

**Both halves are over the bar:** 1.30 times TypeScript's slowest 1% against 1.25, and 1.31 times its memory against once. Memory by the middle round is 1.38 times, and a second run that evening gave 1.39. [Decision 0149](../../docs/decisions/0149-the-servers-memory.md) says what the memory is and why it stays: the engine's own compilers needed it for some milliseconds, and the process keeps it. It also has the figures from one of GitHub's Linux machines, 1.21 times on memory and 1.72 on the slowest 1%.

This record and the one below aren't a before and an after. The server of 14 December, built again and loaded the same evening as today's, held 87 and 90 MB, and today's 88 to 89.

### 14 December 2026

On a MacBook Pro (Intel Core i9-9980HK, 16 threads, macOS with Low Power Mode on, as it was for the earlier measurements), Node 24.20.0, rustc 1.100.0, without `wasm-opt`: [results/2026-12-14.json](results/2026-12-14.json). It is the first against TypeScript compiled to JavaScript first, and the first after an independent review's fixes ("Then the review", below). The one of 13 December, late in the evening, [results/2026-12-13c.json](results/2026-12-13c.json), was recorded as the first inside both bars, after a function value awaited where it is called became a plain call ("Then the memory", below): it was, against TypeScript run from its source, which is what every record before 14 December measured against. The one earlier that evening, [results/2026-12-13b.json](results/2026-12-13b.json), was the first inside the bar on time, after the work below on reading JSON and on the path to a handler. The one of that morning, [results/2026-12-13.json](results/2026-12-13.json), was the first with Cairn started as `cairn run` starts it, the engine's young generation capped (decision 0079). The two of 12 December ran uncapped: [results/2026-12-12b.json](results/2026-12-12b.json), after the first one's causes were worked on, and [results/2026-12-12.json](results/2026-12-12.json), the first.

| | Half under | 99% under | Slowest | Peak memory | At rest | Processor | Can do |
|---|---|---|---|---|---|---|---|
| Cairn | 0.47 ms | **0.59 ms** | 3.74 ms | **84 MB** | 53 MB | 22% of a core | 4,632 a second |
| TypeScript, compiled first (the bar) | 0.40 ms | 0.49 ms | 2.15 ms | 67 MB | 49 MB | 15% | 6,790 a second |
| TypeScript, run from its source | 0.40 ms | 0.49 ms | 4.87 ms | 93 MB | 74 MB | 16% | 6,850 a second |
| Rust | 0.29 ms | 0.35 ms | 2.60 ms | 4.0 MB | 1.6 MB | 8% | 19,147 a second |
| *Cairn, 13 December, late* | *0.47 ms* | *0.57 ms* | *2.07 ms* | *83 MB* | *53 MB* | *22%* | *4,706 a second* |
| *Cairn, earlier that evening* | *0.48 ms* | *0.59 ms* | *2.27 ms* | *98 MB* | *53 MB* | *24%* | *4,396 a second* |
| *Cairn, that morning* | *0.54 ms* | *0.67 ms* | *1.62 ms* | *101 MB* | *53 MB* | *25%* | *3,582 a second* |
| *Cairn, uncapped (12 December, second)* | *0.55 ms* | *0.70 ms* | *4.42 ms* | *197 MB* | *53 MB* | *25%* | *3,562 a second* |
| *Cairn, 12 December, first* | *0.57 ms* | *0.81 ms* | *3.82 ms* | *204 MB* | *53 MB* | *27%* | *3,120 a second* |

This run was noisier than the one before it, and says so. Five rounds were run again because the machine held up the load's own thread, seven times in all (three of Cairn's once each, one of compiled TypeScript's once, and one of TypeScript from its source three times), and the first two rounds were slow for every version: in the first, the 99% mark was 0.67 ms for Cairn, 0.67 for compiled TypeScript and 0.56 for TypeScript from its source. The last three rounds agree: Cairn 0.58 to 0.59 ms, both TypeScripts 0.48 to 0.49, Rust 0.35 to 0.36, and the figure reported is the middle of all five. Cairn's 0.59 was 0.57 the day before (0.57 in four rounds and 0.58 in one); whether the difference is the review's fixes, some of which sit on the path of a request's log record, or the machine, was not established. Memory doesn't wander: Cairn peaked at 82 to 84 MB in every round, compiled TypeScript at 66 to 67, TypeScript from its source at 91 to 93. Cairn's slowest request in a round is still one pause, 0.7 to 3.7 ms, and was not looked into.

The slowest 1% at this load falls among the requests that carry the largest body (one in sixteen), and past it the versions are closer than the bar suggests: the slowest 0.1% was 0.82 ms for Cairn, 0.77 for compiled TypeScript, 0.57 from source and 0.40 for Rust.

A measurement needs the machine to itself. One taken that morning, while a browser's graphics process held a core, had every server about three times as slow, Rust's 99% mark at 1.01 ms, and is not kept; fifteen seconds of load on one server shows it before eight minutes are spent (half of Cairn's requests under 0.9 ms instead of 0.55).

**Low Power Mode, on and off.** The records have macOS's Low Power Mode on, which is how this machine is kept. The morning's benchmark an hour later with it off, five rounds each:

| | Half under, on | off | 99% under, on | off | Can do, on | off |
|---|---|---|---|---|---|---|
| Cairn | 0.54 ms | 0.33 ms | 0.67 ms | 0.64 ms | 3,582 a second | 6,014 |
| TypeScript | 0.40 ms | 0.25 ms | 0.49 ms | 0.51 ms | 6,757 | 10,763 |
| Rust | 0.29 ms | 0.18 ms | 0.35 ms | 0.41 ms | 19,047 | 28,641 |

With it off the processor is faster, and the middle request and what each server can do show it: about 38% less time and 50 to 70% more requests a second, for all three alike. The 99% mark doesn't follow: Rust's and TypeScript's are a little worse, and Cairn's wandered from 0.63 ms in the first three rounds to 0.74 and 0.75 in the last two, where every round with it on gave 0.67 or 0.68. Memory is the same either way (101 MB and 92). So Cairn's slowest 1% is 1.26× TypeScript's with it off and 1.38× with it on, against a bar of 1.25×: a miss both ways, and by how much depends on the power setting more than on anything in Cairn. The record stays the run with it on, because its rounds agree and the earlier measurements were taken that way; a figure from this machine says which setting it had. The evening's build was measured both ways too, and there the setting changed little: 0.59 ms against 0.49 with it on (1.22×) and 0.60 against 0.50 with it off (1.20×), every round of both within 0.02 ms.

What ships: Cairn 133 KB (a module of 23.9 KB and a loader of 109 KB, 2 KB more than the day before, the review's fixes) and TypeScript 4.4 KB of source, each beside Node; Rust 1,250 KiB (1.28 MB), the whole program. Built from nothing, as measured on 12 December and not since: Cairn in 35 ms; Rust in 45 seconds (cargo held to four jobs, its dependencies already downloaded).

## Against the bar

**On 14 December the time was inside the bar and the memory was not.** The bar was set on 12 December 2026 (decision 0079) as TypeScript's on the same engine, and since 14 December that TypeScript is the one compiled to JavaScript first (decision 0080).

- **The slowest 1%: 1.22× TypeScript's**, against a bar of 1.25×. That is 0.59 ms against 0.49. Against TypeScript run from its source, which was the comparison until 14 December, it is the same 1.22×; on 13 December it was 0.57 (1.17×), earlier that evening 0.59 (1.22×), that morning 0.67 (1.38×), uncapped 0.70 (1.43×), and in the first measurement 0.81 against 0.48.
- **Peak memory: 1.25× TypeScript's**, against a bar of no more than its: 84.2 MB against 67.1. Against TypeScript run from its source it is 0.91× (84.2 against 93.0), and that is the comparison under which the record of 13 December called it met, at 0.90×. About 25 MB of the from-source figure is Node's type stripper, loaded to run a `.ts` file and kept for as long as the process runs; no deployed service carries it. Under load Cairn grows by 31 MB from rest and compiled TypeScript by 18. The cap on the young generation no longer decides anything at this load: Cairn held 81.2 MB without it and 81.8 with it, and TypeScript 67 either way (20-second runs on 14 December). **The maintainer put closing this gap off to Phase 8** (14 December 2026), when the rest of the working parts are in.
- **At its limit**, which the bar doesn't measure: Cairn answers 4,632 requests a second and compiled TypeScript 6,790, 1.47× as many, and at this load Cairn uses 1.48× the processor for the same requests. Sent as fast as each answers, Cairn held 98 MB and compiled TypeScript 74.
- **Against Rust, built natively**: 1.7× on the slowest 1% and 21× on memory, from 2.3× and 53× in the first measurement. The bar these were first held to was twice Rust's on each (decision 0064); the first is inside it by a little and the second can't be on this host, which is why the bar changed.

Decision 0064 says a miss names its cause before anything is built. These were the causes of the misses, each measured; the time's are from the first measurement, and what was done about them follows.

**The time was the standard library's JavaScript side, not the collector.** Cairn is 0.28 ms slower than Rust at the middle and 0.46 ms at the 99% mark: every request costs more, and a large one most (the handler's own work is 38 µs for the smallest request and 256 µs for the largest). None of that is a pause. The collector paused for 77 ms in all over 25 seconds, never more than 4.3 ms at once; that shows in the slowest request (3.8 ms) and nowhere else. Timing the handler's work on the largest request puts it here:

| Share | Where |
|---|---|
| about 30% | Reading JSON. The loader has a reader of its own, in JavaScript, because `JSON.parse` can't see a key given twice, has no limit on depth and loses a `long` past 2^53 |
| about 23% | Making each record and list that was read as a fresh array, every item defined and not set, so that a setter someone put on `Array.prototype` can't see them |
| about 12% | Text to UTF-8: `ToBytes` encodes once to learn the length and again to write |
| the rest | The stand-in model's loop over the prompt's bytes, `Split` making a string for each of 340 words through a host call each, `Trim`, and the collector |

On top of the handler, the record written for each request costs about 0.04 ms: with the log off (`CAIRN_LOG=warn`) the 99% mark is 0.76 ms and capacity is 3,521 a second.

Running a handler under `await`, on a stack of its own, is *not* the cost: a host call made there took 45 ns against 24 ns on the main stack, and the same work was 241 µs against 229.

**What was done about the time**, between the two measurements:

- The JSON reader cuts a string whole from the text where it has no escapes, matches a number with one pattern, and builds the path to each value (`$.turns[3].text`) only for a document of the wrong shape, which it reads a second time to say where.
- A record or list that was read is an array made with its items already there, then assigned. That is as safe against a setter on `Array.prototype` as defining each item, since writing an index the array owns never looks at the prototype.
- `ToBytes` encodes once: the bytes made to learn the length are kept for the write.
- `prompt.ToBytes().Count`, the service's count of a prompt's bytes, made a buffer nothing could reach, which waited for the collector: 65 µs where a `let` cost 10, and the module's memory grew meanwhile. It now makes no buffer, and any buffer made in the middle of an expression is freed where it has been read.

Timed in the handler alone, the largest request went from 338 µs to 233 and the mix from 183 to about 145. A request now allocates 42 KB (sampled on the running server, collected or not), from 73. What is left is spread thin, no source over 12%: what a suspended call costs the engine (5 KB), the JSON reader's tree and the arrays handed to the module (9 KB between them), `Split` making a string a word (2.4 KB), promises and their callbacks (4 KB), the request's log record (2.4 KB), and Node's own HTTP code. Reading JSON straight into records was taken for the next large cut. Measured, it was not: see below.

**Where a request's time goes, measured before the next cut** (13 December 2026, Low Power Mode off). What a server can do with 32 connections kept busy says how long a request holds its one thread, and building the service up a step at a time says what each step adds:

| | A request holds the thread for |
|---|---|
| Node's HTTP server alone, reading the body and answering `ok` | 60 µs |
| The TypeScript service | 90 µs |
| Cairn, answering `ok` without looking at the request | 108 µs |
| Cairn, the whole service | 168 µs |

Of the 78 µs Cairn spends over TypeScript, about 35 go before the handler does anything (the request handed to an instance of the program, its headers made a map, the answer checked on its way out), 13 to 21 on the request's log record, and the handler takes 60 where TypeScript's whole service takes 30: the body read as JSON 13, the prompt built 10, the stand-in model 14, its reply read 9, the answer written 12. So no one thing is the miss, and reading JSON was under a tenth of a request. The log record takes 4.6 µs built and written in a loop of nothing else, and three or four times that among everything else a request touches.

**What was done then:**

- `Json.Read` reads a text in one pass when it is what nearly every caller sends, each record's properties in its fields' order: no tree of what the text holds, and no second walk. Anything else it leaves to the reader there was, which reads the rest and says where a wrong text is wrong. `tests/host/json-quick` reads 54,000 texts both ways and the two agree.
- A string's plain stretch is found by one pattern, where it was read a character at a time.
- The loader's array of blank items, which every list crossing into the module is built on, cost 0.8 µs at twelve items and 1.5 at thirty-two: `Array.from` over a length defines each item through the engine's slowest path. Up to sixteen it is a literal now (0.02 µs), and past that it is made from a kept array of that length (0.16 µs).

Reading a request's body went from 7.5 µs to 4.3 over the mix and from 28 to 15 for the largest (`JSON.parse` takes 5.5 there, and checks nothing). The whole service went from 168 µs to 158, 5,950 requests a second to 6,300, and from 101 MB to 96 at its peak, 1.04× TypeScript's. At 500 a second the 99% mark did not move by anything the rounds can show: ten microseconds is under the difference between two rounds with Low Power Mode off (0.70 to 0.82 ms). The loader a module that reads JSON ships with grew from 99 KB to 106.

**Then the path to a handler**, the 35 µs. Timed piece by piece inside the server that answers `ok`, one connection, each request 94 µs from its headers arriving to its answer handed to the socket: Node's own two waits were 46 of them (13 for the body to arrive, 32 in `writeHead` and `end`), the request's log record 17, checking the request's list of strings on its way into the program 8, and the rest (the body decoded, the program woken, its request built, its answer taken) 22 between them. Three things were changed:

- **The log record is written once the answer has been handed to the connection**, in the same turn of the loop, where it was written first and the caller waited for it. Every record is still written, and a server that stops writes those it owes. What the server can do rose by more than the other two changes explain, so the record costs the thread less there as well; why was not looked into.
- **A list from JavaScript is checked without defining each item or naming each place.** The loader defined every item of a list with `defineProperty` (0.5 µs an item) and built the text of where each item was, for an error nearly no value has. The list starts with its items its own, and a place is worked out for the one item that doesn't fit. The same for a record's fields, which had the reverse fault: they were written to an empty array, so a setter a binding's JavaScript had put on `Array.prototype` took them, and the program read back whatever its getter gave. `crates/cairn/tests/bindings.rs` holds lists, records, maps and sets to it now.
- **A body is decoded by Node's own check and its own decoding**, and not joined when it came in one piece.

The server that answers `ok` went from 108 µs a request to 86, under what TypeScript's whole service takes (88), and the whole Cairn service from 158 to 130: 7,500 requests a second where there were 6,300. At 500 a second, five rounds that agree, Low Power Mode off: half of requests under 0.31 ms (0.33 before) and 99% under 0.60 (0.64 before the JSON change, 0.78 in the run after it), against TypeScript's 0.26 and 0.50. That is 1.20×, inside the bar of 1.25× for the first time. The record, taken that evening with Low Power Mode on, is the table at the top: 0.59 ms against 0.49, 1.22×. Peak memory 97.6 MB against 91.9, 1.06×, still over. What is left in the path is Node's: a profile of the server under load has no function of the loader's over 2% of the thread's time.

**Then the memory**, the 5 MB over. Measured from inside both servers at the peak, the difference was all in the engine's heap: Cairn's 33 MB against TypeScript's 22, with about 60 MB outside it for each. Cairn's young generation had grown to its 16 MB limit, and a full collection forced at the end of the load freed 5 MB of its old generation, where it freed nothing of TypeScript's. Each young collection promoted about 40 KB in Cairn, 1.15% of what had been allocated since the last, against 0.02% in TypeScript. So something long-lived was being made for every request, and was keeping young objects alive beside it.

It was not the pool (one instance serves this whole load; taking the idle instance first or last, and a pool of four, changed nothing), nor the request's cancellation signal, nor its log record, nor the engine's pretenuring by allocation site (off, the same), nor buffers registered for release (none are, on this path). A server whose program was never woken peaked at 76 MB against 94, so it was in waking the program. Two things were found there:

- **A function the loader made for each wait was allocated in the old generation.** The loader told a waiting task how to be woken with `task.wake = () => ...`, and V8 allocates a function written straight onto a property in the old generation, taking it for a method. Each stayed there until a full collection and kept what it closed over. A program that awaited a binding's promise 200,000 times took its process from 41 MB to 70: 43 bytes of old generation an await, and a young generation at its limit. Handed through a variable first, the function is allocated young like any other: nothing kept, and 48 MB. The engine was innocent of it (the same waits made by hand, a module with no loader, kept nothing). This was real and is fixed, and the server didn't notice: 96 MB before and after.
- **A stack a request.** `Http.Serve` calls its handler through a function value, and a function value that gives a task started one for every call, awaited or not, where a named function awaited where it is called has always been a plain call. A task runs on a stack of its own, and the engine, with no Cairn in it at all, leaves 110 to 257 bytes of each such stack in its old generation until a full collection: 60,000 calls through `WebAssembly.promising` grew it by 6 MB, and by 15 when each call paused once. A function value that gives a task now has a second way in, which runs it on the caller's stack, and `await f(x)` calls that ([spec, chapter 4](../../spec/04-async.md)).

The server that answers `ok` went from 94 MB at its peak to 79 and the whole service from 96 to 85, its heap from 33 MB to 18, and a full collection at the end of the load frees 1 MB where it freed 5. The slowest 1% came down with it, 0.59 ms to 0.57, and what one process can do went up by 7%, a stack no longer being made for every request. `tests/host/brief-waits` counts what 60,000 waits of each kind leave in the old generation. Left as it was: a lambda that gives a task it didn't wait for (`x => Fetch(x)`) still starts that task when it is called and awaited.

**Then the review.** On 14 December three independent reviewers were given the work since the first measurement, one each for the loader, the compiler and this benchmark's honesty. The benchmark's arithmetic was right. Its comparison was not what a reader would take it for, which is what decision 0080 settles; and this page claimed more than it had measured in several places, which are corrected above and listed under "Not measured". The loader and the compiler had fifteen confirmed defects between them, ten in the loader and five in the compiler, all fixed and fourteen of them with a test (the journal for 14 December has them): the ones on a request's path are an own-property write for each attribute of a log record, a check that a body didn't finish arriving after the server was told to stop, and records built for JavaScript in arrays whose items are their own.

**The memory is the engine's, then how much is allocated.**

- Node holds 53 MB before the first request, 13 times Rust's peak. No change to Cairn brings a program on Node within twice a native one's 3.9 MB.
- Under load the TypeScript version holds 93 MB.
- Cairn allocated 73 KB for each request, against TypeScript's 18 KB, and 42 KB since the second measurement. All of it is freed: 8 MB is live after a full collection. But the engine grows the heap it keeps to 148 MB while it is being allocated into that fast, where TypeScript's stays at 21 MB.
- The instances are a small part: 32 of them, about 110 KB each.

**That heap is the engine's young generation, sized by the machine.** V8 lets the young generation grow to 128 MB on a machine with this much memory, and a program that allocates steadily fills what it is given before anything is collected. Measured from inside the server, at its peak:

| Under the benchmark's load | Whole process | Young generation | Old generation | Outside the heap |
|---|---|---|---|---|
| 500 a second | 169 MB | 78 MB of 128 | 12 MB | 5 MB |
| As fast as it can go | 221 MB | 107 MB of 128 | 22 MB | 6 MB |
| 500 a second, young generation capped at 8 MB | 104 MB | 13 MB of 16 | 14 MB | 4 MB |
| As fast as it can go, capped at 8 MB | 133 MB | 16 MB of 16 | 31 MB | 5 MB |

The cap is `node --max-semi-space-size=8` (the young generation is two such spaces). It cost no time here, and took away the one long pause of each uncapped run, when the young generation is first collected at full size:

| Young generation's cap | Process, at 500 a second | 99% under | Slowest |
|---|---|---|---|
| none | 141 MB | 1.07 and 1.11 ms | 78 and 95 ms |
| 16 MB | 113 MB | 0.71 ms | 2.2 ms |
| 8 MB | 101 MB | 0.74 and 0.77 ms | 1.1 and 1.9 ms |
| 4 MB | 94 MB | 0.69 ms | 2.0 ms |

(Single runs of 15 seconds on the second measurement's loader, so they show the direction and not a figure to quote; TypeScript under the 8 MB cap held 88 MB.) The cap can't be set from inside a running program: `v8.setFlagsFromString` before the server started changed nothing, as Node's documentation warns. It has to be on the command line or in `NODE_OPTIONS`.

So `cairn run` passes it (decision 0079), unless `NODE_OPTIONS` already names a size, and this benchmark starts Cairn the same way: the script reads the size from the launcher's own source, and `--diagnose` adds the program as `node` alone starts it. The full measurement bore the single runs out: 101 MB for 197, the 99% mark at 0.67 ms for 0.70, and the slowest request at 1.6 ms for 4.4. Two computation benchmarks that allocate heavily (`bench/prompts`, `bench/json`) took the same time with and without the cap, within the noise of four runs.

Neither cause is what decision 0064 named as opening a change to the memory model (memory freed per request, or value records): the garbage is strings and arrays made by the loader's JavaScript, which neither would touch. What the memory bar is for a program on a JavaScript engine was the maintainer's to decide, and is decision 0079, above; [research M](../../docs/research/2026-12-12-server-memory.md) lays out the routes, a native host among them.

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
- **Bodies over 2.5 KB.** The largest of the 16 is 2,497 bytes, and the slowest 1% falls among the requests that carry it (one in sixteen).
- **More than one request in flight.** At 500 a second each version answers before the next is due. Nothing here says what the slowest 1% is at half of capacity, or with a handler that waits.
- **Longer than 25 seconds.** What either JavaScript version holds after an hour is not known.
- **Errors under load**, a cold start, TLS, a streamed answer, and a container's memory limit on Linux.
- **The current build with Low Power Mode off, or uncapped, or with a log that goes somewhere.** Those figures above are from the builds they name.
- **The launcher.** The benchmark starts `node` on the built program with the flag `cairn run` passes; the `cairn` process that would stand in front of it is not counted, and was not measured.
- **Rounds that were run again.** A round the machine interfered with is repeated and its numbers are not kept; the record says how many times each round was (`runAgain`), and nothing of what the discarded runs measured.
- **A shared machine.** CI runs `--quick` to see that the three agree and the pieces work, and judges no time: the slowest 1% there says more about the neighbours.
