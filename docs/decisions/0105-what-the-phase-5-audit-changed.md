# 0105: what Phase 5's security audit changed

- Status: accepted (v0); [0111](0111-every-answer-is-cleared.md) changes point 6: every host's answers are cleared
- Date: 2026-12-23

## Context

Phase 5's security audit ([docs/audits/phase-5-security.md](../audits/phase-5-security.md)) found five High findings, three Medium and three Low in release v0.0.66, and no Critical. No program made a tool call outside its grant. What failed was what stands around one: a small program could stop the host that checked it, fill the host's memory by asking for calls it wasn't allowed, or hold gigabytes in buffers its budget didn't count; and a key could be read out of a service's answer in five ways.

A fresh agent then tried to break the fixes, before any was released, and did, eleven times. One fix had made things worse: the pattern that looked for a key could grow too long to compile, and the engine's error, which quotes the pattern, reached the program with the key in it. And two limits couldn't hold where they were: a program could still end the host's process with long strings, and one long search of a string went on after its time. What replaced them was given to another fresh agent, which got most of a key out once more, where an answer was cut in the middle of one. What is written here is what stands after both reviews.

Several fixes change what a host sees or what a program may do, so they are written down here.

## Decision

1. **A program is checked in a thread of its own** (5-1), for at most `checkMs`: `createRunner({ tools, checkMs })`, ten seconds unless given. One that takes longer is an error (C0118) and its thread is ended. A program over 128 KB isn't read (C0119). An inline run still checks in the host's thread, since inline means no threads.
2. **The compiler does a bounded amount of work on names and types** (5-1). "Did you mean" isn't looked for in names over 64 letters, nor once a file has had its share of that work; a declaration has at most 64 type parameters (C0116); expressions past the two-thousandth error aren't checked further; a file whose types hold more than a million parts of other types between them is refused (C0118), a limit every question about them shares; and a type that holds ever larger copies of itself is refused by the build, where it took all the memory there was.
3. **A call is held to its budget where the program runs** (5-2). Its arguments are measured, read and counted there, and so is what a person is shown of them where a host asks first; one past a limit is refused there, in at most a thousand characters, so it costs the host's thread nothing. Two limits are new: `budget.sent`, the characters of arguments a run's calls may send between them (10,000,000), and `Tool: 10_000`, the calls a run may make when its host names no limit for `Tool`. A trace has only the calls that reached the host, so its version is 3. `failures` lists the first hundred refused.
4. **A program runs in a process of its own** (the review), started for the run with an empty environment and killed when the run is over. In it the program has a worker, as before, and the process's other thread watches how much memory the whole of it has. When V8 gives up, or a search can't be interrupted, that costs the run, and the host reads `budget`. An inline run has none of this, as it says.
5. **Buffers count** (5-3). A module built for code mode is given `memoryMb` as the most its linear memory may have, and a program that needs more ends as `budget`, with the line. Its objects are held to the same number apart, by the engine, so the two together can be twice it. What the process holds beyond both, such as bytes copied to be hashed, ends the run once it passes a fixed allowance.
6. **An answer is read as its readers would read it, and the key itself is looked for in that** (5-5, 5-7). The escapes of JSON, JavaScript, URLs and pages are undone a layer at a time, up to four; base64, in one line or many, and hex are decoded wherever they start, and what is in them read the same way, up to three deep. No list of the key's spellings is made, and no pattern from the key. An answer made to cost too much to read ends there: what can't be read isn't shown, and nor is what follows, since a key may start in the one and end in the other. An answer arrives a line at a time where no key could go on past the line, and otherwise once some 8 KB of it are there, more for a key of over 85 bytes. A loader does this whenever its program can make requests, asked for a key or not (5-4). An answer from a key's host doesn't say how long it was (5-10). And a request that fails in words that aren't the loader's own says only that it couldn't be finished, where the host holds a key.
7. **A name with a dot after it is the same host** (5-6), to a grant and to a key.
8. **Without `Net`, no attribute of a page may name an address in CSS** (5-8), but for those that only hold words (`title`, `alt`, `class`, `data-…`, `aria-…` and the like). This finishes what decision 0091 began with a list of attributes, which had missed an SVG's.
9. **Azure's `168.63.129.16` is a cloud's own address** (5-9), and is refused as the others are.
10. **The release takes from each job only the files that job makes, by name** (5-11), and stops if one holds anything else.

## Why

- **A list of what to refuse has a neighbour it missed.** 0091 said so, and three of these findings are such neighbours: a spelling, an attribute, an address. Where a rule could replace the list, it did.
- **The attacker writes the program.** Whether it mentions `Std.Env`, what user name it sends and how it spells a host are its choices, so nothing may rest on them.
- **A pattern made from a secret is a copy of the secret.** The engine may quote it, cache it or fail on it, and its size was the attacker's to choose.
- **What can stop its process should have one.** V8 has no limit that holds for every way a program can use memory, and no way to interrupt one of its own functions. Counting strings in the loader was the other choice; it would be one more list of what to count.
- **A limit has to be where the work is.** A budget counted in the host's thread is counted after the program has already spent the host's time.

## Consequences

- A host that relied on calls without number gives `budget: { calls: { Tool: n } }`.
- A progress bar for an answer from a key's host has no length to go by.
- Traces recorded before this can't be replayed, as after any release (0104).
- A check takes a thread, which takes about 90 ms to start the first time, and a run takes a process: about 130 ms on an Intel laptop, where an inline run takes 5, and 60 MB while it lasts.
- An answer from a key's host is read at about 190 MB a second where it is ordinary JSON, and 20 to 30 where it is all escapes or base64. The pattern read 320. Answers from other hosts aren't read at all.

## Open

- A service that writes a key backwards, in halves, encrypted or compressed inside its answer still gives it away. The threat model says so.
- A process kept ready would hide most of what starting one costs. It waits until someone runs enough programs to mind.
- One runner checks one program at a time. A host with many needs several, or a pool, which can wait until someone has one.
- A job of the release that took over the run's own token might replace another job's artifact. npm's package is built twice and compared; the others aren't.
