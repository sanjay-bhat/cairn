# 0105: what Phase 5's security audit changed

- Status: accepted (v0)
- Date: 2026-12-23

## Context

Phase 5's security audit ([docs/audits/phase-5-security.md](../audits/phase-5-security.md)) found five High findings, three Medium and three Low in release v0.0.66, and no Critical. No program made a tool call outside its grant. What failed was what stands around one: a small program could stop the host that checked it, fill the host's memory by asking for calls it wasn't allowed, or hold gigabytes in buffers its budget didn't count; and a key could be read out of a service's answer in five ways.

Several fixes change what a host sees or what a program may do, so they are written down here.

## Decision

1. **A program is checked in a thread of its own** (5-1), for at most `checkMs`: `createRunner({ tools, checkMs })`, ten seconds unless given. One that takes longer is an error (C0118) and its thread is ended. A program over 128 KB isn't read (C0119). An inline run still checks in the host's thread, since inline means no threads.
2. **The compiler does a bounded amount of work on names and types** (5-1). "Did you mean" isn't looked for in names over 64 letters, nor once a file has had its share of that work; a declaration has at most 64 type parameters (C0116); expressions past the two-thousandth error aren't checked further; and a type that holds ever larger copies of itself is refused by the build, where it took all the memory there was.
3. **A call is held to its budget where the program runs** (5-2). Its arguments are measured, read and counted in the worker, and one past a limit is refused there, so it costs the host's thread nothing. Two limits are new: `budget.sent`, the characters of arguments a run's calls may send between them (10,000,000), and `Tool: 10_000`, the calls a run may make when its host names no limit for `Tool`. A trace has only the calls that reached the host, so its version is 3. `failures` lists the first hundred refused.
4. **Buffers count** (5-3). A module built for code mode is given `memoryMb` as the most its linear memory may have, and a program that needs more ends as `budget`, with the line. Its objects are held to the same number apart, by the engine, so the two together can be twice it.
5. **A key is looked for by its characters, not in a list of spellings** (5-5, 5-7). Each may be as it is, or escaped as JSON, a URL or a page may write it; and the key is looked for in base64 at each of the three places it can start, whatever comes before it. A loader does this whenever its program can make requests, asked for a key or not (5-4). An answer from a key's host doesn't say how long it was (5-10).
6. **A name with a dot after it is the same host** (5-6), to a grant and to a key.
7. **Without `Net`, no attribute of a page may name an address in CSS** (5-8), but for those that only hold words (`title`, `alt`, `class`, `data-…`, `aria-…` and the like). This finishes what decision 0091 began with a list of attributes, which had missed an SVG's.
8. **Azure's `168.63.129.16` is a cloud's own address** (5-9), and is refused as the others are.
9. **The release takes from each job only the files that job makes, by name** (5-11), and stops if one holds anything else.

## Why

- **A list of what to refuse has a neighbour it missed.** 0091 said so, and three of these findings are such neighbours: a spelling, an attribute, an address. Where a rule could replace the list, it did.
- **The attacker writes the program.** Whether it mentions `Std.Env`, what user name it sends and how it spells a host are its choices, so nothing may rest on them.
- **A limit has to be where the work is.** A budget counted in the host's thread is counted after the program has already spent the host's time.

## Consequences

- A host that relied on calls without number gives `budget: { calls: { Tool: n } }`.
- A progress bar for an answer from a key's host has no length to go by.
- Traces recorded before this can't be replayed, as after any release (0104).
- A check takes a thread, which takes about 90 ms to start the first time.

## Open

- A service that writes a key as hex, backwards or in halves still gives it away. The threat model says so.
- One runner checks one program at a time. A host with many needs several, or a pool, which can wait until someone has one.
- A job of the release that took over the run's own token might replace another job's artifact. npm's package is built twice and compared; the others aren't.
